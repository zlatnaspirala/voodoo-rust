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
    dirty_indices: Vec<usize>,
    all_dirty: bool,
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
            dirty_indices: Vec::new(),
            all_dirty: false,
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

        let d = depth as usize;
        if self.depth_buckets.len() <= d {
            self.depth_buckets.resize_with(d + 1, Vec::new);
        }
        self.depth_buckets[d].push(slot);
        self.dirty_indices.push(slot);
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
            self.entity_to_slot.insert(moved_id, slot);
        }
        self.slots_to_entity.pop();
        self.locals.pop();
        self.worlds.pop();
        self.prev_worlds.pop();
        self.parents.pop();
        self.depths.pop();
        self.rebuild_depth_buckets();
        self.all_dirty = true;
    }

    pub fn set_local(&mut self, id: EntityId, transform: Transform) {
        if let Some(&slot) = self.entity_to_slot.get(id) {
            self.locals[slot] = transform;
            self.dirty_indices.push(slot);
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

    /// Snapshot current world matrices into `prev_worlds` for motion-vector generation,
    /// then propagate local transforms top-down by depth level.
    pub fn propagate(&mut self) {
        self.prev_worlds.copy_from_slice(&self.worlds);
        if self.dirty_indices.is_empty() && !self.all_dirty {
            return;
        }
        for bucket in &self.depth_buckets {
            for &slot in bucket {
                let local_mat = self.locals[slot].to_matrix();
                self.worlds[slot] = match self.parents[slot]
                    .and_then(|pid| self.entity_to_slot.get(pid).copied())
                {
                    Some(parent_slot) => self.worlds[parent_slot] * local_mat,
                    None => local_mat,
                };
            }
        }
        self.dirty_indices.clear();
        self.all_dirty = false;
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
