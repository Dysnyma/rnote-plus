use super::chrono_comp::StrokeLayer;
use crate::engine::EngineSnapshot;
use crate::strokes::{BrushStroke, Stroke};
use crate::{Engine, StrokeStore};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rnote_compose::penpath::Element;
use rnote_compose::{PenPath, Style};
use std::hint::black_box;
use std::time::Instant;

fn synthetic_document(count: usize) -> Engine {
    let mut engine = Engine::default();
    for i in 0..count {
        let origin = Vector2::new((i % 100) as f64 * 80.0, (i / 100) as f64 * 50.0);
        let elements = (0..9).map(|j| {
            Element::new(
                origin + Vector2::new(j as f64 * 4.0, ((i + j) % 5) as f64 * 2.0),
                (j + 1) as f64 / 10.0,
            )
        });
        let path = PenPath::try_from_elements(elements).unwrap();
        engine.store.insert_stroke(
            Stroke::BrushStroke(BrushStroke::from_penpath(path, Style::default())),
            Some(StrokeLayer::default()),
        );
    }
    engine
}

fn measure<T>(scenario: &str, count: usize, samples: usize, mut run: impl FnMut() -> T) -> T {
    // Warm the allocator and worker pool before collecting samples.
    black_box(run());
    let mut durations = Vec::with_capacity(samples);
    let mut result = None;
    for _ in 0..samples {
        drop(result.take());
        let start = Instant::now();
        result = Some(black_box(run()));
        durations.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    durations.sort_by(f64::total_cmp);
    let mean = durations.iter().sum::<f64>() / samples as f64;
    let median = durations[samples / 2];
    println!("{scenario},{count},{samples},{mean:.3},{median:.3}");
    result.unwrap()
}

#[test]
#[ignore = "performance benchmark; run explicitly with --release and --nocapture"]
fn extreme_baseline() {
    assert!(!cfg!(debug_assertions), "run with --release");
    let samples = std::env::var("RNOTE_BENCH_SAMPLES")
        .map(|value| value.parse::<usize>().expect("positive sample count"))
        .unwrap_or(5);
    assert!(samples > 0);
    println!("scenario,strokes,samples,mean_ms,median_ms");

    for count in [1_000, 10_000, 100_000] {
        let engine = synthetic_document(count);
        let snapshot = engine.take_snapshot();
        assert_eq!(snapshot.stroke_components.len(), count);
        let loaded = measure("store_load", count, samples, || {
            let mut store = StrokeStore::default();
            let _ = store.import_from_snapshot(black_box(&snapshot));
            store
        });
        assert_eq!(loaded.keys_unordered().len(), count);

        let hits = measure("viewport_query_100", count, samples, || {
            (0..100)
                .map(|step| {
                    let offset = Vector2::new(f64::from(step) * 45.0, 0.0);
                    let bounds = Aabb::new(offset, offset + Vector2::new(960.0, 420.0));
                    black_box(loaded.keys_sorted_chrono_intersecting_bounds(bounds)).len()
                })
                .sum::<usize>()
        });
        assert!(hits > 0);
        drop(loaded);

        let bytes = measure("rnote_encode", count, samples, || {
            futures::executor::block_on(engine.save_as_rnote_bytes("synthetic.rnote".to_owned()))
                .unwrap()
                .unwrap()
        });
        let decoded = measure("rnote_decode", count, samples, || {
            futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes.clone()))
                .unwrap()
        });
        assert_eq!(decoded.stroke_components.len(), count);
    }
}
