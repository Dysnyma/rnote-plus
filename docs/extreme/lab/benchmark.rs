//! Test-only probe copied into archived source trees by run.ps1.
use super::{StrokeKey, StrokeStore};
use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::store::render_comp::RenderCompState;
use crate::strokes::{BrushStroke, Content, Stroke};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rnote_compose::penpath::Element;
use rnote_compose::shapes::Shapeable;
use rnote_compose::{PenPath, Style};
use slotmap::Key;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

fn document(count: usize) -> Engine {
    let mut engine = Engine::default();
    for i in 0..count {
        let origin = Vector2::new((i % 100) as f64 * 80.0, (i / 100) as f64 * 50.0);
        let path = PenPath::try_from_elements((0..9).map(|j| {
            Element::new(
                origin + Vector2::new(j as f64 * 4.0, ((i + j) % 5) as f64 * 2.0),
                (j + 1) as f64 / 10.0,
            )
        }))
        .unwrap();
        engine.store.insert_stroke(
            Stroke::BrushStroke(BrushStroke::from_penpath(path, Style::default())),
            None,
        );
    }
    engine
}

fn row(case: &str, n: usize, sample: usize, start: Instant) {
    emit(case, n, sample, start.elapsed().as_nanos());
}

fn emit(case: &str, n: usize, sample: usize, nanos: u128) {
    if sample != 0 {
        println!("LAB,{case},{n},{sample},{nanos}");
    }
}

fn measure<T>(case: &str, n: usize, samples: usize, mut work: impl FnMut() -> T) -> T {
    let mut result = None;
    for sample in 0..=samples {
        drop(result.take());
        let start = Instant::now();
        result = Some(black_box(work()));
        row(case, n, sample, start);
    }
    result.unwrap()
}

fn viewport(step: u32) -> Aabb {
    let offset = Vector2::new(f64::from(step) * 45.0, 0.0);
    Aabb::new(offset, offset + Vector2::new(960.0, 420.0))
}

fn queries(store: &StrokeStore) -> impl Iterator<Item = Vec<StrokeKey>> + '_ {
    (0..100).map(|step| store.keys_sorted_chrono_intersecting_bounds(viewport(step)))
}

fn encode(engine: &Engine) -> Vec<u8> {
    futures::executor::block_on(engine.save_as_rnote_bytes("synthetic.rnote".to_owned()))
        .unwrap()
        .unwrap()
}

fn decode(bytes: Vec<u8>) -> EngineSnapshot {
    futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap()
}

fn run_controls(engine: &Engine, snapshot: &EngineSnapshot, n: usize, samples: usize) {
    // Use the retained fixture independently of rebuild timings and drop stores between samples.
    let loaded = measure("store_load", n, samples, || {
        let mut store = StrokeStore::default();
        let _ = store.import_from_snapshot(black_box(snapshot));
        store
    });
    assert_eq!(loaded.keys_unordered().len(), n);

    let hits = measure("query_100", n, samples, || {
        queries(&loaded)
            .map(|keys| black_box(keys).len())
            .sum::<usize>()
    });
    let mut ordered = DefaultHasher::new();
    for keys in queries(&loaded) {
        keys.len().hash(&mut ordered);
        for key in keys {
            key.data().as_ffi().hash(&mut ordered);
        }
    }
    println!("CHECK,query,{n},{hits},{:016x}", ordered.finish());
    drop(loaded);

    let bytes = measure("encode", n, samples, || encode(engine));
    let mut fingerprint = DefaultHasher::new();
    bytes.hash(&mut fingerprint);
    println!(
        "CHECK,encoded,{n},{},{:016x}",
        bytes.len(),
        fingerprint.finish()
    );
    let decoded = measure("decode", n, samples, || decode(bytes.clone()));
    assert_eq!(decoded.stroke_components.len(), n);
}

fn split_optimized(snapshot: &EngineSnapshot, n: usize, samples: usize) {
    for sample in 0..=samples {
        let mut store = StrokeStore::default();
        let start = Instant::now();
        let _ = store.clear();
        store.stroke_components = Arc::clone(&snapshot.stroke_components);
        store.chrono_components = Arc::clone(&snapshot.chrono_components);
        store.chrono_counter = snapshot.chrono_counter;
        let prepare = start.elapsed().as_nanos();

        let start = Instant::now();
        let strokes = Arc::make_mut(&mut store.stroke_components);
        let clone_slotmap = start.elapsed().as_nanos();
        let start = Instant::now();
        for stroke in strokes.values_mut() {
            Arc::make_mut(stroke).update_geometry();
        }
        let geometry = start.elapsed().as_nanos();

        let start = Instant::now();
        let bounds = strokes
            .iter()
            .map(|(key, stroke)| (key, stroke.bounds()))
            .collect();
        let collect_bounds = start.elapsed().as_nanos();
        let start = Instant::now();
        store.key_tree.rebuild_from_vec(bounds);
        let bulk_tree = start.elapsed().as_nanos();

        let start = Instant::now();
        store.rebuild_selection_components_slotmap();
        let selection = start.elapsed().as_nanos();
        let start = Instant::now();
        store.rebuild_trash_components_slotmap();
        let trash = start.elapsed().as_nanos();
        let start = Instant::now();
        store.rebuild_render_components_slotmap();
        let render = start.elapsed().as_nanos();
        let start = Instant::now();
        let _ = store.clear_history(store.create_history_entry());
        let history = start.elapsed().as_nanos();
        black_box(store);
        for (case, nanos) in [
            ("prepare_empty_store", prepare),
            ("clone_slotmap", clone_slotmap),
            ("geometry_with_stroke_cow", geometry),
            ("collect_bounds", collect_bounds),
            ("bulk_tree", bulk_tree),
            ("selection", selection),
            ("trash", trash),
            ("render_component", render),
            ("initial_history", history),
        ] {
            emit(case, n, sample, nanos);
        }
    }
}

fn render_cpu(snapshot: &EngineSnapshot, n: usize, samples: usize) {
    let mut engine = Engine::default();
    let _ = engine.store.import_from_snapshot(snapshot);
    // Model an already-warm visible cache, without allocating pixel buffers or spawning Cairo jobs.
    for (_, component) in engine.store.render_components.iter_mut() {
        component.state = RenderCompState::Complete;
    }
    let tx = engine.engine_tasks_tx();
    measure("warm_viewport_scan", n, samples, || {
        engine
            .store
            .regenerate_rendering_in_viewport_threaded(tx.clone(), false, viewport(0), 1.0);
    });
}

#[test]
#[ignore = "standalone performance lab"]
fn performance_lab() {
    assert!(!cfg!(debug_assertions));
    let parse = |key| std::env::var(key).unwrap().parse::<usize>().unwrap();
    let n = parse("RNOTE_LAB_STROKES");
    let samples = parse("RNOTE_LAB_SAMPLES");
    assert!(n > 0 && samples > 0);
    let engine = document(n);
    let snapshot = engine.take_snapshot();
    assert_eq!(snapshot.stroke_components.len(), n);
    match std::env::var("RNOTE_LAB_MODE").unwrap().as_str() {
        "compare" => run_controls(&engine, &snapshot, n, samples),
        "phases" => split_optimized(&snapshot, n, samples),
        "render" => render_cpu(&snapshot, n, samples),
        "scale" => {
            let store = measure("store_load", n, samples, || {
                let mut store = StrokeStore::default();
                let _ = store.import_from_snapshot(&snapshot);
                store
            });
            assert_eq!(store.keys_unordered().len(), n);
        }
        mode => panic!("unknown lab mode {mode}"),
    }
}
