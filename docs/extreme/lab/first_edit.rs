//! Injected into the existing viewport fixture module in a disposable git archive.
use super::*;
use rnote_compose::penevent::PenEvent;
use std::{collections::HashSet, sync::Arc};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn stage(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    ms(t)
}

#[test]
#[ignore = "release latency probe"]
fn first_edit() {
    assert!(!cfg!(debug_assertions));
    let n: usize = env::var("COUNT").unwrap().parse().unwrap();
    let mode = env::var("TRACE").unwrap();
    if mode == "init" {
        for round in 0..2 {
            let pool = stage(|| {
                std::hint::black_box(rayon::current_num_threads());
            });
            let text = stage(|| {
                std::hint::black_box(piet_cairo::CairoText::new());
            });
            let mut e = Engine::default();
            let k = e.store.insert_stroke(brush(1), None);
            let raster = stage(|| {
                e.store.regenerate_rendering_for_stroke(
                    k,
                    Aabb::new(Vector2::ZERO, Vector2::splat(400.)),
                    1.,
                );
            });
            println!("INIT,{round},{pool},{text},{raster}");
        }
        return;
    }
    let mut pristine = None;
    for (i, op) in mode.split('+').enumerate() {
        let start = Instant::now();
        let mut e = if let Some(s) = &pristine {
            let mut e = Engine::default();
            let _ = e.store.import_from_snapshot(s);
            e
        } else if n == 0 && op != "pdf" {
            Engine::default()
        } else {
            fixture(
                match op {
                    "pdf" => "pdf",
                    "mixed" => "mixed",
                    "dense" => "dense",
                    "overlap" => "overlap",
                    _ => "pan",
                },
                n,
            )
        };
        if i == 0 && n > 0 && mode.contains('+') {
            pristine = Some(EngineSnapshot {
                stroke_components: e.store.stroke_components.clone(),
                chrono_components: e.store.chrono_components.clone(),
                chrono_counter: e.store.chrono_counter,
                ..Default::default()
            });
        }
        let mut rx = e.take_engine_tasks_rx().unwrap();
        let tx = e.engine_tasks_tx();
        let mut drain = |e: &mut Engine| {
            let count = e.store.render_queue.counts().0;
            for _ in 0..count {
                let _ = e.handle_engine_task(block_on(rx.recv()).unwrap());
            }
            assert_eq!(e.store.render_queue.counts(), (0, 0, 0));
            count
        };
        let view = Aabb::new(Vector2::ZERO, Vector2::new(960., 420.));
        let setup = ms(start);
        let mut first = 0.;
        let mut initial_jobs = 0;
        if !matches!(op, "cold" | "coldpen" | "cow" | "dense" | "overlap") {
            first = stage(|| {
                e.store
                    .regenerate_rendering_in_viewport_threaded(tx.clone(), false, view, 1.);
                initial_jobs = drain(&mut e);
            });
        }
        let mut keys = e.store.stroke_components.keys();
        let k = keys.next();
        drop(keys);
        let mut area = view;
        let mut scale = 1.;
        let prep = stage(|| {
            if matches!(op, "undo" | "redo") {
                e.store.insert_stroke(brush(1), None);
                let _ = e.store.record(Instant::now());
                if op == "redo" {
                    let _ = e.store.undo(Instant::now());
                }
            }
        });
        let t = Instant::now();
        let mut parts = [0.; 4];
        let mut key = None;
        match op {
            "pen" | "coldpen" => {
                // Timing-sensitive builders must see identical sample timestamps,
                // even when the renderer consumes very different CPU time.
                let epoch = Instant::now() - std::time::Duration::from_millis(100);
                let mut send = |j: usize| {
                    let element = Element::new(
                        Vector2::new(80. + j as f64 * 2., 60. + (j % 4) as f64),
                        0.1 + 0.07 * j as f64,
                    );
                    let modifier_keys = HashSet::new();
                    let event = if j == 12 {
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
                    let _ = e.handle_pen_event(
                        event,
                        None,
                        epoch + std::time::Duration::from_millis(j as u64 * 5),
                    );
                };
                parts[0] = stage(|| send(0));
                parts[1] = stage(|| {
                    for j in 1..12 {
                        send(j)
                    }
                });
                parts[2] = stage(|| send(12));
                assert_eq!(e.store.stroke_components.len(), n + 1);
            }
            "cow" => {
                parts[0] = stage(|| {
                    std::hint::black_box(Arc::make_mut(&mut e.store.stroke_components));
                });
                parts[1] = stage(|| {
                    std::hint::black_box(Arc::make_mut(&mut e.store.trash_components));
                });
                parts[2] = stage(|| {
                    std::hint::black_box(Arc::make_mut(&mut e.store.chrono_components));
                });
                parts[3] = stage(|| {
                    e.store.insert_stroke(brush(1), None);
                });
            }
            "delete" => e.store.set_trashed(k.unwrap(), true),
            "move" => e
                .store
                .translate_strokes(&[k.unwrap()], Vector2::new(5., 1.)),
            "erase" => {
                let _ = e.store.trash_colliding_strokes(
                    Aabb::new(Vector2::new(-5., -5.), Vector2::new(55., 35.)),
                    view,
                );
            }
            "undo" => {
                let _ = e.store.undo(Instant::now());
                assert_eq!(e.store.stroke_components.len(), n);
            }
            "redo" => {
                let _ = e.store.redo(Instant::now());
                assert_eq!(e.store.stroke_components.len(), n + 1);
            }
            "pan" | "pdf" | "mixed" => {
                let p = Vector2::new(0., if op == "pan" { 90. } else { 650. });
                area = Aabb::new(p, p + view.maxs);
            }
            "zoom" => {
                scale = 1.5;
                let _ = e.camera.zoom_to(scale);
                area = Aabb::new(view.mins, view.maxs / scale);
            }
            "dense" | "overlap" => {
                parts[0] = stage(|| {
                    std::hint::black_box(e.store.stroke_keys_as_rendered_intersecting_bounds(view));
                });
            }
            "save" => {
                parts[0] = stage(|| {
                    let bytes = block_on(e.save_as_rnote_bytes("probe.rnote".into())).unwrap();
                    assert!(!bytes.unwrap().is_empty());
                });
            }
            "cold" | "add" => {
                key = Some(e.store.insert_stroke(brush(1), None));
            }
            _ => panic!("unknown op"),
        }
        let action = ms(t);
        let history = if matches!(op, "add" | "delete" | "move" | "erase") {
            stage(|| {
                let _ = e.store.record(Instant::now());
            })
        } else {
            0.
        };
        let mut dispatch = 0.;
        let mut settle = 0.;
        let mut jobs = 0;
        if !matches!(op, "cow" | "dense" | "overlap" | "save") {
            dispatch = stage(|| {
                e.store.regenerate_rendering_in_viewport_threaded(
                    tx.clone(),
                    op == "zoom",
                    area,
                    scale,
                )
            });
            settle = stage(|| jobs = drain(&mut e));
        }
        let end = ms(start);
        if let Some(k) = key {
            assert!(e.store.holds_images(k));
        }
        let active = e.store.active_render_keys.len();
        let mut digest = DefaultHasher::new();
        let mut bytes = 0;
        for k in e.store.stroke_keys_as_rendered_intersecting_bounds(area) {
            for image in &e.store.render_components[k].images {
                bytes += image.data.len();
                digest.write(&image.data);
            }
        }
        let pixels = digest.finish();
        let mut path = DefaultHasher::new();
        if matches!(op, "pen" | "coldpen") {
            let k = e.store.stroke_components.keys().last().unwrap();
            let Stroke::BrushStroke(b) = &**e.store.stroke_components.get(k).unwrap() else {
                panic!()
            };
            path.write(&serde_json::to_vec(&b.path).unwrap());
        }
        let geometry = path.finish();
        let close = stage(|| drop(e));
        let [a, b, c, d] = parts;
        println!(
            "EDIT,{i},{op},{n},{setup},{first},{initial_jobs},{prep},{action},{a},{b},{c},{d},{history},{dispatch},{settle},{jobs},{active},{end},{close},{bytes},{pixels},{geometry}"
        );
    }
}
