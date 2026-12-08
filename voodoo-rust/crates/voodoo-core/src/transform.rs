use crate::id::EntityId;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use slotmap::SecondaryMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    #[inline]
    pub fn to_matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    pub fn from_position(pos: Vec3) -> Self {
        Self {
            translation: pos,
            ..Default::default()
        }
    }
}

/// Flat Structure-of-Arrays (SoA) transform hierarchy.
/// Entities are bucketed by tree depth so world-matrix propagation runs
/// in tight, cache-linear loops with zero pointer chasing.
pub struct TransformPool {
    entity_to_slot: SecondaryMap<EntityId, usize>,
    slots_to_entity: Vec<EntityId>,
    locals: Vec<Transform>,
    worlds: Vec<Mat4>,
    prev_worlds: Vec<Mat4>,
    parents: Vec<Option<EntityId>>,
    depths: Vec<u16>,
    depth_buckets: Vec<Vec<usize>>,
    dirty_flags: Vec<u8>,
    any_dirty: bool,
    all_dirty: bool,
    had_dirty_last_frame: bool,
}

impl Default for TransformPool {
    fn default() -> Self {
        Self::new()
    }
}

impl TransformPool {
    pub fn new() -> Self {
        Self {
            entity_to_slot: SecondaryMap::new(),
            slots_to_entity: Vec::new(),
            locals: Vec::new(),
            worlds: Vec::new(),
            prev_worlds: Vec::new(),
            parents: Vec::new(),
            depths: Vec::new(),
            depth_buckets: Vec::new(),
            dirty_flags: Vec::new(),
            any_dirty: false,
            all_dirty: false,
            had_dirty_last_frame: false,
        }
    }

    pub fn insert(&mut self, id: EntityId, transform: Transform, parent: Option<EntityId>) {
        let slot = self.slots_to_entity.len();
        let depth = parent
            .and_then(|p| self.entity_to_slot.get(p).copied())
            .map(|ps| self.depths[ps] + 1)
            .unwrap_or(0);

        self.entity_to_slot.insert(id, slot);
        self.slots_to_entity.push(id);
        self.locals.push(transform);
        let initial = transform.to_matrix();
        self.worlds.push(initial);
        self.prev_worlds.push(initial);
        self.parents.push(parent);
        self.depths.push(depth);
        self.dirty_flags.push(1);

        let d = depth as usize;
        if self.depth_buckets.len() <= d {
            self.depth_buckets.resize_with(d + 1, Vec::new);
        }
        self.depth_buckets[d].push(slot);
        self.any_dirty = true;
        self.all_dirty = true;
    }

    pub fn remove(&mut self, id: EntityId) {
        let Some(slot) = self.entity_to_slot.remove(id) else {
            return;
        };
        let last = self.slots_to_entity.len() - 1;
        if slot != last {
            let moved_id = self.slots_to_entity[last];
            self.slots_to_entity.swap(slot, last);
            self.locals.swap(slot, last);
            self.worlds.swap(slot, last);
            self.prev_worlds.swap(slot, last);
            self.parents.swap(slot, last);
            self.depths.swap(slot, last);
            self.dirty_flags.swap(slot, last);
            self.entity_to_slot.insert(moved_id, slot);
        }
        self.slots_to_entity.pop();
        self.locals.pop();
        self.worlds.pop();
        self.prev_worlds.pop();
        self.parents.pop();
        self.depths.pop();
        self.dirty_flags.pop();
        self.rebuild_depth_buckets();
        self.any_dirty = true;
        self.all_dirty = true;
    }

    pub fn set_local(&mut self, id: EntityId, transform: Transform) {
        if let Some(&slot) = self.entity_to_slot.get(id) {
            self.locals[slot] = transform;
            self.dirty_flags[slot] = 1;
            self.any_dirty = true;
        }
    }

    #[inline]
    pub fn local(&self, id: EntityId) -> Option<Transform> {
        self.entity_to_slot.get(id).map(|&s| self.locals[s])
    }

    #[inline]
    pub fn world(&self, id: EntityId) -> Option<Mat4> {
        self.entity_to_slot.get(id).map(|&s| self.worlds[s])
    }

    #[inline]
    pub fn prev_world(&self, id: EntityId) -> Option<Mat4> {
        self.entity_to_slot.get(id).map(|&s| self.prev_worlds[s])
    }

    pub fn world_slice(&self) -> &[Mat4] {
        &self.worlds
    }

    pub fn prev_world_slice(&self) -> &[Mat4] {
        &self.prev_worlds
    }

    pub fn slot_of(&self, id: EntityId) -> Option<usize> {
        self.entity_to_slot.get(id).copied()
    }

    pub fn entity_at_slot(&self, slot: usize) -> EntityId {
        self.slots_to_entity[slot]
    }

    pub fn len(&self) -> usize {
        self.slots_to_entity.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots_to_entity.is_empty()
    }

    #[inline]
    pub fn parent(&self, id: EntityId) -> Option<EntityId> {
        self.entity_to_slot.get(id).and_then(|&s| self.parents[s])
    }

    pub fn set_parent(&mut self, id: EntityId, parent: Option<EntityId>) {
        if let Some(&slot) = self.entity_to_slot.get(id) {
            if parent == Some(id) {
                return;
            }
            self.parents[slot] = parent;
            self.rebuild_depths();
            self.rebuild_depth_buckets();
            self.any_dirty = true;
            self.all_dirty = true;
        }
    }

    pub fn children(&self, id: EntityId) -> Vec<EntityId> {
        self.slots_to_entity
            .iter()
            .copied()
            .filter(|&child_id| self.parent(child_id) == Some(id))
            .collect()
    }

    fn rebuild_depths(&mut self) {
        let total = self.slots_to_entity.len();
        for slot in 0..total {
            let mut depth = 0_u16;
            let mut curr = self.parents[slot];
            let mut guard = 0;
            while let Some(pid) = curr {
                if guard > total {
                    break;
                }
                guard += 1;
                depth = depth.saturating_add(1);
                curr = self.entity_to_slot.get(pid).and_then(|&ps| self.parents[ps]);
            }
            self.depths[slot] = depth;
        }
    }

    /// Snapshot current world matrices into `prev_worlds` for motion-vector generation,
    /// then propagate dirty transforms top-down by depth level.
    pub fn propagate(&mut self) {
        if !self.any_dirty && !self.all_dirty {
            if self.had_dirty_last_frame {
                self.prev_worlds.copy_from_slice(&self.worlds);
                self.had_dirty_last_frame = false;
            }
            return;
        }
        self.prev_worlds.copy_from_slice(&self.worlds);
        let force_all = self.all_dirty;
        for bucket in &self.depth_buckets {
            for &slot in bucket {
                let parent_slot = self.parents[slot]
                    .and_then(|pid| self.entity_to_slot.get(pid).copied());
                let parent_dirty = parent_slot.map_or(false, |ps| self.dirty_flags[ps] != 0);
                if force_all || self.dirty_flags[slot] != 0 || parent_dirty {
                    let local_mat = self.locals[slot].to_matrix();
                    self.worlds[slot] = match parent_slot {
                        Some(ps) => self.worlds[ps] * local_mat,
                        None => local_mat,
                    };
                    self.dirty_flags[slot] = 1;
                }
            }
        }
        self.dirty_flags.fill(0);
        self.any_dirty = false;
        self.all_dirty = false;
        self.had_dirty_last_frame = true;
    }

    fn rebuild_depth_buckets(&mut self) {
        for b in &mut self.depth_buckets {
            b.clear();
        }
        for (slot, &depth) in self.depths.iter().enumerate() {
            let d = depth as usize;
            if self.depth_buckets.len() <= d {
                self.depth_buckets.resize_with(d + 1, Vec::new);
            }
            self.depth_buckets[d].push(slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slotmap::SlotMap;

    #[test]
    fn hierarchy_propagation_and_dirty_skip() {
        let mut ids: SlotMap<EntityId, ()> = SlotMap::with_key();
        let root = ids.insert(());
        let child = ids.insert(());

        let mut pool = TransformPool::new();
        pool.insert(
            root,
            Transform::from_position(Vec3::new(10.0, 0.0, 0.0)),
            None,
        );
        pool.insert(
            child,
            Transform::from_position(Vec3::new(0.0, 2.0, 0.0)),
            Some(root),
        );
        pool.propagate();

        let child_world = pool.world(child).expect("child world");
        assert!((child_world.w_axis.truncate() - Vec3::new(10.0, 2.0, 0.0)).length() < 1e-4);

        pool.propagate();
        assert_eq!(pool.world(child), pool.prev_world(child));

        pool.set_local(root, Transform::from_position(Vec3::new(20.0, 0.0, 0.0)));
        pool.propagate();
        let new_world = pool.world(child).expect("updated child world");
        let prev_world = pool.prev_world(child).expect("prev child world");
        assert!((new_world.w_axis.truncate() - Vec3::new(20.0, 2.0, 0.0)).length() < 1e-4);
        assert!((prev_world.w_axis.truncate() - Vec3::new(10.0, 2.0, 0.0)).length() < 1e-4);

        pool.remove(root);
        assert!(pool.slot_of(root).is_none());
        assert_eq!(pool.len(), 1);
        assert_eq!(pool.slot_of(child), Some(0));
    }
}
