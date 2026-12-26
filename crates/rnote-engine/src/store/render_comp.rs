// Imports
use super::{Stroke, StrokeKey, StrokeStore};
use crate::Drawable;
use crate::Image;
use crate::engine::EngineTaskSender;
use crate::strokes::Content;
use crate::strokes::content::GeneratedContentImages;
use p2d::bounding_volume::{Aabb, BoundingVolume};
use rnote_compose::ext::AabbExt;
use rnote_compose::shapes::Shapeable;
use tracing::error;

/// The tolerance where check between scale-factors are considered "equal".
pub(crate) const RENDER_IMAGE_SCALE_TOLERANCE: f64 = 0.01;
/// The factor for which the rendering for the current viewport is extended by.
/// For example:: 1.0 means the viewport is extended by its own extents on all sides.
///
/// Used when checking rendering for new zooms or a moved viewport.
/// There is a trade off: a larger value will consume more memory, a smaller value will mean more stuttering on zooms and when moving the view.
pub const VIEWPORT_EXTENTS_MARGIN_FACTOR: f64 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RenderCompState {
    Complete,
    ForViewport(Aabb),
    BusyRenderingInTask,
    Dirty,
}

impl Default for RenderCompState {
    fn default() -> Self {
        Self::Dirty
    }
}

#[derive(Debug, Clone)]
pub struct RenderComponent {
    pub(super) state: RenderCompState,
    tracked: bool,
    in_view: bool,
    pub(super) images: Vec<Image>,
    #[cfg(feature = "ui")]
    pub(super) rendernodes: Vec<gtk4::gsk::RenderNode>,
}

impl Default for RenderComponent {
    fn default() -> Self {
        Self {
            state: RenderCompState::default(),
            tracked: false,
            in_view: false,
            images: vec![],
            #[cfg(feature = "ui")]
            rendernodes: vec![],
        }
    }
}

impl StrokeStore {
    // Register every producer, including synchronous brush previews and duplicated images.
    fn track_rendering(&mut self, key: StrokeKey) {
        if let Some(component) = self.render_components.get_mut(key)
            && !component.tracked
        {
            component.tracked = true;
            self.active_render_keys.push(key);
        }
    }

    pub(crate) fn invalidate_rendering(&mut self) {
        self.render_queue.cancel_all();
        for &key in &self.active_render_keys {
            if let Some(component) = self.render_components.get_mut(key) {
                component.state = RenderCompState::Dirty;
            }
        }
    }

    /// Rebuild the slotmap with empty render components with the keys returned from the stroke components.
    pub(crate) fn rebuild_render_components_slotmap(&mut self) {
        self.active_render_keys.clear();
        self.render_components = slotmap::SecondaryMap::new();
        self.stroke_components.keys().for_each(|key| {
            self.render_components
                .insert(key, RenderComponent::default());
        });
    }

    /// Rebuild the render components slotmap while retaining the components for all currently stored strokes
    pub(crate) fn rebuild_retain_valid_keys_render_components(&mut self) {
        self.active_render_keys
            .retain(|&k| self.stroke_components.contains_key(k));
        self.render_components
            .retain(|k, _| self.stroke_components.contains_key(k));
        self.stroke_components.keys().for_each(|k| {
            if !self.render_components.contains_key(k) {
                self.render_components.insert(k, RenderComponent::default());
            }
        });
    }

    /// Ability if rendering is supported.
    #[allow(unused)]
    pub(crate) fn can_render(&self, key: StrokeKey) -> bool {
        self.render_components.get(key).is_some()
    }

    pub(crate) fn render_comp_state(&self, key: StrokeKey) -> Option<RenderCompState> {
        self.render_components
            .get(key)
            .map(|render_comp| render_comp.state)
    }

    pub(crate) fn set_rendering_dirty(&mut self, key: StrokeKey) {
        self.render_queue.cancel(key);
        if let Some(render_comp) = self.render_components.get_mut(key) {
            render_comp.state = RenderCompState::Dirty;
        }
    }

    #[allow(unused)]
    pub(crate) fn holds_images(&self, key: StrokeKey) -> bool {
        self.render_components
            .get(key)
            .map(|s| !s.images.is_empty())
            .unwrap_or(false)
    }

    pub(crate) fn regenerate_rendering_for_stroke(
        &mut self,
        key: StrokeKey,
        viewport: Aabb,
        image_scale: f64,
    ) {
        self.track_rendering(key);
        if let Some(stroke) = self.stroke_components.get(key)
            && let Some(render_comp) = self.render_components.get_mut(key)
        {
            if render_comp.state == RenderCompState::BusyRenderingInTask {
                return;
            }

            let viewport_extended =
                viewport.extend_by(viewport.extents() * VIEWPORT_EXTENTS_MARGIN_FACTOR);

            match stroke.gen_images(viewport_extended, image_scale) {
                Ok(GeneratedContentImages::Partial { images, viewport }) => {
                    #[cfg(feature = "ui")]
                    match Image::images_to_rendernodes(&images) {
                        Ok(rendernodes) => {
                            render_comp.rendernodes = rendernodes;
                            render_comp.images = images;
                            render_comp.state = RenderCompState::ForViewport(viewport);
                        }
                        Err(e) => {
                            render_comp.state = RenderCompState::Dirty;
                            error!(
                                "Creating rendernodes from partial images failed while regenerating stroke rendering, Err: {e:?}"
                            );
                        }
                    }
                    #[cfg(not(feature = "ui"))]
                    {
                        render_comp.images = images;
                        render_comp.state = RenderCompState::ForViewport(viewport);
                    }
                }
                Ok(GeneratedContentImages::Full(images)) => {
                    #[cfg(feature = "ui")]
                    match Image::images_to_rendernodes(&images) {
                        Ok(rendernodes) => {
                            render_comp.rendernodes = rendernodes;
                            render_comp.images = images;
                            render_comp.state = RenderCompState::Complete;
                        }
                        Err(e) => {
                            render_comp.state = RenderCompState::Dirty;
                            error!(
                                "Creating rendernodes from full images failed while regenerating stroke rendering, Err: {e:?}"
                            );
                        }
                    }
                    #[cfg(not(feature = "ui"))]
                    {
                        render_comp.images = images;
                        render_comp.state = RenderCompState::Complete;
                    }
                }
                Err(e) => {
                    render_comp.state = RenderCompState::Dirty;
                    error!("Generating images for stroke with key {key:?} failed, Err: {e:?}");
                }
            }
        }
    }

    pub(crate) fn regenerate_rendering_for_strokes(
        &mut self,
        keys: &[StrokeKey],
        viewport: Aabb,
        image_scale: f64,
    ) {
        for &key in keys {
            self.regenerate_rendering_for_stroke(key, viewport, image_scale);
        }
    }

    pub(crate) fn regenerate_rendering_for_stroke_threaded(
        &mut self,
        tasks_tx: EngineTaskSender,
        key: StrokeKey,
        viewport: Aabb,
        image_scale: f64,
    ) {
        if self.trashed(key) == Some(true) {
            return;
        }
        let extended = viewport.extend_by(viewport.extents() * VIEWPORT_EXTENTS_MARGIN_FACTOR);
        if self.render_comp_state(key) == Some(RenderCompState::BusyRenderingInTask)
            && self.render_queue.covers(key, viewport, image_scale, || {
                self.stroke_components[key].bounds()
            })
        {
            return;
        }
        if self.render_components.contains_key(key) {
            self.track_rendering(key);
            self.render_components[key].state = RenderCompState::BusyRenderingInTask;
            self.render_queue.enqueue(key, extended, image_scale, false);
            self.dispatch_render_jobs(&tasks_tx);
        }
    }

    pub(crate) fn regenerate_rendering_for_strokes_threaded(
        &mut self,
        tasks_tx: EngineTaskSender,
        keys: &[StrokeKey],
        viewport: Aabb,
        image_scale: f64,
    ) {
        for &key in keys {
            self.regenerate_rendering_for_stroke_threaded(
                tasks_tx.clone(),
                key,
                viewport,
                image_scale,
            );
        }
    }

    /// Regenerate the rendering of all keys for the given viewport that need to be rerendered.
    pub(crate) fn regenerate_rendering_in_viewport_threaded(
        &mut self,
        tasks_tx: EngineTaskSender,
        force_regenerate: bool,
        viewport: Aabb,
        image_scale: f64,
    ) {
        let extended = viewport.extend_by(viewport.extents() * VIEWPORT_EXTENTS_MARGIN_FACTOR);
        let required =
            viewport.extend_by(viewport.extents() * VIEWPORT_EXTENTS_MARGIN_FACTOR * 0.7);
        #[cfg(feature = "ui")]
        let query = self
            .render_queue
            .stats
            .as_ref()
            .map(|_| std::time::Instant::now());
        let candidates = if self.editing.is_empty() && self.key_tree.fully_covered_by(extended) {
            self.render_components.keys().collect()
        } else {
            self.keys_unordered_intersecting_bounds(extended)
        };
        #[cfg(feature = "ui")]
        if let Some(t) = query
            && let Some(stats) = &mut self.render_queue.stats
        {
            stats.query_us = t.elapsed().as_secs_f64() * 1e6;
            stats.candidates = candidates.len();
            stats.queries += 1;
        }
        for key in candidates {
            if self.trashed(key) == Some(true) {
                continue;
            }
            let Some(component) = self.render_components.get_mut(key) else {
                continue;
            };
            component.in_view = true;
            #[cfg(feature = "ui")]
            if let Some(stats) = &mut self.render_queue.stats {
                stats.eligible += 1;
                if !force_regenerate
                    && (component.state == RenderCompState::Complete
                        || matches!(component.state,RenderCompState::ForViewport(old) if old.contains(&required)))
                {
                    stats.cache_hits += 1;
                }
            }
            if !force_regenerate {
                match component.state {
                    RenderCompState::Complete => continue,
                    RenderCompState::BusyRenderingInTask
                        if self.render_queue.covers(key, required, image_scale, || {
                            self.stroke_components[key].bounds()
                        }) =>
                    {
                        continue;
                    }
                    RenderCompState::ForViewport(old) if old.contains(&required) => continue,
                    _ => {}
                }
            }
            component.state = RenderCompState::BusyRenderingInTask;
            self.track_rendering(key);
            let visible_page = self
                .chrono_components
                .get(key)
                .is_some_and(|c| c.layer == super::chrono_comp::StrokeLayer::Document)
                && viewport.intersects(&self.stroke_components[key].bounds());
            self.render_queue
                .enqueue(key, extended, image_scale, visible_page);
        }

        // Only resident resources or in-flight work can need eviction.
        self.active_render_keys.retain(|&key| {
            let Some(component) = self.render_components.get_mut(key) else {
                return false;
            };
            if std::mem::take(&mut component.in_view) {
                true
            } else {
                self.render_queue.cancel(key);
                *component = RenderComponent::default();
                false
            }
        });
        self.dispatch_render_jobs(&tasks_tx);
    }

    /// Clear all rendering for all strokes.
    pub(crate) fn clear_rendering(&mut self) {
        self.render_queue.cancel_all();
        for key in self.active_render_keys.drain(..) {
            if let Some(component) = self.render_components.get_mut(key) {
                *component = RenderComponent::default();
            }
        }
    }

    /// Generate images and appends them to the render component for the last segments of brushstrokes.
    ///
    /// For other strokes the rendering is regenerated completely.
    pub(crate) fn append_rendering_last_segments(
        &mut self,
        tasks_tx: EngineTaskSender,
        key: StrokeKey,
        n_last_segments: usize,
        viewport: Aabb,
        image_scale: f64,
    ) {
        self.track_rendering(key);
        if let Some(stroke) = self.stroke_components.get(key)
            && let Some(render_comp) = self.render_components.get_mut(key)
        {
            match stroke.as_ref() {
                Stroke::BrushStroke(brushstroke) => {
                    match brushstroke.gen_image_for_last_segments(n_last_segments, image_scale) {
                        Ok(Some(image)) => {
                            #[cfg(feature = "ui")]
                            match Image::images_to_rendernodes([&image]) {
                                Ok(mut rendernodes) => {
                                    render_comp.rendernodes.append(&mut rendernodes);
                                    render_comp.images.push(image);
                                }
                                Err(e) => {
                                    render_comp.state = RenderCompState::Dirty;
                                    error!(
                                        "Failed to generated rendernodes while appending last segments rendering, Err: {e:?}"
                                    );
                                }
                            }
                            #[cfg(not(feature = "ui"))]
                            {
                                render_comp.images.push(image);
                            }
                        }

                        Ok(None) => {}
                        Err(e) => {
                            render_comp.state = RenderCompState::Dirty;
                            error!(
                                "Failed to generate image while appending last segments rendering, Err: {e:?}"
                            );
                        }
                    }
                }
                // regenerate everything for strokes that don't support generating svgs for the last added elements
                Stroke::ShapeStroke(_)
                | Stroke::TextStroke(_)
                | Stroke::VectorImage(_)
                | Stroke::BitmapImage(_) => {
                    self.regenerate_rendering_for_stroke_threaded(
                        tasks_tx,
                        key,
                        viewport,
                        image_scale,
                    );
                }
            }
        }
    }

    /// Replace the entire current rendering with the given new images.
    ///
    /// Also updates the render component state.
    pub(crate) fn replace_rendering_with_images(
        &mut self,
        key: StrokeKey,
        images: GeneratedContentImages,
    ) {
        self.render_queue.cancel(key);
        self.track_rendering(key);
        if let Some(render_comp) = self.render_components.get_mut(key) {
            match images {
                GeneratedContentImages::Partial { images, viewport } => {
                    #[cfg(feature = "ui")]
                    match Image::images_to_rendernodes(&images) {
                        Ok(rendernodes) => {
                            render_comp.rendernodes = rendernodes;
                            render_comp.images = images;
                            render_comp.state = RenderCompState::ForViewport(viewport);
                        }
                        Err(e) => {
                            error!(
                                "Generating rendernodes failed while replacing rendering with partial images, Err: {e:?}"
                            );
                            render_comp.state = RenderCompState::Dirty;
                        }
                    }
                    #[cfg(not(feature = "ui"))]
                    {
                        render_comp.images = images;
                        render_comp.state = RenderCompState::ForViewport(viewport);
                    }
                }
                GeneratedContentImages::Full(images) => {
                    #[cfg(feature = "ui")]
                    match Image::images_to_rendernodes(&images) {
                        Ok(rendernodes) => {
                            render_comp.rendernodes = rendernodes;
                            render_comp.images = images;
                            render_comp.state = RenderCompState::Complete;
                        }
                        Err(e) => {
                            error!(
                                "Generating rendernodes failed while replacing rendering with full images, Err: {e:?}"
                            );
                            render_comp.state = RenderCompState::Dirty;
                        }
                    }
                    #[cfg(not(feature = "ui"))]
                    {
                        render_comp.images = images;
                        render_comp.state = RenderCompState::Complete;
                    }
                }
            }
        }
    }

    /// Appends the images to the render component of the stroke.
    ///
    /// Not modifying the render component state, that is the responsibility of the caller.
    pub(crate) fn append_rendering_images(
        &mut self,
        key: StrokeKey,
        images: GeneratedContentImages,
    ) {
        self.track_rendering(key);
        if let Some(render_comp) = self.render_components.get_mut(key) {
            match images {
                GeneratedContentImages::Partial {
                    mut images,
                    viewport: _,
                }
                | GeneratedContentImages::Full(mut images) => {
                    #[cfg(feature = "ui")]
                    match Image::images_to_rendernodes(&images) {
                        Ok(mut rendernodes) => {
                            render_comp.rendernodes.append(&mut rendernodes);
                            render_comp.images.append(&mut images);
                        }
                        Err(e) => {
                            error!(
                                "Generating rendernodes failed while appending rendering full images, Err: {e:?}"
                            );
                            render_comp.state = RenderCompState::Dirty;
                        }
                    }
                    #[cfg(not(feature = "ui"))]
                    {
                        render_comp.images.append(&mut images);
                    }
                }
            }
        }
    }

    /// Draw all strokes on the gtk snapshot.
    #[cfg(feature = "ui")]
    pub(crate) fn draw_stroke_key_to_gtk_snapshot(
        &self,
        snapshot: &gtk4::Snapshot,
        key: StrokeKey,
    ) {
        use crate::ext::{GdkRGBAExt, GrapheneRectExt};
        use gtk4::{gdk, graphene, prelude::*};
        use rnote_compose::color;

        if let Some(stroke) = self.stroke_components.get(key)
            && let Some(render_comp) = self.render_components.get(key)
        {
            // if the stroke currently does not have a rendering and is will create one,
            // draw a placeholder filled rect
            if render_comp.rendernodes.is_empty()
                && matches!(
                    render_comp.state,
                    RenderCompState::Dirty | RenderCompState::BusyRenderingInTask
                )
            {
                snapshot.append_color(
                    &gdk::RGBA::from_piet_color(color::GNOME_BRIGHTS[1].with_alpha(0.13)),
                    &graphene::Rect::from_p2d_aabb(stroke.bounds()),
                );
            }

            for rendernode in render_comp.rendernodes.iter() {
                snapshot.append_node(rendernode);
            }
        }
    }

    /// Draw the strokes for the given keys on the [piet::RenderContext].
    ///
    /// This always draws all strokes for the given keys, even trashed ones.
    #[allow(unused)]
    pub(crate) fn draw_keys_immediate(
        &self,
        keys: &[StrokeKey],
        piet_cx: &mut impl piet::RenderContext,
        image_scale: f64,
    ) -> anyhow::Result<()> {
        for &key in keys {
            if let Some(stroke) = self.stroke_components.get(key) {
                stroke.draw(piet_cx, image_scale)?;
            }
        }

        Ok(())
    }

    /// Draw all strokes intersecting the viewport on the [piet::RenderContext].
    ///
    /// Immediate without any cached images.
    #[allow(unused)]
    pub(crate) fn draw_strokes_immediate(
        &self,
        piet_cx: &mut impl piet::RenderContext,
        _doc_bounds: Aabb,
        viewport: Aabb,
        image_scale: f64,
    ) {
        for key in self.stroke_keys_as_rendered_intersecting_bounds(viewport) {
            if let Some(stroke) = self.stroke_components.get(key)
                && let Err(e) = stroke.draw(piet_cx, image_scale)
            {
                error!("Drawing stroke immediate on piet RenderContext failed , Err: {e:?}");
            }
        }
    }

    /// Draw bounds, positions, etc. for all strokes for visual debugging purposes.
    #[cfg(feature = "ui")]
    pub(crate) fn draw_debug_to_gtk_snapshot(
        &self,
        snapshot: &gtk4::Snapshot,
        engine: &crate::Engine,
        _surface_bounds: Aabb,
    ) -> anyhow::Result<()> {
        use crate::engine::visual_debug;
        use gtk4::prelude::*;

        let border_widths = 1.0 / engine.camera.total_zoom();

        for key in self.keys_sorted_chrono() {
            if let Some(stroke) = self.stroke_components.get(key)
                && let Some(trash_comp) = self.trash_components.get(key)
            {
                // Push opacity for strokes which are normally hidden
                if trash_comp.trashed {
                    snapshot.push_opacity(0.2);
                }

                if let Some(render_comp) = self.render_components.get(key) {
                    match render_comp.state {
                        RenderCompState::Dirty => {
                            visual_debug::draw_fill_to_gtk_snapshot(
                                snapshot,
                                stroke.bounds(),
                                visual_debug::COLOR_STROKE_RENDERING_DIRTY,
                            );
                        }
                        RenderCompState::BusyRenderingInTask => {
                            visual_debug::draw_fill_to_gtk_snapshot(
                                snapshot,
                                stroke.bounds(),
                                visual_debug::COLOR_STROKE_RENDERING_BUSY,
                            );
                        }
                        _ => {}
                    }
                    render_comp.images.iter().for_each(|image| {
                        visual_debug::draw_bounds_to_gtk_snapshot(
                            // a little tightened not to overlap with other bounds
                            image.rectangle.bounds().tightened(2.0 * border_widths),
                            visual_debug::COLOR_IMAGE_BOUNDS,
                            snapshot,
                            border_widths,
                        )
                    });
                }

                for &hitbox_elem in stroke.hitboxes().iter() {
                    visual_debug::draw_bounds_to_gtk_snapshot(
                        hitbox_elem,
                        visual_debug::COLOR_STROKE_HITBOX,
                        snapshot,
                        border_widths,
                    );
                }

                visual_debug::draw_bounds_to_gtk_snapshot(
                    stroke.bounds(),
                    visual_debug::COLOR_STROKE_BOUNDS,
                    snapshot,
                    border_widths,
                );

                match stroke.as_ref() {
                    // Draw positions for brushstrokes
                    Stroke::BrushStroke(brushstroke) => {
                        for element in brushstroke.path.clone().into_elements().iter() {
                            visual_debug::draw_pos_to_gtk_snapshot(
                                snapshot,
                                element.pos,
                                visual_debug::COLOR_POS,
                                border_widths * 4.0,
                            )
                        }
                    }
                    _ => {}
                }

                // Pop Blur and opacity for hidden strokes
                if let Some(trash_comp) = self.trash_components.get(key)
                    && trash_comp.trashed
                {
                    snapshot.pop();
                }
            }
        }

        Ok(())
    }
}
