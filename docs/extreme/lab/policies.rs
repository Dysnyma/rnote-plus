//! Extra Release controls for the Phase 3 engine only. Run separately from the A/B trace.
use super::*;

#[test]
#[ignore = "headless policy controls"]
fn policies() {
    use p2d::bounding_volume::BoundingVolume;
    use rnote_compose::shapes::Shapeable;
    assert!(!cfg!(debug_assertions));
    let mut e = fixture("pan", 100000);
    let mut rx = e.take_engine_tasks_rx().unwrap();
    let tx = e.engine_tasks_tx();
    let size = Vector2::new(960., 420.);
    // Same display region. Supply a synthetic camera rectangle to vary only the
    // effective prefetch extent. The partial-image retry threshold scales with it.
    for run in 0..=5 {
        for margin in if run % 2 == 0 {
            [0.2, 0.4, 0.6]
        } else {
            [0.6, 0.4, 0.2]
        } {
            e.store.clear_rendering();
            let mut jobs = 0;
            let mut peak = 0;
            let mut total = 0;
            let mut peak_bytes = 0;
            for step in 0..=64 {
                let pos = Vector2::new(step.min(64 - step) as f64 * 45., 0.);
                let view = Aabb::new(pos, pos + size);
                let pad = size
                    * ((margin - VIEWPORT_EXTENTS_MARGIN_FACTOR)
                        / (1. + 2. * VIEWPORT_EXTENTS_MARGIN_FACTOR));
                let camera = Aabb::new(view.mins - pad, view.maxs + pad);
                let start = Instant::now();
                e.store
                    .regenerate_rendering_in_viewport_threaded(tx.clone(), false, camera, 1.);
                let count = e.store.render_queue.counts().0;
                for _ in 0..count {
                    let _ = e.handle_engine_task(block_on(rx.recv()).unwrap());
                }
                total += start.elapsed().as_nanos();
                jobs += count;
                peak = peak.max(e.store.active_render_keys.len());
                peak_bytes = peak_bytes.max(
                    e.store
                        .active_render_keys
                        .iter()
                        .map(|&key| {
                            e.store.render_components[key]
                                .images
                                .iter()
                                .map(|im| im.data.len())
                                .sum::<usize>()
                        })
                        .sum::<usize>(),
                );
                for key in e.store.keys_unordered_intersecting_bounds(view) {
                    assert!(e.store.holds_images(key));
                    if let Some(RenderCompState::ForViewport(a)) = e.store.render_comp_state(key) {
                        assert!(a.contains(&view));
                    }
                }
            }
            if run > 0 {
                println!("POLICY,{run},{margin},{jobs},{peak},{peak_bytes},{total}");
            }
        }
    }
    // Query-only alternative: cache the exact bounding boxes from a larger region
    // until a translated query no longer fits. Always compare with the R-tree.
    let trace: Vec<_> = (0..=320)
        .map(|i| {
            let pos = Vector2::new(i.min(320 - i) as f64 * 9., 0.);
            Aabb::new(pos, pos + size).extend_by(size * 0.4)
        })
        .collect();
    let reference: Vec<_> = trace
        .iter()
        .map(|&a| e.store.keys_unordered_intersecting_bounds(a))
        .collect();
    for run in 0..=5 {
        for halo in [0., 0.1, 0.3] {
            let mut region = None;
            let mut cached = vec![];
            let mut calls = 0;
            let start = Instant::now();
            let hits: Vec<Vec<_>> = trace
                .iter()
                .map(|&area| {
                    if halo == 0. {
                        calls += 1;
                        return e.store.keys_unordered_intersecting_bounds(area);
                    }
                    if !region.is_some_and(|r: Aabb| r.contains(&area)) {
                        calls += 1;
                        let expanded = area.extend_by(size * halo);
                        region = Some(expanded);
                        cached = e
                            .store
                            .keys_unordered_intersecting_bounds(expanded)
                            .into_iter()
                            .map(|k| (k, e.store.get_stroke_ref(k).unwrap().bounds()))
                            .collect();
                    }
                    cached
                        .iter()
                        .filter_map(|(k, b)| area.intersects(b).then_some(*k))
                        .collect()
                })
                .collect();
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(hits, reference);
            if run > 0 {
                println!("HALO,{run},{halo},{calls},{elapsed}");
            }
        }
    }
}

/// Bounded edit loop. One mutation and one pan per step, followed by full drain.
/// Keep the document size constant after the first 64 edits.
#[test]
#[ignore = "sustained interaction and memory probe"]
fn soak() {
    use std::{collections::VecDeque, time::Duration};
    assert!(!cfg!(debug_assertions));
    let n = env::var("COUNT").unwrap().parse().unwrap();
    let mut e = fixture("pan", n);
    let mut rx = e.take_engine_tasks_rx().unwrap();
    let tx = e.engine_tasks_tx();
    let mut edits = VecDeque::new();
    let mut step = 0;
    for run in 0..=5 {
        let start = Instant::now();
        let duration = Duration::from_secs(if run == 0 { 10 } else { 30 });
        let mut steps = 0;
        let mut jobs = 0;
        let mut peak = 0;
        let mut elapsed = vec![];
        while start.elapsed() < duration {
            let now = Instant::now();
            let shift = step % 128;
            let x = shift.min(128 - shift) * 40;
            let pos = Vector2::new(x as f64, 0.);
            let view = Aabb::new(pos, pos + Vector2::new(960., 420.));
            if edits.len() == 64 {
                e.store.remove_stroke(edits.pop_front().unwrap()).unwrap();
            }
            edits.push_back(e.store.insert_stroke(brush(x / 80 + 1), None));
            e.store
                .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view, 1.);
            let count = e.store.render_queue.counts().0;
            jobs += count;
            for _ in 0..count {
                let _ = e.handle_engine_task(block_on(rx.recv()).unwrap());
            }
            elapsed.push(now.elapsed().as_nanos());
            assert_eq!(e.store.render_queue.counts(), (0, 0, 0));
            for k in e.store.keys_unordered_intersecting_bounds(view) {
                assert!(e.store.holds_images(k));
            }
            peak = peak.max(e.store.active_render_keys.len());
            step += 1;
            steps += 1;
            std::thread::sleep(Duration::from_millis(50).saturating_sub(now.elapsed()));
        }
        println!(
            "SOAK,{run},{steps},{jobs},{peak},{},{}",
            e.store.stroke_components.len(),
            elapsed
                .iter()
                .map(u128::to_string)
                .collect::<Vec<_>>()
                .join(";")
        );
    }
}
