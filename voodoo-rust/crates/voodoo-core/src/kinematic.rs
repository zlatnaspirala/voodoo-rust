//! `KinematicCustomSystem` (`kinematicCustomSystem`) — non-physics, ultra-cheap AABB
//! collision, wall-slide, step-up, trigger-overlap, and slab-raycast library built
//! directly into `voodoo-core`.
//!
//! # Important Architectural Distinction
//! **`kinematicCustomSystem` is NOT a real rigid-body physics engine** like **Jolt Physics**
//! (`voodoo-physics`), **Ammo.js**, or **Bullet**:
//! - Zero external C++/WASM physics dependencies (`voodoo-core` stays pure Rust).
//! - No mass matrices, inertia tensors, angular velocity, torques, resting contact stacks,
//!   ragdoll joints, restitution impulses, or softbody constraints.
//! - Designed for cheap arcade movement, platformers, doors/elevators, top-down/ortho
//!   sprites, trigger zones, and lightweight mobile/Android TV/Raspberry Pi targets where
//!   simulating full rigid-body islands is unnecessary.
//! - Use `voodoo-physics` (`PhysicsWorld` / `SoftBodyMesh`) whenever you need true rigid-body
//!   dynamics, convex hulls, ragdolls, stacking crates, or XPBD deformable meshes.

use crate::bounds::Aabb;
use crate::id::EntityId;
use crate::transform::TransformPool;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use slotmap::{SlotMap, new_key_type};

new_key_type! {
    pub struct KinematicId;
}

/// Role of a collider inside [`KinematicCustomSystem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KinematicRole {
    /// Immovable wall, floor, crate, or moving platform that blocks [`KinematicRole::Mover`] boxes.
    StaticBlocker = 0,
    /// Non-blocking sensor volume (checkpoints, pickups, damage zones) that reports overlaps only.
    TriggerZone = 1,
    /// Kinematic actor resolved by `move_and_slide` against `StaticBlocker` AABBs.
    Mover = 2,
}

/// Lightweight axis-aligned bounding box collider registered inside `voodoo_core`.
#[derive(Debug, Clone)]
pub struct KinematicCollider {
    pub entity: Option<EntityId>,
    pub tag: String,
    pub center: Vec3,
    pub half_extents: Vec3,
    pub role: KinematicRole,
    /// Bitmask identifying which collision layer this collider belongs to.
    pub layer: u32,
    /// Bitmask selecting which layers this collider tests against.
    pub mask: u32,
    pub enabled: bool,
    pub grounded: bool,
    /// Maximum vertical ledge height a `Mover` can automatically step onto without jumping.
    pub step_height: f32,
    pub last_hit_normal: Vec3,
}

impl KinematicCollider {
    #[inline]
    pub fn aabb(&self) -> Aabb {
        Aabb::from_center_half_extents(self.center, self.half_extents)
    }

    #[inline]
    pub fn can_collide_with(&self, other: &Self) -> bool {
        self.enabled && other.enabled && (self.mask & other.layer) != 0
    }
}

#[derive(Debug, Clone)]
pub struct KinematicHit {
    pub id: KinematicId,
    pub entity: Option<EntityId>,
    pub tag: String,
    pub role: KinematicRole,
    pub aabb: Aabb,
}

#[derive(Debug, Clone, Copy)]
pub struct KinematicRayHit {
    pub id: KinematicId,
    pub entity: Option<EntityId>,
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Debug, Clone, Default)]
pub struct MoveAndSlideResult {
    pub new_center: Vec3,
    pub actual_delta: Vec3,
    pub grounded: bool,
    pub hit_wall: bool,
    pub hit_ceiling: bool,
    pub hit_normal: Vec3,
    pub blocker_hits: Vec<KinematicId>,
    pub trigger_overlaps: Vec<KinematicId>,
}

/// Non-physics custom AABB collision library integrated into `voodoo-core::Scene`.
///
/// Alias [`kinematicCustomSystem`] is exported at crate root for cross-reference with the
/// web API documentation.
pub struct KinematicCustomSystem {
    pub bodies: SlotMap<KinematicId, KinematicCollider>,
    /// Optional infinite flat ground plane `y >= floor_y` (e.g., `Some(0.0)`).
    pub floor_y: Option<f32>,
    /// Enables cheap automatic stair/curb step-up up to `collider.step_height`.
    pub step_up_enabled: bool,
    blockers_scratch: Vec<(KinematicId, Aabb)>,
}

impl Default for KinematicCustomSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// Camel-case alias matching the `kinematicCustomSystem` documentation identifier.
#[allow(non_camel_case_types)]
pub type kinematicCustomSystem = KinematicCustomSystem;

impl KinematicCustomSystem {
    pub fn new() -> Self {
        Self {
            bodies: SlotMap::with_key(),
            floor_y: Some(0.0),
            step_up_enabled: true,
            blockers_scratch: Vec::with_capacity(64),
        }
    }

    pub fn clear(&mut self) {
        self.bodies.clear();
    }

    pub fn len(&self) -> usize {
        self.bodies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    pub fn register(&mut self, collider: KinematicCollider) -> KinematicId {
        self.bodies.insert(collider)
    }

    pub fn register_static_box(
        &mut self,
        tag: impl Into<String>,
        min: Vec3,
        max: Vec3,
        entity: Option<EntityId>,
    ) -> KinematicId {
        let aabb = Aabb::new(min.min(max), min.max(max));
        self.bodies.insert(KinematicCollider {
            entity,
            tag: tag.into(),
            center: aabb.center(),
            half_extents: aabb.half_extents().max(Vec3::splat(0.01)),
            role: KinematicRole::StaticBlocker,
            layer: 0x0000_0001,
            mask: u32::MAX,
            enabled: true,
            grounded: false,
            step_height: 0.0,
            last_hit_normal: Vec3::ZERO,
        })
    }

    pub fn register_mover(
        &mut self,
        tag: impl Into<String>,
        center: Vec3,
        half_extents: Vec3,
        entity: Option<EntityId>,
    ) -> KinematicId {
        self.bodies.insert(KinematicCollider {
            entity,
            tag: tag.into(),
            center,
            half_extents: half_extents.abs().max(Vec3::splat(0.01)),
            role: KinematicRole::Mover,
            layer: 0x0000_0002,
            mask: u32::MAX,
            enabled: true,
            grounded: false,
            step_height: 0.35,
            last_hit_normal: Vec3::ZERO,
        })
    }

    pub fn register_trigger(
        &mut self,
        tag: impl Into<String>,
        center: Vec3,
        half_extents: Vec3,
        entity: Option<EntityId>,
    ) -> KinematicId {
        self.bodies.insert(KinematicCollider {
            entity,
            tag: tag.into(),
            center,
            half_extents: half_extents.abs().max(Vec3::splat(0.01)),
            role: KinematicRole::TriggerZone,
            layer: 0x0000_0004,
            mask: u32::MAX,
            enabled: true,
            grounded: false,
            step_height: 0.0,
            last_hit_normal: Vec3::ZERO,
        })
    }

    pub fn remove(&mut self, id: KinematicId) -> Option<KinematicCollider> {
        self.bodies.remove(id)
    }

    pub fn remove_by_entity(&mut self, entity: EntityId) {
        let matching: Vec<KinematicId> = self
            .bodies
            .iter()
            .filter_map(|(id, c)| (c.entity == Some(entity)).then_some(id))
            .collect();
        for id in matching {
            self.bodies.remove(id);
        }
    }

    #[inline]
    pub fn get(&self, id: KinematicId) -> Option<&KinematicCollider> {
        self.bodies.get(id)
    }

    #[inline]
    pub fn get_mut(&mut self, id: KinematicId) -> Option<&mut KinematicCollider> {
        self.bodies.get_mut(id)
    }

    pub fn set_center(&mut self, id: KinematicId, center: Vec3) {
        if let Some(c) = self.bodies.get_mut(id) {
            c.center = center;
        }
    }

    pub fn find_by_entity(&self, entity: EntityId) -> Option<KinematicId> {
        self.bodies
            .iter()
            .find_map(|(id, c)| (c.entity == Some(entity)).then_some(id))
    }

    pub fn find_by_tag(&self, tag: &str) -> Option<KinematicId> {
        self.bodies
            .iter()
            .find_map(|(id, c)| (c.tag == tag).then_some(id))
    }

    /// Cheap axis-separated (X -> Z -> Y) AABB slide + step-up + trigger collection.
    ///
    /// Performs pure geometric intersection & clamp against `StaticBlocker` AABBs with zero
    /// rigid-body dynamics, mass, angular inertia, or impulse propagation.
    pub fn move_and_slide(
        &mut self,
        mover_id: KinematicId,
        displacement: Vec3,
    ) -> MoveAndSlideResult {
        let Some(mover_ref) = self.bodies.get(mover_id) else {
            return MoveAndSlideResult::default();
        };
        if !mover_ref.enabled {
            return MoveAndSlideResult {
                new_center: mover_ref.center,
                ..Default::default()
            };
        }

        let start_center = mover_ref.center;
        let half = mover_ref.half_extents;
        let mover_step_height = mover_ref.step_height;
        let mover_mask = mover_ref.mask;
        let step_limit = if self.step_up_enabled {
            mover_step_height.max(0.0)
        } else {
            0.0
        };

        // Snapshot blockers once into reusable scratch buffer for zero-alloc linear sweep
        self.blockers_scratch.clear();
        for (id, other) in &self.bodies {
            if id != mover_id
                && other.role == KinematicRole::StaticBlocker
                && other.enabled
                && (mover_mask & other.layer) != 0
            {
                self.blockers_scratch.push((id, other.aabb()));
            }
        }
        let blockers = &self.blockers_scratch;

        let mut pos = start_center;
        let mut hit_wall = false;
        let mut hit_ceiling = false;
        let mut grounded = false;
        let mut hit_normal = Vec3::ZERO;
        let mut blocker_hits: Vec<KinematicId> = Vec::new();
        let eps = 1e-4_f32;

        // 1. Resolve X axis
        pos.x += displacement.x;
        let mut cur_box = Aabb::from_center_half_extents(pos, half);
        for &(bid, b_box) in blockers {
            if cur_box.intersects(b_box) {
                // Cheap arcade step-up check when ledge top is within step_limit
                let ledge_rise = b_box.max.y - (pos.y - half.y);
                if step_limit > 0.0 && ledge_rise > 0.0 && ledge_rise <= step_limit {
                    let candidate = Vec3::new(pos.x, b_box.max.y + half.y + eps, pos.z);
                    let cand_box = Aabb::from_center_half_extents(candidate, half);
                    if !blockers
                        .iter()
                        .any(|&(other_id, ob)| other_id != bid && cand_box.intersects(ob))
                    {
                        pos = candidate;
                        cur_box = cand_box;
                        grounded = true;
                        continue;
                    }
                }

                if displacement.x > 0.0 {
                    pos.x = b_box.min.x - half.x - eps;
                    hit_normal = Vec3::NEG_X;
                } else if displacement.x < 0.0 {
                    pos.x = b_box.max.x + half.x + eps;
                    hit_normal = Vec3::X;
                } else if let Some(mtv) = cur_box.overlap_mtv(b_box) {
                    pos.x += mtv.x;
                }
                hit_wall = true;
                if !blocker_hits.contains(&bid) {
                    blocker_hits.push(bid);
                }
                cur_box = Aabb::from_center_half_extents(pos, half);
            }
        }

        // 2. Resolve Z axis
        pos.z += displacement.z;
        cur_box = Aabb::from_center_half_extents(pos, half);
        for &(bid, b_box) in blockers {
            if cur_box.intersects(b_box) {
                let ledge_rise = b_box.max.y - (pos.y - half.y);
                if step_limit > 0.0 && ledge_rise > 0.0 && ledge_rise <= step_limit {
                    let candidate = Vec3::new(pos.x, b_box.max.y + half.y + eps, pos.z);
                    let cand_box = Aabb::from_center_half_extents(candidate, half);
                    if !blockers
                        .iter()
                        .any(|&(other_id, ob)| other_id != bid && cand_box.intersects(ob))
                    {
                        pos = candidate;
                        cur_box = cand_box;
                        grounded = true;
                        continue;
                    }
                }

                if displacement.z > 0.0 {
                    pos.z = b_box.min.z - half.z - eps;
                    hit_normal = Vec3::NEG_Z;
                } else if displacement.z < 0.0 {
                    pos.z = b_box.max.z + half.z + eps;
                    hit_normal = Vec3::Z;
                } else if let Some(mtv) = cur_box.overlap_mtv(b_box) {
                    pos.z += mtv.z;
                }
                hit_wall = true;
                if !blocker_hits.contains(&bid) {
                    blocker_hits.push(bid);
                }
                cur_box = Aabb::from_center_half_extents(pos, half);
            }
        }

        // 3. Resolve Y axis (floor & ceiling)
        pos.y += displacement.y;
        cur_box = Aabb::from_center_half_extents(pos, half);
        for &(bid, b_box) in blockers {
            if cur_box.intersects(b_box) {
                if displacement.y <= 0.0 {
                    pos.y = b_box.max.y + half.y + eps;
                    grounded = true;
                    hit_normal = Vec3::Y;
                } else {
                    pos.y = b_box.min.y - half.y - eps;
                    hit_ceiling = true;
                    hit_normal = Vec3::NEG_Y;
                }
                if !blocker_hits.contains(&bid) {
                    blocker_hits.push(bid);
                }
                cur_box = Aabb::from_center_half_extents(pos, half);
            }
        }

        // Optional flat world floor clamp
        if let Some(floor_y) = self.floor_y {
            let min_center_y = floor_y + half.y;
            if pos.y <= min_center_y + eps {
                pos.y = min_center_y;
                grounded = true;
                if hit_normal == Vec3::ZERO {
                    hit_normal = Vec3::Y;
                }
            }
        }

        // Probe slightly below feet to preserve grounded flag on flat surfaces
        if !grounded {
            let feet_probe = Aabb::from_center_half_extents(pos - Vec3::new(0.0, 0.02, 0.0), half);
            if blockers.iter().any(|&(_, b)| feet_probe.intersects(b)) {
                grounded = true;
            }
        }

        // 4. Collect overlapping TriggerZones
        let final_box = Aabb::from_center_half_extents(pos, half);
        let trigger_overlaps: Vec<KinematicId> = self
            .bodies
            .iter()
            .filter_map(|(id, other)| {
                if id != mover_id
                    && other.role == KinematicRole::TriggerZone
                    && other.enabled
                    && (mover_mask & other.layer) != 0
                    && final_box.intersects(other.aabb())
                {
                    Some(id)
                } else {
                    None
                }
            })
            .collect();

        if let Some(m) = self.bodies.get_mut(mover_id) {
            m.center = pos;
            m.grounded = grounded;
            m.last_hit_normal = hit_normal;
        }

        MoveAndSlideResult {
            new_center: pos,
            actual_delta: pos - start_center,
            grounded,
            hit_wall,
            hit_ceiling,
            hit_normal,
            blocker_hits,
            trigger_overlaps,
        }
    }

    pub fn move_and_slide_by_tag(&mut self, tag: &str, displacement: Vec3) -> MoveAndSlideResult {
        if let Some(id) = self.find_by_tag(tag) {
            self.move_and_slide(id, displacement)
        } else {
            MoveAndSlideResult::default()
        }
    }

    /// Cheap overlap query returning every enabled collider intersecting `query`.
    pub fn overlap_aabb(
        &self,
        query: Aabb,
        mask: u32,
        ignore: Option<KinematicId>,
    ) -> Vec<KinematicHit> {
        self.bodies
            .iter()
            .filter_map(|(id, c)| {
                if Some(id) != ignore && c.enabled && (mask & c.layer) != 0 {
                    let aabb = c.aabb();
                    if query.intersects(aabb) {
                        return Some(KinematicHit {
                            id,
                            entity: c.entity,
                            tag: c.tag.clone(),
                            role: c.role,
                            aabb,
                        });
                    }
                }
                None
            })
            .collect()
    }

    /// Cheap slab raycast against all matching AABBs within `max_dist`.
    pub fn raycast_aabb(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_dist: f32,
        mask: u32,
        ignore: Option<KinematicId>,
    ) -> Option<KinematicRayHit> {
        let dir_n = dir.normalize_or_zero();
        if dir_n.length_squared() < 1e-6 || max_dist <= 0.0 {
            return None;
        }

        let mut best: Option<KinematicRayHit> = None;
        let mut best_dist = max_dist;
        for (id, c) in &self.bodies {
            if Some(id) == ignore || !c.enabled || (mask & c.layer) == 0 {
                continue;
            }
            if let Some((dist, normal)) = c.aabb().ray_intersect(origin, dir_n, best_dist) {
                best_dist = dist;
                best = Some(KinematicRayHit {
                    id,
                    entity: c.entity,
                    distance: dist,
                    point: origin + dir_n * dist,
                    normal,
                });
            }
        }
        best
    }

    /// Updates kinematic centers from `TransformPool` for colliders bound to an `EntityId`.
    pub fn sync_from_transforms(&mut self, transforms: &TransformPool) {
        for (_, c) in &mut self.bodies {
            if let Some(eid) = c.entity {
                if let Some(tr) = transforms.local(eid) {
                    c.center = tr.translation;
                }
            }
        }
    }

    /// Writes resolved kinematic mover centers back into `TransformPool` for bound entities.
    pub fn sync_to_transforms(&self, transforms: &mut TransformPool) {
        for (_, c) in &self.bodies {
            if c.role == KinematicRole::Mover {
                if let Some(eid) = c.entity {
                    if let Some(mut tr) = transforms.local(eid) {
                        tr.translation = c.center;
                        transforms.set_local(eid, tr);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_slide_and_trigger_overlap() {
        let mut sys = KinematicCustomSystem::new();
        sys.register_static_box(
            "Wall",
            Vec3::new(2.0, 0.0, -3.0),
            Vec3::new(3.0, 4.0, 3.0),
            None,
        );
        let coin = sys.register_trigger("Coin", Vec3::new(1.5, 1.0, 2.0), Vec3::splat(0.5), None);
        let player = sys.register_mover("Player", Vec3::new(1.4, 1.0, 0.0), Vec3::splat(0.5), None);

        // Move diagonally into the wall (+X) and toward coin (+Z); X clamps, Z slides smoothly
        let res = sys.move_and_slide(player, Vec3::new(1.0, 0.0, 2.0));
        assert!(res.hit_wall);
        assert!(res.new_center.x < 1.55);
        assert!((res.new_center.z - 2.0).abs() < 1e-3);
        assert!(res.trigger_overlaps.contains(&coin));
    }

    #[test]
    fn step_up_and_raycast() {
        let mut sys = KinematicCustomSystem::new();
        let step_id = sys.register_static_box(
            "Step",
            Vec3::new(1.0, 0.0, -1.0),
            Vec3::new(3.0, 0.25, 1.0),
            None,
        );
        let player =
            sys.register_mover("Runner", Vec3::new(0.4, 0.5, 0.0), Vec3::splat(0.5), None);

        let res = sys.move_and_slide(player, Vec3::new(0.5, 0.0, 0.0));
        assert!(res.grounded);
        assert!(res.new_center.y > 0.7);

        let hit = sys
            .raycast_aabb(Vec3::new(0.0, 0.12, 0.0), Vec3::X, 10.0, u32::MAX, Some(player))
            .expect("should hit step box");
        assert_eq!(hit.id, step_id);
        assert!((hit.distance - 1.0).abs() < 1e-3);
    }
}
