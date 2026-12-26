//! Injected only into an archived UI build. Never part of the distributed application.
use crate::RnAppWindow;
use gtk4::{glib, prelude::*};
use p2d::math::Vector2;
use rnote_compose::{penevent::PenEvent, penpath::Element};
use rnote_engine::engine::EngineTask;
use std::{
    cell::RefCell,
    fs,
    io::Write,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Default)]
struct State {
    pending: Option<(Instant, usize, f64, usize, Vector2)>,
    frames: Vec<(i64, usize, f64, f64, f64, usize, Vector2)>,
}
fn millis(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

pub(crate) fn install(win: &RnAppWindow) {
    let Some(dir) = std::env::var_os("RNOTE_LAB_DIR").map(PathBuf::from) else {
        return;
    };
    let weak = win.downgrade();
    glib::timeout_add_local(Duration::from_millis(100), move || {
        let Some(win) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if !dir.join("go").is_file() {
            return glib::ControlFlow::Continue;
        }
        let Some(canvas) = win.active_tab_canvas() else {
            return glib::ControlFlow::Continue;
        };
        if !canvas.is_mapped() || canvas.empty() {
            return glib::ControlFlow::Continue;
        }
        let clock = canvas.frame_clock().unwrap();
        let renderer = win
            .renderer()
            .map(|r| r.type_().name().to_string())
            .unwrap_or_default();
        fs::write(dir.join("backend"), renderer).unwrap();
        let on = dir.join("monitor").exists();
        if on {
            win.lookup_action("performance").unwrap().activate(None);
        }
        let state = Rc::new(RefCell::new(State::default()));
        let sink = state.clone();
        let epoch = Instant::now();
        clock.connect_after_paint(move |clock| {
            let mut state = sink.borrow_mut();
            if let Some((start, i, work, count, position)) = state.pending.take() {
                let now = Instant::now();
                state.frames.push((
                    clock.frame_counter(),
                    i,
                    millis(now - epoch),
                    work,
                    millis(now - start),
                    count,
                    position,
                ));
            }
        });
        let weak = win.downgrade();
        let out = dir.clone();
        let state = state.clone();
        let initial = canvas.engine_ref().camera.offset();
        canvas.add_tick_callback(move |canvas, clock| {
            let Some(win) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if state.borrow().pending.is_some() {
                return glib::ControlFlow::Continue;
            }
            let i = state.borrow().frames.len();
            if i == 480 {
                let mut csv =
                    std::io::BufWriter::new(fs::File::create_new(out.join("frames.csv")).unwrap());
                writeln!(
                    csv,
                    "frame,step,elapsed_ms,work_ms,tick_paint_ms,points,offset_x,offset_y"
                )
                .unwrap();
                for &(n, step, at, work, paint, count, pos) in &state.borrow().frames {
                    writeln!(
                        csv,
                        "{n},{step},{at},{work},{paint},{count},{},{}",
                        pos.x, pos.y
                    )
                    .unwrap();
                }
                csv.flush().unwrap();
                if on {
                    // MONITOR_EXPORT
                    win.lookup_action("performance").unwrap().activate(None);
                }
                fs::write(out.join("done"), clock.frame_counter().to_string()).unwrap();
                std::process::exit(0);
            }
            let start = Instant::now();
            let mut points = 0;
            let mut flags = rnote_engine::WidgetFlags::default();
            match i {
                0..40 => {}
                40..200 => {
                    let j = (i - 40) % 80;
                    let off = initial + Vector2::new(0., j.min(80 - j) as f64 * 22.);
                    let mut e = canvas.engine_mut();
                    flags |= e.camera_set_offset(off);
                    flags |= e.update_rendering_current_viewport();
                }
                200..360 => {
                    let origin = canvas.engine_ref().camera.viewport_center();
                    for j in 0..4 {
                        let seq = (i - 200) * 4 + j;
                        let step = seq % 64;
                        let pos = origin
                            + Vector2::new(
                                step as f64 * 3. - 90.,
                                (seq / 64) as f64 * 14. - 70. + (step as f64 / 4.).sin() * 7.,
                            );
                        let element = Element::new(pos, 0.2 + step as f64 / 100.);
                        let modifier_keys = Default::default();
                        let event = if step == 63 {
                            PenEvent::Up {
                                element,
                                modifier_keys,
                            }
                        } else {
                            PenEvent::Down {
                                element,
                                modifier_keys,
                            }
                        };
                        let (_, wf) = canvas.engine_mut().handle_pen_event(
                            event,
                            None,
                            start - Duration::from_millis((3 - j) as u64),
                        );
                        flags |= wf;
                        points += 1;
                    }
                    // MONITOR_INPUT
                }
                360..440 => {
                    let j = (i - 360) % 40;
                    let scale = 1. + j.min(40 - j) as f64 / 40.;
                    flags |= canvas
                        .engine_mut()
                        .handle_engine_task(EngineTask::Zoom(scale))
                        .0;
                }
                _ => {}
            }
            win.handle_widget_flags(flags, canvas);
            canvas.queue_draw();
            let pos = canvas.engine_ref().camera.offset();
            state.borrow_mut().pending = Some((start, i, millis(start.elapsed()), points, pos));
            glib::ControlFlow::Continue
        });
        glib::ControlFlow::Break
    });
}
