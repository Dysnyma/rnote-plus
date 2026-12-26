// Imports
use super::StrokeKey;
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rstar::primitives::GeomWithData;

/// The rtree object that holds the bounds and [StrokeKey].
type KeyTreeObject = GeomWithData<rstar::primitives::Rectangle<[f64; 2]>, StrokeKey>;

#[derive(Debug, Default)]
/// A Rtree with [StrokeKey]'s as associated data.
///
/// Used for faster spatial queries.
pub(super) struct KeyTree(rstar::RTree<KeyTreeObject, rstar::DefaultParams>);

impl KeyTree {
    /// When the viewport covers the entire tree, sequential slot order avoids
    /// traversing every R-tree node and then visiting components in spatial order.
    pub(super) fn fully_covered_by(&self, area: Aabb) -> bool {
        let root = self.0.root().envelope();
        let lower = root.lower();
        let upper = root.upper();
        lower[0] >= area.mins.x
            && lower[1] >= area.mins.y
            && upper[0] <= area.maxs.x
            && upper[1] <= area.maxs.y
    }

    /// Validate that every extreme is still attained by a live stroke. Trash is
    /// retained in the index for undo. Merely taking the root can therefore
    /// overestimate the page size after erasing a boundary stroke.
    pub(super) fn live_envelope(
        &self,
        count: usize,
        live: impl Fn(StrokeKey) -> bool,
    ) -> Option<Aabb> {
        if count == 0 || count != self.0.size() {
            return None;
        }
        let envelope = self.0.root().envelope();
        let lo = envelope.lower();
        let hi = envelope.upper();
        for axis in 0..2 {
            for edge in [lo[axis], hi[axis]] {
                let (mut a, mut b) = (lo, hi);
                a[axis] = edge;
                b[axis] = edge;
                if !self
                    .0
                    .locate_in_envelope_intersecting(rstar::AABB::from_corners(a, b))
                    .any(|o| live(o.data))
                {
                    return None;
                }
            }
        }
        Some(Aabb::new(Vector2::from_array(lo), Vector2::from_array(hi)))
    }

    /// Insert a new tree object with the given [StrokeKey] and bounds.
    pub(crate) fn insert_with_key(&mut self, key: StrokeKey, bounds: Aabb) {
        self.0.insert(new_keytree_object(key, bounds));
    }

    /// Removes the [KeyTreeObject] for the given key.
    pub(crate) fn remove_with_key(
        &mut self,
        key: StrokeKey,
        old_bounds: Aabb,
    ) -> Option<KeyTreeObject> {
        // Use the old envelope to descend the tree. A stale hint must never
        // leave a second entry behind when the same key is reinserted.
        if let Some(object) = self.0.remove(&new_keytree_object(key, old_bounds)) {
            return Some(object);
        }
        let object_to_remove = self.0.iter().find(|&object| object.data == key)?.to_owned();

        self.0.remove(&object_to_remove)
    }

    /// Update the Tree with new bounds for the given key.
    ///
    /// Has to be called when the geometry of the stroke has changed.
    pub(crate) fn update_with_key(&mut self, key: StrokeKey, old_bounds: Aabb, new_bounds: Aabb) {
        self.remove_with_key(key, old_bounds);
        self.insert_with_key(key, new_bounds);
    }

    /// Return the keys that intersect with the given bounds.
    pub(crate) fn keys_intersecting_bounds(&self, bounds: Aabb) -> Vec<StrokeKey> {
        self.0
            .locate_in_envelope_intersecting(rstar::AABB::from_corners(
                [bounds.mins[0], bounds.mins[1]],
                [bounds.maxs[0], bounds.maxs[1]],
            ))
            .map(|object| object.data)
            .collect()
    }

    /// Return the keys that are completely contained in the given bounds.
    pub(crate) fn keys_in_bounds(&self, bounds: Aabb) -> Vec<StrokeKey> {
        self.0
            .locate_in_envelope(rstar::AABB::from_corners(
                [bounds.mins[0], bounds.mins[1]],
                [bounds.maxs[0], bounds.maxs[1]],
            ))
            .map(|object| object.data)
            .collect()
    }

    /// Get containing bounds for the supplied keys.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (StrokeKey, Aabb)> {
        self.0.iter().map(|geom| {
            let bounds = geom.geom();
            let lower = bounds.lower();
            let upper = bounds.upper();
            (
                geom.data,
                Aabb::new(
                    Vector2::new(lower[0], lower[1]),
                    Vector2::new(upper[0], upper[1]),
                ),
            )
        })
    }

    /// Rebuild the entire rtree from the given Vec of (key, bounds).
    pub(crate) fn rebuild_from_vec(&mut self, strokes: Vec<(StrokeKey, Aabb)>) {
        let objects = strokes
            .into_iter()
            .map(|(key, bounds)| new_keytree_object(key, bounds))
            .collect();

        self.0 = rstar::RTree::bulk_load(objects);
    }

    ///  Clear the entire tree.
    pub(crate) fn clear(&mut self) {
        *self = Self::default()
    }
}

fn new_keytree_object(key: StrokeKey, bounds: Aabb) -> KeyTreeObject {
    KeyTreeObject::new(
        rstar::primitives::Rectangle::from_corners(
            [bounds.mins[0], bounds.mins[1]],
            [bounds.maxs[0], bounds.maxs[1]],
        ),
        key,
    )
}
