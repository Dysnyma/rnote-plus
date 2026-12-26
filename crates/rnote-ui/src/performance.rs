//! Optional per-canvas telemetry. No timer, frame handler, or trace storage when disabled.
use crate::{RnAppWindow, RnCanvas};
use adw::prelude::*;
use gtk4::{gdk, gio, glib, subclass::prelude::ObjectSubclassIsExt};
use rnote_engine::store::RenderStats;
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

const MAX_ROWS: usize = 7200;
fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

#[derive(Default, Debug, Clone, Copy)]
struct Machine {
    cpu: Option<f64>,
    main: Option<f64>,
    rss: Option<f64>,
    private: Option<f64>,
}

#[derive(Debug, Default)]
struct Meter {
    previous: Option<(Instant, u64, u64)>,
    value: Machine,
}

impl Meter {
    #[cfg(windows)]
    fn sample(&mut self) {
        use windows_sys::Win32::{
            Foundation::FILETIME,
            System::{
                ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
                Threading::{GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes},
            },
        };
        fn ticks(t: FILETIME) -> u64 {
            ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
        }
        let now = Instant::now();
        let (mut a, mut b, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: pseudo handles refer to this process / GTK thread. All out
        // pointers refer to initialized local structs for the duration of each call.
        unsafe {
            let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
            memory.cb = std::mem::size_of_val(&memory) as u32;
            if K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut memory).cast(), memory.cb)
                != 0
            {
                self.value.rss = Some(memory.WorkingSetSize as f64 / 1048576.);
                self.value.private = Some(memory.PrivateUsage as f64 / 1048576.);
            }
            if GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u) == 0 {
                return;
            }
            let process = ticks(k) + ticks(u);
            if GetThreadTimes(GetCurrentThread(), &mut a, &mut b, &mut k, &mut u) == 0 {
                return;
            }
            let thread = ticks(k) + ticks(u);
            if let Some((time, p, t)) = self.previous.replace((now, process, thread)) {
                let units = now.duration_since(time).as_secs_f64() * 1e5;
                let cores = std::thread::available_parallelism()
                    .map(usize::from)
                    .unwrap_or(1);
                self.value.cpu = Some(process.saturating_sub(p) as f64 / units / cores as f64);
                self.value.main = Some(thread.saturating_sub(t) as f64 / units);
            }
        }
    }
    #[cfg(not(windows))]
    fn sample(&mut self) {}
}

#[derive(Debug, Default, Clone, Copy)]
struct Work {
    points: usize,
    input_ms: f64,
    pen_ms: f64,
    merge_ms: f64,
    loop_late_ms: f64,
    snapshot_ms: f64,
    visible: usize,
    first_input: Option<Instant>,
    snapshot_end: Option<Instant>,
}
#[derive(Debug, Clone, Copy)]
struct Frame {
    n: i64,
    at: f64,
    interval: Option<f64>,
    work: Work,
    stats: RenderStats,
    zoom: f64,
    machine: Machine,
    input_snapshot: Option<f64>,
    input_paint: Option<f64>,
    presentation_us: Option<i64>,
}
#[derive(Debug)]
pub(crate) struct Trace {
    start: Instant,
    last: Option<Instant>,
    last_refresh: Instant,
    work: Work,
    meter: Meter,
    rows: VecDeque<Frame>,
}

impl RnCanvas {
    pub(crate) fn trace_start(&self) -> Option<Instant> {
        self.imp().trace.borrow().is_some().then(Instant::now)
    }
    pub(crate) fn trace_input(&self, arrival: Instant, start: Instant, points: usize) {
        if let Some(trace) = self.imp().trace.borrow_mut().as_mut() {
            let now = Instant::now();
            let w = &mut trace.work;
            w.points += points;
            w.input_ms += ms(now - arrival);
            w.pen_ms += ms(now - start);
            w.first_input.get_or_insert(arrival);
        }
    }
}
fn value(n: Option<f64>) -> String {
    n.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into())
}
fn percentile(sorted: &[f64], p: usize) -> Option<f64> {
    sorted
        .get((sorted.len() * p).div_ceil(100).saturating_sub(1))
        .copied()
}
impl Trace {
    pub(crate) fn snapshot(&mut self, t: Instant, visible: usize) {
        let end = Instant::now();
        self.work.visible = visible;
        self.work.snapshot_ms += ms(end - t);
        self.work.snapshot_end = Some(end);
    }
    pub(crate) fn merge(&mut self, t: Instant) {
        self.work.merge_ms += ms(t.elapsed());
    }

    fn paint(&mut self, canvas: &RnCanvas, clock: &gdk::FrameClock, label: &gtk4::Label) {
        let now = Instant::now();
        // Only record frames containing a canvas snapshot. Reading old completed
        // timings never stalls the GPU. Zero presentation time means unavailable.
        for frame in self.rows.iter_mut().rev().take(5) {
            if frame.presentation_us.is_none()
                && let Some(t) = clock.timings(frame.n)
                && t.is_complete()
                && t.presentation_time() > 0
            {
                frame.presentation_us = Some(t.presentation_time());
            }
        }
        let refresh = now.duration_since(self.last_refresh) >= Duration::from_millis(500);
        if refresh {
            self.last_refresh = now;
            self.meter.sample();
        }
        if let Some(end) = self.work.snapshot_end {
            let engine = canvas.engine_ref();
            let Some(stats) = engine.store.render_stats() else {
                return;
            };
            let work = std::mem::take(&mut self.work);
            let first = work.first_input.filter(|t| *t <= end);
            let row = Frame {
                n: clock.frame_counter(),
                at: ms(now - self.start),
                interval: self.last.replace(now).map(|t| ms(now - t)),
                work,
                stats,
                zoom: engine.camera.total_zoom(),
                machine: self.meter.value,
                input_snapshot: first.map(|t| ms(end - t)),
                input_paint: first.map(|t| ms(now - t)),
                presentation_us: None,
            };
            if self.rows.len() == MAX_ROWS {
                self.rows.pop_front();
            }
            self.rows.push_back(row);
        }
        if !refresh {
            return;
        }
        let Some(f) = self.rows.back() else { return };
        let mut v: Vec<_> = self
            .rows
            .iter()
            .rev()
            .take(120)
            .filter_map(|r| r.interval)
            .collect();
        v.sort_unstable_by(f64::total_cmp);
        let fps = (!v.is_empty()
            && self
                .last
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1)))
        .then(|| 1000. * v.len() as f64 / v.iter().sum::<f64>());
        let s = f.stats;
        let m = self.meter.value;
        let hit = (s.eligible > 0).then(|| 100. * s.cache_hits as f64 / s.eligible as f64);
        let input = self.rows.iter().rev().find(|r| r.input_paint.is_some());
        label.set_label(&format!(
            "GTK {} FPS   Δ {} ms   ×{:.2}\nP95 {}   P99 {} ms\nCPU {}%   UI {}%   RAM {} MiB\nGPU / VRAM —\nVisible {}/{}   Area {}\nQuery {} µs   Active {}   Hit {}%\nIn flight {}   Wait {}   Cancel {}\nInput {}   Pen {}   Paint {} ms\nSnapshot {:.2}   Merge {:.2} ms\nLoop lag {:.1} ms   Ctrl+Alt+M CSV",
            value(fps),value(f.interval),f.zoom,value(percentile(&v,95)),value(percentile(&v,99)),
            value(m.cpu),value(m.main),value(m.rss),f.work.visible,s.total,s.candidates,
            value((s.queries>0).then_some(s.query_us)),s.active,value(hit),
            s.outstanding,s.waiting,s.cancelled,value(input.map(|r|r.work.input_ms)),
            value(input.map(|r|r.work.pen_ms)),value(input.and_then(|r|r.input_paint)),
            f.work.snapshot_ms,f.work.merge_ms,self.rows.iter().rev().take(120).map(|r|r.work.loop_late_ms).fold(0.,f64::max)));
    }
}

fn write_rows(rows: &[Frame], mut out: impl std::io::Write) -> std::io::Result<()> {
    writeln!(
        out,
        "frame,elapsed_ms,interval_ms,points,input_ms,pen_ms,snapshot_ms,merge_ms,input_snapshot_ms,input_paint_ms,gdk_presentation_us,zoom,visible,total,candidates,queries,query_us,active,hits,eligible,outstanding,pending,cancelled,cpu_pct,main_pct,rss_mib,private_mib,loop_late_ms"
    )?;
    let opt = |x: Option<f64>| x.map(|n| n.to_string()).unwrap_or_default();
    for f in rows {
        let w = f.work;
        let s = f.stats;
        let m = f.machine;
        writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            f.n,
            f.at,
            opt(f.interval),
            w.points,
            w.input_ms,
            w.pen_ms,
            w.snapshot_ms,
            w.merge_ms,
            opt(f.input_snapshot),
            opt(f.input_paint),
            f.presentation_us.map(|t| t.to_string()).unwrap_or_default(),
            f.zoom,
            w.visible,
            s.total,
            s.candidates,
            s.queries,
            opt((s.queries > 0).then_some(s.query_us)),
            s.active,
            s.cache_hits,
            s.eligible,
            s.outstanding,
            s.waiting,
            s.cancelled,
            opt(m.cpu),
            opt(m.main),
            opt(m.rss),
            opt(m.private),
            w.loop_late_ms
        )?;
    }
    out.flush()
}

fn export(win: &RnAppWindow) {
    let Some(canvas) = win.active_tab_canvas() else {
        return;
    };
    let rows = {
        let trace = canvas.imp().trace.borrow();
        let Some(t) = trace.as_ref() else {
            win.overlays()
                .dispatch_toast_text("Enable the performance monitor with Ctrl+Shift+M", None);
            return;
        };
        t.rows.iter().copied().collect::<Vec<_>>()
    };
    let weak = win.downgrade();
    glib::spawn_future_local(async move {
        let result = blocking::unblock(move || -> std::io::Result<_> {
            let folder = glib::user_special_dir(glib::UserDirectory::Downloads)
                .unwrap_or_else(std::env::temp_dir);
            let path = folder.join(format!("rnote-extreme-{}.csv", uuid::Uuid::new_v4()));
            write_rows(
                &rows,
                std::io::BufWriter::new(std::fs::File::create_new(&path)?),
            )?;
            Ok(path)
        })
        .await;
        if let Some(win) = weak.upgrade() {
            let message = match result {
                Ok(p) => p.display().to_string(),
                Err(e) => e.to_string(),
            };
            win.overlays().dispatch_toast_text(&message, None);
        }
    });
}

struct Session {
    canvas: glib::WeakRef<RnCanvas>,
    clock: gdk::FrameClock,
    timer: Option<glib::SourceId>,
    signal: Option<glib::SignalHandlerId>,
    label: gtk4::Label,
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(id) = self.signal.take() {
            self.clock.disconnect(id);
        }
        if let Some(parent) = self.label.parent().and_downcast::<gtk4::Overlay>() {
            parent.remove_overlay(&self.label);
        }
        if let Some(canvas) = self.canvas.upgrade() {
            canvas.imp().trace.take();
            canvas.engine_mut().store.monitor_rendering(false);
        }
    }
}

fn start(win: &RnAppWindow) -> Option<Session> {
    let canvas = win.active_tab_canvas()?;
    let clock = canvas.frame_clock()?;
    let label = gtk4::Label::builder()
        .label("GTK · Ctrl+Alt+M → CSV")
        .halign(gtk4::Align::End)
        .valign(gtk4::Align::End)
        .margin_bottom(50)
        .margin_end(14)
        .can_target(false)
        .css_classes(["osd", "monospace", "caption"])
        .build();
    win.overlays().imp().toolbar_overlay.add_overlay(&label);
    let now = Instant::now();
    let mut meter = Meter::default();
    meter.sample();
    canvas.imp().trace.replace(Some(Trace {
        start: now,
        last: None,
        last_refresh: now,
        work: Work::default(),
        meter,
        rows: VecDeque::new(),
    }));
    canvas.engine_mut().store.monitor_rendering(true);
    let weak = canvas.downgrade();
    let panel = label.clone();
    let id = clock.connect_after_paint(move |clock| {
        if let Some(c) = weak.upgrade()
            && let Some(trace) = c.imp().trace.borrow_mut().as_mut()
        {
            trace.paint(&c, clock, &panel);
        }
    });
    canvas.queue_draw();
    // Timer lateness is an event-loop proxy, not a GPU or vsync timestamp.
    let weak = canvas.downgrade();
    let period = Duration::from_millis(50);
    let mut last = Instant::now();
    let timer = glib::timeout_add_local(period, move || {
        let now = Instant::now();
        let late = ms((now - last).saturating_sub(period));
        last = now;
        if let Some(c) = weak.upgrade()
            && let Some(trace) = c.imp().trace.borrow_mut().as_mut()
        {
            trace.work.loop_late_ms = trace.work.loop_late_ms.max(late);
        }
        glib::ControlFlow::Continue
    });
    Some(Session {
        timer: Some(timer),
        canvas: canvas.downgrade(),
        clock,
        signal: Some(id),
        label,
    })
}

pub(crate) fn install(win: &RnAppWindow) {
    let state = Rc::new(RefCell::new(None::<Session>));
    let action = gio::SimpleAction::new("performance", None);
    let session = state.clone();
    let weak = win.downgrade();
    action.connect_activate(move |_, _| {
        if let Some(win) = weak.upgrade() {
            let mut current = session.borrow_mut();
            if current.take().is_none() {
                *current = start(&win);
            }
        }
    });
    win.add_action(&action);
    let save = gio::SimpleAction::new("export-performance", None);
    let weak = win.downgrade();
    save.connect_activate(move |_, _| {
        if let Some(win) = weak.upgrade() {
            export(&win)
        }
    });
    win.add_action(&save);
    win.overlays()
        .tabview()
        .connect_selected_page_notify(move |_| {
            state.borrow_mut().take();
        });
}
