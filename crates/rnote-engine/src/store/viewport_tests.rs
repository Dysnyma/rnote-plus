use super::{chrono_comp::StrokeLayer, render_comp::RenderCompState};
use crate::{
    Engine,
    engine::EngineSnapshot,
    strokes::{BrushStroke, Stroke, content::GeneratedContentImages},
};
use futures::executor::block_on;
use p2d::{
    bounding_volume::{Aabb, BoundingVolume},
    math::Vector2,
};
use rnote_compose::{PenPath, Style, Transformable, penpath::Element, shapes::Shapeable};
use std::time::Instant;

fn brush(x: f64, end: f64) -> Stroke {
    let path = PenPath::try_from_elements(
        [x, end]
            .into_iter()
            .map(|x| Element::new(Vector2::new(x, 0.), 0.8)),
    )
    .unwrap();
    Stroke::BrushStroke(BrushStroke::from_penpath(path, Style::default()))
}

fn view(x: f64) -> Aabb {
    Aabb::new(Vector2::new(x, -50.), Vector2::new(x + 100., 50.))
}

fn assert_schedule(e: &mut Engine, v: Aabb) {
    use rnote_compose::ext::AabbExt;
    let area = v.extend_by(v.extents() * super::render_comp::VIEWPORT_EXTENTS_MARGIN_FACTOR);
    let s = &mut e.store;
    let expected = |a: Aabb| {
        s.stroke_keys_as_rendered()
            .into_iter()
            .filter(|&k| a.intersects(&s.get_stroke_ref(k).unwrap().bounds()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        s.stroke_keys_as_rendered_intersecting_bounds(v),
        expected(v)
    );
    let wanted = expected(area);
    for k in s.keys_unordered() {
        s.replace_rendering_with_images(k, GeneratedContentImages::Full(vec![]));
    }
    e.store
        .regenerate_rendering_in_viewport_threaded(e.engine_tasks_tx(), false, v, 1.);
    let mut active = e.store.active_render_keys.clone();
    e.store.sort_keys_chrono(&mut active);
    assert_eq!(active, wanted);
    for k in e.store.keys_unordered() {
        let state = if wanted.contains(&k) {
            RenderCompState::Complete
        } else {
            RenderCompState::Dirty
        };
        assert_eq!(e.store.render_comp_state(k), Some(state));
    }
}

#[test]
fn indexed_schedule_matches_geometry_and_order_across_edits() {
    let mut e = Engine::default();
    let data = include_bytes!("../../../../misc/file-tests/v0-14-2-test.rnote");
    let snapshot = block_on(EngineSnapshot::load_from_rnote_bytes(data.to_vec())).unwrap();
    let _ = e.store.import_from_snapshot(&snapshot);
    let long = e
        .store
        .insert_stroke(brush(-5000., 5000.), Some(StrokeLayer::Highlighter));
    let moving = e.store.insert_stroke(brush(20., 30.), None);
    let _ = e.store.record(Instant::now());
    for x in [-5100., -100., 0., 90., 4900., 9000.] {
        assert_schedule(&mut e, view(x));
    }
    for key in e.store.keys_unordered() {
        let bounds = e.store.get_stroke_ref(key).unwrap().bounds();
        assert_schedule(
            &mut e,
            Aabb::new(bounds.maxs, bounds.maxs + Vector2::splat(25.)),
        );
    }
    e.store
        .get_stroke_mut(moving)
        .unwrap()
        .translate(Vector2::new(500., 0.));
    assert_schedule(&mut e, view(500.));
    e.store.update_geometry_for_stroke(moving);
    e.store.scale_strokes(&[moving], Vector2::splat(2.));
    e.store.rotate_strokes(&[long], 0.7, Vector2::ZERO);
    e.store
        .translate_strokes(&[moving], Vector2::new(-1000., 0.));
    e.store.set_trashed(long, true);
    let _ = e.store.record(Instant::now());
    assert_schedule(&mut e, view(0.));
    let _ = e.store.undo(Instant::now());
    assert_schedule(&mut e, view(0.));
    let _ = e.store.redo(Instant::now());
    assert_schedule(&mut e, view(0.));
    e.store.remove_stroke(moving);
    assert_schedule(&mut e, view(0.));
    e.store.clear_rendering();
    assert!(e.store.active_render_keys.is_empty());
}

#[test]
fn direct_rendering_is_tracked_and_reclaimed() {
    let mut e = Engine::default();
    let k = e.store.insert_stroke(brush(0., 25.), None);
    e.store.regenerate_rendering_for_stroke(k, view(0.), 1.);
    assert!(e.store.holds_images(k));
    e.store
        .regenerate_rendering_in_viewport_threaded(e.engine_tasks_tx(), false, view(0.), 1.);
    assert_eq!(e.store.active_render_keys, [k]);
    e.store
        .regenerate_rendering_in_viewport_threaded(e.engine_tasks_tx(), false, view(5000.), 1.);
    assert!(!e.store.holds_images(k));
    assert!(e.store.active_render_keys.is_empty());
}

#[test]
fn old_same_scale_result_cannot_replace_an_edit_or_another_document() {
    let mut e = Engine::default();
    let mut rx = e.take_engine_tasks_rx().unwrap();
    let tx = e.engine_tasks_tx();
    let k = e.store.insert_stroke(brush(0., 10.), None);
    e.store
        .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view(0.), 1.);
    let first = block_on(rx.recv()).unwrap();
    e.store.translate_strokes(&[k], Vector2::new(60., 0.));
    let snapshot = e.take_snapshot();
    e.store
        .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view(0.), 1.);
    let second = block_on(rx.recv()).unwrap();
    assert!(!e.handle_engine_task(first).0.redraw);
    assert_eq!(
        e.store.render_comp_state(k),
        Some(RenderCompState::BusyRenderingInTask)
    );
    let _ = e.store.import_from_snapshot(&snapshot);
    e.store
        .regenerate_rendering_in_viewport_threaded(tx, false, view(0.), 1.);
    assert!(!e.handle_engine_task(second).0.redraw);
    assert!(!e.store.holds_images(k));
    assert!(e.handle_engine_task(block_on(rx.recv()).unwrap()).0.redraw);
    let cached = e.store.render_components[k].images.clone();
    e.store.regenerate_rendering_for_stroke(k, view(0.), 1.);
    let immediate = &e.store.render_components[k].images;
    assert!(!cached.is_empty());
    assert_eq!(cached.len(), immediate.len());
    for (a, b) in cached.iter().zip(immediate) {
        assert_eq!(a.rectangle.bounds(), b.rectangle.bounds());
        assert_eq!(a.data, b.data);
    }
}

#[test]
fn bounded_zoom_storm_drains_to_final_quality() {
    use super::render_queue::MAX_OUTSTANDING as limit;
    let mut e = Engine::default();
    let mut rx = e.take_engine_tasks_rx().unwrap();
    let tx = e.engine_tasks_tx();
    for _ in 0..4 * limit {
        e.store.insert_stroke(brush(0., 25.), None);
    }
    for i in 0..20 {
        let scale = if i % 2 == 0 { 1. } else { 2. };
        let _ = e.camera.zoom_to(scale);
        e.store.invalidate_rendering();
        e.store
            .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view(0.), scale);
        e.store
            .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view(0.), scale);
        let (requests, pending, issued) = e.store.render_queue.counts();
        assert_eq!(requests, 4 * limit);
        assert!(pending <= 4 * limit);
        assert_eq!(issued, limit);
    }
    let mut accepted = 0;
    let mut rejected = 0;
    while e.store.render_queue.counts().2 > 0 {
        let task = block_on(rx.recv()).unwrap();
        if e.handle_engine_task(task).0.redraw {
            accepted += 1;
        } else {
            rejected += 1;
        }
    }
    assert_eq!((accepted, rejected), (4 * limit, limit));
    assert_eq!(e.store.render_queue.counts(), (0, 0, 0));
    for k in e.store.keys_unordered() {
        assert_eq!(
            e.store.render_comp_state(k),
            Some(RenderCompState::Complete)
        );
        let image = &e.store.render_components[k].images[0];
        assert!(image.pixel_width >= 50);
    }
}

#[test]
fn pan_replaces_inflight_partial_and_discards_offscreen_result() {
    let mut e = Engine::default();
    let mut rx = e.take_engine_tasks_rx().unwrap();
    let tx = e.engine_tasks_tx();
    let k = e.store.insert_stroke(brush(-1000., 1000.), None);
    e.store
        .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view(0.), 1.);
    let first = block_on(rx.recv()).unwrap();
    e.store
        .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view(300.), 1.);
    assert!(!e.handle_engine_task(first).0.redraw);
    assert!(e.handle_engine_task(block_on(rx.recv()).unwrap()).0.redraw);
    assert!(
        matches!(e.store.render_comp_state(k),Some(RenderCompState::ForViewport(area)) if area.contains(&view(300.)))
    );
    e.store
        .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view(600.), 1.);
    e.store
        .regenerate_rendering_in_viewport_threaded(tx, false, view(9000.), 1.);
    assert!(!e.handle_engine_task(block_on(rx.recv()).unwrap()).0.redraw);
    assert!(!e.store.holds_images(k));
}

#[test]
fn visible_document_page_starts_in_first_batch_and_stays_behind_ink() {
    use super::render_queue::MAX_OUTSTANDING;
    let mut e = Engine::default();
    let mut rx = e.take_engine_tasks_rx().unwrap();
    for _ in 0..2 * MAX_OUTSTANDING {
        e.store.insert_stroke(brush(0., 25.), None);
    }
    let page = e
        .store
        .insert_stroke(brush(10., 45.), Some(StrokeLayer::Document));
    e.store
        .regenerate_rendering_in_viewport_threaded(e.engine_tasks_tx(), false, view(0.), 1.);
    let mut first: Vec<_> = (0..MAX_OUTSTANDING)
        .map(|_| block_on(rx.recv()).unwrap())
        .collect();
    assert!(first.iter().any(
        |t| matches!(t,crate::engine::EngineTask::UpdateStrokeWithImages{key,..} if *key==page)
    ));
    while let Some(task) = first.pop() {
        let _ = e.handle_engine_task(task);
    }
    while e.store.render_queue.counts().2 > 0 {
        let _ = e.handle_engine_task(block_on(rx.recv()).unwrap());
    }
    assert_eq!(
        e.store
            .stroke_keys_as_rendered_intersecting_bounds(view(0.))[0],
        page
    );
}

#[test]
fn stale_envelope_falls_back_without_ghosts_or_duplicate_keys() {
    let mut e = Engine::default();
    let key = e.store.insert_stroke(brush(0., 25.), None);
    let same = e.store.insert_stroke(brush(0., 25.), None);
    let bounds = e.store.get_stroke_ref(key).unwrap().bounds();
    e.store.key_tree.update_with_key(key, view(5000.), bounds);
    assert_eq!(e.store.key_tree.iter().count(), 2);
    for _ in 0..3 {
        e.store
            .get_stroke_mut(key)
            .unwrap()
            .translate(Vector2::new(100., 0.));
    }
    e.store.update_geometry_for_stroke(key);
    assert_eq!(e.store.keys_unordered_intersecting_bounds(view(0.)), [same]);
    assert_eq!(
        e.store.keys_unordered_intersecting_bounds(view(300.)),
        [key]
    );
    e.store
        .get_stroke_mut(key)
        .unwrap()
        .translate(Vector2::new(100., 0.));
    e.store.remove_stroke(key).unwrap();
    assert_eq!(e.store.key_tree.iter().count(), 1);
    assert!(
        e.store
            .keys_unordered_intersecting_bounds(view(300.))
            .is_empty()
    );
}

#[test]
fn live_extent_matches_reference_after_edit_trash_and_history() {
    let mut s = crate::StrokeStore::default();
    let check = |s: &crate::StrokeStore| {
        let old = s.bounds_for_strokes(&s.stroke_keys_as_rendered());
        assert_eq!(s.live_content_bounds(), old);
        let height = old.map_or(0., |b| b.maxs.y.max(0.) - b.mins.y.min(0.));
        assert_eq!(s.calc_height(), height);
    };
    check(&s);
    let mut keys = vec![];
    for i in 0..256 {
        let k = s.insert_stroke(brush(i as f64, i as f64 + 40.), None);
        s.translate_strokes(&[k], Vector2::new(30., 100. + i as f64));
        keys.push(k);
    }
    let _ = s.record(Instant::now());
    check(&s);
    s.get_stroke_mut(keys[90])
        .unwrap()
        .translate(Vector2::new(80., -700.));
    check(&s);
    s.update_geometry_for_stroke(keys[90]);
    check(&s);
    for &k in &[keys[90], keys[0], keys[255]] {
        s.set_trashed(k, true);
        check(&s);
    }
    let _ = s.record(Instant::now());
    let _ = s.undo(Instant::now());
    check(&s);
    let _ = s.redo(Instant::now());
    check(&s);
    s.set_trashed_keys(&keys, true);
    check(&s);
    s.set_trashed(keys[1], false);
    s.remove_stroke(keys[0]);
    check(&s);
}
