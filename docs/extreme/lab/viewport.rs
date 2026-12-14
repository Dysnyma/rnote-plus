//! Headless probe injected by viewport.py into archived engine test builds.
use super::render_comp::{RenderCompState, VIEWPORT_EXTENTS_MARGIN_FACTOR};
use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::strokes::{BrushStroke, Stroke, content::GeneratedContentImages};
use futures::executor::block_on;
use p2d::{bounding_volume::Aabb, math::Vector2};
use rnote_compose::{PenPath, Style, ext::AabbExt, penpath::Element};
use slotmap::Key;
use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    time::Instant,
};

fn brush(i: usize) -> Stroke {
    let origin = Vector2::new((i % 100) as f64 * 80., (i / 100) as f64 * 50.);
    let path = PenPath::try_from_elements((0..9).map(|j| {
        Element::new(
            origin + Vector2::new(j as f64 * 4., ((i + j) % 5) as f64 * 2.),
            (j + 1) as f64 / 10.,
        )
    }))
    .unwrap();
    Stroke::BrushStroke(BrushStroke::from_penpath(path, Style::default()))
}

fn fixture(case: &str, n: usize) -> Engine {
    let root = PathBuf::from(env::var("RNOTE_FIXTURES").unwrap());
    let mut e = Engine::default();
    if case == "pdf" || case == "mixed" {
        let bytes = fs::read(root.join("spread/lab-240p.pdf")).unwrap();
        let pages = block_on(e.generate_pdf_pages_from_bytes(bytes, Vector2::ZERO, None, None))
            .unwrap()
            .unwrap();
        assert_eq!(pages.len(), 240);
        for (stroke, layer) in pages {
            e.store.insert_stroke(stroke, layer);
        }
    }
    if case == "dense" || (case == "pan" && n <= 100000) {
        let style = if case == "dense" { "dense" } else { "spread" };
        let bytes = fs::read(root.join(format!("{style}/{style}-{n}.rnote"))).unwrap();
        let snapshot = block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
        assert_eq!(snapshot.stroke_components.len(), n);
        let _ = e.store.import_from_snapshot(&snapshot);
    } else {
        for i in 0..n {
            e.store
                .insert_stroke(brush(if case == "overlap" { 0 } else { i }), None);
        }
        let snapshot = e.take_snapshot();
        let _ = e.store.import_from_snapshot(&snapshot);
    }
    e
}

#[test]
#[ignore = "release interaction probe"]
fn viewport_lab() {
    assert!(!cfg!(debug_assertions));
    let case = env::var("CASE").unwrap();
    let n = env::var("COUNT").unwrap().parse().unwrap();
    let mut e = fixture(&case, n);
    let mut rx = e.take_engine_tasks_rx().unwrap();
    let tx = e.engine_tasks_tx();
    let warm = matches!(case.as_str(), "dense" | "overlap" | "warm");
    if warm {
        for key in e.store.keys_unordered() {
            e.store
                .replace_rendering_with_images(key, GeneratedContentImages::Full(vec![]));
        }
    }
    let steps = match case.as_str() {
        "edit" => 200,
        "pan" => 32,
        "zoom" => 12,
        "pdf" | "mixed" => 10,
        _ => 4,
    };
    for run in 0..=5 {
        for step in 0..steps {
            let shift = step.min(steps - step) as f64;
            let pos = match case.as_str() {
                "pan" => Vector2::new(shift * 45., 0.),
                "pdf" | "mixed" => Vector2::new(0., shift * 650.),
                "dense" | "overlap" => Vector2::new(shift * 10., 0.),
                _ => Vector2::ZERO,
            };
            let scale = if case == "zoom" { 1. + shift / 6. } else { 1. };
            let _ = e.camera.zoom_to(scale);
            let view = Aabb::new(pos, pos + Vector2::new(960., 420.) / scale);
            let area = view.extend_by(view.extents() * VIEWPORT_EXTENTS_MARGIN_FACTOR);
            if case == "edit" {
                e.store.insert_stroke(brush(step % 10), None);
            }
            let start = Instant::now();
            let keys = e.store.keys_unordered_intersecting_bounds(area);
            let query = start.elapsed().as_nanos();
            let start = Instant::now();
            e.store.regenerate_rendering_in_viewport_threaded(
                tx.clone(),
                case == "zoom",
                view,
                e.camera.image_scale(),
            );
            let dispatch = start.elapsed().as_nanos();
            let jobs = keys
                .iter()
                .filter(|&&k| {
                    e.store.render_comp_state(k) == Some(RenderCompState::BusyRenderingInTask)
                })
                .count();
            if warm {
                assert_eq!(jobs, 0);
            }
            for _ in 0..jobs {
                let task = block_on(rx.recv()).unwrap();
                let _ = e.handle_engine_task(task);
            }
            let settled = start.elapsed().as_nanos();
            let mut digest = DefaultHasher::new();
            for k in e.store.stroke_keys_as_rendered_intersecting_bounds(view) {
                assert!(matches!(
                    e.store.render_comp_state(k),
                    Some(RenderCompState::Complete | RenderCompState::ForViewport(_))
                ));
                if !warm {
                    assert!(e.store.holds_images(k));
                }
                k.data().as_ffi().hash(&mut digest);
            }
            if run > 0 {
                println!(
                    "ROW,{run},{step},{query},{dispatch},{settled},{},{jobs},{:016x}",
                    keys.len(),
                    digest.finish()
                );
            }
        }
    }
}
