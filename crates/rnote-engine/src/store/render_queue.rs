//! UI-thread render admission. Pending entries hold no stroke snapshots or pixels.
use super::{
    StrokeKey, StrokeStore,
    render_comp::{RENDER_IMAGE_SCALE_TOLERANCE, RenderCompState},
};
use crate::{
    engine::{EngineTask, EngineTaskSender},
    strokes::{Content, content::GeneratedContentImages},
};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};
use tracing::error;

// Includes finished results still waiting in the engine channel.
pub(super) const MAX_OUTSTANDING: usize = 32;

#[derive(Debug)]
struct Request {
    id: u64,
    area: Aabb,
    scale: f64,
    // Only launched jobs allocate a cancellation token.
    token: Option<Arc<()>>,
}

#[derive(Debug, Default)]
pub(super) struct RenderQueue {
    next: u64,
    requests: HashMap<StrokeKey, Request>,
    waiting: VecDeque<(StrokeKey, u64)>,
    outstanding: HashSet<u64>,
}

impl RenderQueue {
    pub(super) fn covers(
        &self,
        key: StrokeKey,
        required: Aabb,
        scale: f64,
        bounds: impl FnOnce() -> Aabb,
    ) -> bool {
        self.requests.get(&key).is_some_and(|r| {
            r.scale == scale && (r.area.contains(&required) || r.area.contains(&bounds()))
        })
    }

    pub(super) fn cancel(&mut self, key: StrokeKey) {
        self.requests.remove(&key);
        // Amortize removal of obsolete FIFO entries under rapid repeated invalidation.
        if self.waiting.len() > self.requests.len() * 2 + MAX_OUTSTANDING {
            self.waiting
                .retain(|(k, id)| self.requests.get(k).is_some_and(|r| r.id == *id));
        }
    }

    pub(super) fn cancel_all(&mut self) {
        // Keep IDs and outstanding slots until the old results are consumed, even across loads.
        self.requests = HashMap::new();
        self.waiting = VecDeque::new();
    }

    pub(super) fn enqueue(&mut self, key: StrokeKey, area: Aabb, scale: f64, visible_page: bool) {
        self.cancel(key);
        self.next += 1;
        let id = self.next;
        self.requests.insert(
            key,
            Request {
                id,
                area,
                scale,
                token: None,
            },
        );
        // Start visible document pages alongside the first annotation batch.
        // This changes admission order only. Compositing still follows layer and time.
        if visible_page {
            self.waiting.push_front((key, id));
        } else {
            self.waiting.push_back((key, id));
        }
    }

    #[cfg(test)]
    pub(super) fn counts(&self) -> (usize, usize, usize) {
        (
            self.requests.len(),
            self.waiting.len(),
            self.outstanding.len(),
        )
    }
}

impl StrokeStore {
    pub(super) fn dispatch_render_jobs(&mut self, tx: &EngineTaskSender) {
        let queue = &mut self.render_queue;
        while queue.outstanding.len() < MAX_OUTSTANDING {
            let Some((key, id)) = queue.waiting.pop_front() else {
                break;
            };
            let Some(request) = queue.requests.get_mut(&key).filter(|r| r.id == id) else {
                continue;
            };
            let Some(stroke) = self.stroke_components.get(key).cloned() else {
                queue.requests.remove(&key);
                continue;
            };
            let area = request.area;
            let scale = request.scale;
            let token = Arc::downgrade(request.token.insert(Arc::new(())));
            queue.outstanding.insert(id);
            let tx = tx.clone();
            rayon::spawn(move || {
                let images = if token.strong_count() == 0 {
                    None
                } else {
                    stroke
                        .gen_images(area, scale)
                        .map_err(|err| error!("Render {key:?}: {err:?}"))
                        .ok()
                        .filter(|_| token.strong_count() != 0)
                };
                // Even cancellation and errors release an admission slot on the UI thread.
                tx.send(EngineTask::UpdateStrokeWithImages { key, id, images });
            });
        }
    }

    pub(crate) fn finish_render_job(
        &mut self,
        tx: &EngineTaskSender,
        key: StrokeKey,
        id: u64,
        images: Option<GeneratedContentImages>,
        scale: f64,
    ) -> bool {
        if !self.render_queue.outstanding.remove(&id) {
            return false;
        }
        let mut redraw = false;
        if self
            .render_queue
            .requests
            .get(&key)
            .is_some_and(|r| r.id == id)
        {
            let request = self.render_queue.requests.remove(&key).unwrap();
            if self.render_comp_state(key) == Some(RenderCompState::BusyRenderingInTask) {
                if let Some(images) = images
                    && (request.scale - scale).abs() < RENDER_IMAGE_SCALE_TOLERANCE
                {
                    self.replace_rendering_with_images(key, images);
                    redraw = true;
                } else {
                    self.set_rendering_dirty(key);
                }
            }
        }
        self.dispatch_render_jobs(tx);
        redraw
    }
}
