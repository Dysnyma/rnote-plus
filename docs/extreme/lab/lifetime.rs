//! Windows-only, disposable archive. Sample the current process without trimming.
use super::*;
use rnote_compose::penevent::PenEvent;
use std::collections::HashSet;

#[repr(C)]
#[derive(Default)]
struct Memory {
    size: u32,
    faults: u32,
    peak: usize,
    rss: usize,
    quota: [usize; 4],
    page: usize,
    peak_page: usize,
    private: usize,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn K32GetProcessMemoryInfo(
        process: *mut std::ffi::c_void,
        memory: *mut Memory,
        size: u32,
    ) -> i32;
}
fn mark(tag: &str, i: usize, n: usize, active: usize, bytes: usize, t: Instant) {
    let ns = t.elapsed().as_nanos();
    let mut memory = Memory {
        size: std::mem::size_of::<Memory>() as u32,
        ..Default::default()
    };
    // SAFETY: writable, properly sized PROCESS_MEMORY_COUNTERS_EX in our own process.
    assert_ne!(
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, memory.size) },
        0
    );
    println!(
        "MEM,{tag},{i},{n},{active},{bytes},{ns},{},{},{}",
        memory.rss, memory.private, memory.peak
    );
}
#[test]
#[ignore = "Windows history and PDF resource diagnostics"]
fn lifetime() {
    assert!(!cfg!(debug_assertions));
    let n: usize = env::var("COUNT").unwrap().parse().unwrap();
    let mode = env::var("TRACE").unwrap();
    let start = Instant::now();
    mark("baseline", 0, 0, 0, 0, start);
    let mut e = fixture(if mode == "history" { "pan" } else { &mode }, n);
    let mut rx = e.take_engine_tasks_rx().unwrap();
    let tx = e.engine_tasks_tx();
    let mut settle = |e: &mut Engine| {
        let jobs = e.store.render_queue.counts().0;
        for _ in 0..jobs {
            let _ = e.handle_engine_task(block_on(rx.recv()).unwrap());
        }
        assert_eq!(e.store.render_queue.counts(), (0, 0, 0));
        jobs
    };
    let count = |e: &Engine| {
        e.store
            .active_render_keys
            .iter()
            .filter_map(|k| e.store.render_components.get(*k))
            .flat_map(|r| &r.images)
            .map(|img| img.data.len())
            .sum::<usize>()
    };
    let view = Aabb::new(Vector2::ZERO, Vector2::new(960., 420.));
    mark("load", 0, e.store.stroke_components.len(), 0, 0, start);
    let t = Instant::now();
    e.store
        .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view, 1.);
    let jobs = settle(&mut e);
    mark(
        "first",
        jobs,
        e.store.stroke_components.len(),
        e.store.active_render_keys.len(),
        count(&e),
        t,
    );
    if mode == "history" {
        let steps = if n <= 100000 { 125 } else { 20 };
        for i in 1..=steps {
            let t = Instant::now();
            for j in 0..9 {
                let element = Element::new(
                    Vector2::new(50. + j as f64 * 3., (i % 25) as f64 * 12.),
                    0.1 + 0.1 * j as f64,
                );
                let modifier_keys = HashSet::new();
                let event = if j == 8 {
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
                let _ = e.handle_pen_event(event, None, t + std::time::Duration::from_millis(j));
            }
            settle(&mut e);
            assert_eq!(e.store.stroke_components.len(), n + i);
            assert_eq!(
                e.store.history.len(),
                (1 + i).min(super::super::StrokeStore::HISTORY_MAX_LEN)
            );
            mark(
                "record",
                i,
                n + i,
                e.store.active_render_keys.len(),
                count(&e),
                t,
            );
        }
        let t = Instant::now();
        let _ = e.store.undo(t);
        assert_eq!(e.store.stroke_components.len(), n + steps - 1);
        mark("undo", 0, n + steps - 1, 0, 0, t);
        let t = Instant::now();
        let _ = e.store.redo(t);
        assert_eq!(e.store.stroke_components.len(), n + steps);
        mark("redo", 0, n + steps, 0, 0, t);
        let t = Instant::now();
        let _ = e.store.clear_history(e.store.create_history_entry());
        mark("release_history", 0, n + steps, 0, 0, t);
        let t = Instant::now();
        let keys = e
            .store
            .stroke_keys_as_rendered_intersecting_bounds(Aabb::new(
                Vector2::ZERO,
                Vector2::new(8000., 6000.),
            ));
        e.store.set_selected_keys(&keys, true);
        mark("select", keys.len(), n + steps, 0, 0, t);
        let t = Instant::now();
        let copies = e.store.duplicate_selection();
        assert_eq!(keys.len(), copies.len());
        mark(
            "duplicate",
            copies.len(),
            e.store.stroke_components.len(),
            0,
            0,
            t,
        );
        let t = Instant::now();
        e.store.translate_strokes(&copies, Vector2::new(50., 50.));
        mark(
            "move",
            copies.len(),
            e.store.stroke_components.len(),
            0,
            0,
            t,
        );
        let t = Instant::now();
        e.store.set_trashed_keys(&copies, true);
        assert!(copies.iter().all(|k| e.store.trashed(*k) == Some(true)));
        mark(
            "trash",
            copies.len(),
            e.store.stroke_components.len(),
            0,
            0,
            t,
        );
    } else {
        let pages = e.store.stroke_components.len();
        for scale in [1., 1.5, 2., 1., 1.] {
            let t = Instant::now();
            let changed = e.camera.zoom() != scale;
            let _ = e.camera.zoom_to(scale);
            e.store.regenerate_rendering_in_viewport_threaded(
                tx.clone(),
                changed,
                Aabb::new(view.mins, view.maxs / scale),
                scale,
            );
            let jobs = settle(&mut e);
            mark(
                &format!("scale_{scale}"),
                jobs,
                pages,
                e.store.active_render_keys.len(),
                count(&e),
                t,
            );
        }
        let t = Instant::now();
        for i in 0..30 {
            let p = Vector2::new(0., i as f64 * 650.);
            e.store.regenerate_rendering_in_viewport_threaded(
                tx.clone(),
                false,
                Aabb::new(p, p + view.maxs),
                1.,
            );
            assert!(e.store.render_queue.counts().2 <= 32);
        }
        mark(
            "burst",
            e.store.render_queue.counts().2,
            pages,
            e.store.active_render_keys.len(),
            count(&e),
            t,
        );
        let t = Instant::now();
        let mut receipts = 0;
        while e.store.render_queue.counts().2 > 0 {
            let _ = e.handle_engine_task(block_on(rx.recv()).unwrap());
            receipts += 1;
        }
        assert_eq!(e.store.render_queue.counts(), (0, 0, 0));
        let p = Vector2::new(0., 29. * 650.);
        for k in e
            .store
            .stroke_keys_as_rendered_intersecting_bounds(Aabb::new(p, p + view.maxs))
        {
            assert!(e.store.holds_images(k));
        }
        mark(
            "drain",
            receipts,
            pages,
            e.store.active_render_keys.len(),
            count(&e),
            t,
        );
    }
    let t = Instant::now();
    drop(e);
    drop(tx);
    drop(rx);
    mark("close", 0, 0, 0, 0, t);
}
