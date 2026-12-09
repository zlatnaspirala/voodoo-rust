use glam::{Quat, Vec3};
use voodoo_core::{EntityId, Transform, TransformPool};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[cfg(not(feature = "jolt-cpp"))]
const TERRAIN_CELL_SIZE: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MotionType {
    Static = 0,
    Kinematic = 1,
    Dynamic = 2,
}

/// Physics implementation selected when `voodoo-physics` is compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicsBackend {
    /// Native Jolt Physics through the C++ bridge (`jolt-cpp` feature).
    JoltCpp,
    /// Lightweight deterministic approximation; not equivalent to rigid-body physics.
    DeterministicFallback,
}

/// Publicly inspectable feature set of the selected physics implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicsCapabilities {
    pub rigid_body_dynamics: bool,
    pub collision_events: bool,
    pub triangle_mesh_collision: bool,
    pub convex_hull_collision: bool,
    pub joints_and_ragdolls: bool,
    pub xpbd_soft_bodies: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BodyShape {
    Box {
        half_extents: Vec3,
    },
    Sphere {
        radius: f32,
    },
    ConvexHull {
        points: Vec<[f32; 3]>,
        max_convex_radius: f32,
    },
    TriangleMesh {
        vertices: Vec<[f32; 3]>,
        indices: Vec<u32>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodyDesc {
    pub shape: BodyShape,
    pub motion: MotionType,
    pub mass: f32,
    pub restitution: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct CollisionEvent {
    pub entity_a: EntityId,
    pub entity_b: EntityId,
    pub impulse: f32,
}

struct FallbackBody {
    entity: EntityId,
    shape: BodyShape,
    motion: MotionType,
    mass: f32,
    restitution: f32,
    pos: Vec3,
    rot: Quat,
    vel: Vec3,
}

struct FallbackTerrainTri {
    entity: EntityId,
    a: Vec3,
    b: Vec3,
    c: Vec3,
}

pub struct PhysicsWorld {
    gravity: Vec3,
    accum_dt: f32,
    body_to_entity: HashMap<u32, EntityId>,
    entity_to_body: HashMap<EntityId, u32>,
    entity_motions: HashMap<EntityId, MotionType>,
    kinematic_targets_scratch: Vec<(u32, Vec3, Quat)>,
    #[cfg(feature = "jolt-cpp")]
    jolt_ptr: *mut crate::ffi::VoodooJoltWorld,
    #[cfg(feature = "jolt-cpp")]
    jolt_transform_scratch: Vec<crate::ffi::VoodooJoltBodyTransform>,
    #[cfg(not(feature = "jolt-cpp"))]
    fallback_bodies: Vec<FallbackBody>,
    #[cfg(not(feature = "jolt-cpp"))]
    fallback_terrain_tris: Vec<FallbackTerrainTri>,
    #[cfg(not(feature = "jolt-cpp"))]
    fallback_terrain_grid: HashMap<(i32, i32), Vec<usize>>,
    #[cfg(not(feature = "jolt-cpp"))]
    collisions: Vec<CollisionEvent>,
}

impl PhysicsWorld {
    pub fn new(gravity: Vec3) -> Self {
        #[cfg(feature = "jolt-cpp")]
        let jolt_ptr = unsafe { crate::ffi::voodoo_jolt_create(gravity.x, gravity.y, gravity.z) };
        #[cfg(feature = "jolt-cpp")]
        assert!(!jolt_ptr.is_null(), "Jolt failed to create a physics world");
        Self {
            gravity,
            accum_dt: 0.0,
            body_to_entity: HashMap::new(),
            entity_to_body: HashMap::new(),
            entity_motions: HashMap::new(),
            kinematic_targets_scratch: Vec::new(),
            #[cfg(feature = "jolt-cpp")]
            jolt_ptr,
            #[cfg(feature = "jolt-cpp")]
            jolt_transform_scratch: Vec::new(),
            #[cfg(not(feature = "jolt-cpp"))]
            fallback_bodies: Vec::new(),
            #[cfg(not(feature = "jolt-cpp"))]
            fallback_terrain_tris: Vec::new(),
            #[cfg(not(feature = "jolt-cpp"))]
            fallback_terrain_grid: HashMap::new(),
            #[cfg(not(feature = "jolt-cpp"))]
            collisions: Vec::new(),
        }
    }

    /// Returns the implementation selected at compile time.
    pub const fn backend(&self) -> PhysicsBackend {
        #[cfg(feature = "jolt-cpp")]
        { PhysicsBackend::JoltCpp }
        #[cfg(not(feature = "jolt-cpp"))]
        { PhysicsBackend::DeterministicFallback }
    }

    /// Describes the guarantees available from the selected implementation.
    /// XPBD soft bodies are provided separately by `SoftBodyMesh` in either build.
    pub const fn capabilities(&self) -> PhysicsCapabilities {
        #[cfg(feature = "jolt-cpp")]
        {
            PhysicsCapabilities {
                rigid_body_dynamics: true,
                collision_events: true,
                triangle_mesh_collision: true,
                convex_hull_collision: true,
                joints_and_ragdolls: false,
                xpbd_soft_bodies: true,
            }
        }
        #[cfg(not(feature = "jolt-cpp"))]
        {
            PhysicsCapabilities {
                rigid_body_dynamics: false,
                collision_events: false,
                triangle_mesh_collision: false,
                convex_hull_collision: false,
                joints_and_ragdolls: false,
                xpbd_soft_bodies: true,
            }
        }
    }

    pub fn clear(&mut self) {
        self.accum_dt = 0.0;
        #[cfg(feature = "jolt-cpp")]
        {
            let body_ids: Vec<u32> = self.body_to_entity.keys().copied().collect();
            for bid in body_ids {
                unsafe {
                    crate::ffi::voodoo_jolt_remove_body(self.jolt_ptr, bid);
                }
            }
        }
        #[cfg(not(feature = "jolt-cpp"))]
        {
            self.fallback_bodies.clear();
            self.fallback_terrain_tris.clear();
            self.fallback_terrain_grid.clear();
            self.collisions.clear();
        }
        self.body_to_entity.clear();
        self.entity_to_body.clear();
        self.entity_motions.clear();
    }

    pub fn backend_name(&self) -> &'static str {
        #[cfg(feature = "jolt-cpp")]
        {
            "Jolt Physics C++ (ConvexHull + Mesh)"
        }
        #[cfg(not(feature = "jolt-cpp"))]
        {
            "Deterministic Fallback (Enable feature jolt-cpp + JOLT_PHYSICS_DIR)"
        }
    }

    pub fn add_body(&mut self, entity: EntityId, transform: Transform, desc: BodyDesc) -> u32 {
        #[cfg(feature = "jolt-cpp")]
        let bid = unsafe {
            match &desc.shape {
                BodyShape::Box { half_extents } => crate::ffi::voodoo_jolt_add_box(
                    self.jolt_ptr,
                    half_extents.x,
                    half_extents.y,
                    half_extents.z,
                    transform.translation.x,
                    transform.translation.y,
                    transform.translation.z,
                    transform.rotation.x,
                    transform.rotation.y,
                    transform.rotation.z,
                    transform.rotation.w,
                    desc.motion as u8,
                    desc.mass,
                ),
                BodyShape::Sphere { radius } => crate::ffi::voodoo_jolt_add_sphere(
                    self.jolt_ptr,
                    *radius,
                    transform.translation.x,
                    transform.translation.y,
                    transform.translation.z,
                    desc.motion as u8,
                    desc.mass,
                ),
                BodyShape::ConvexHull {
                    points,
                    max_convex_radius,
                } => crate::ffi::voodoo_jolt_add_convex_hull(
                    self.jolt_ptr,
                    points.as_ptr() as *const f32,
                    points.len() as u32,
                    transform.translation.x,
                    transform.translation.y,
                    transform.translation.z,
                    transform.rotation.x,
                    transform.rotation.y,
                    transform.rotation.z,
                    transform.rotation.w,
                    desc.motion as u8,
                    desc.mass,
                    *max_convex_radius,
                ),
                BodyShape::TriangleMesh { vertices, indices } => crate::ffi::voodoo_jolt_add_mesh(
                    self.jolt_ptr,
                    vertices.as_ptr() as *const f32,
                    vertices.len() as u32,
                    indices.as_ptr(),
                    indices.len() as u32,
                    transform.translation.x,
                    transform.translation.y,
                    transform.translation.z,
                ),
            }
        };

        #[cfg(not(feature = "jolt-cpp"))]
        let bid = {
            if desc.motion == MotionType::Static {
                if let BodyShape::TriangleMesh { vertices, indices } = &desc.shape {
                    for tri in indices.chunks_exact(3) {
                        if let (Some(&a), Some(&b), Some(&c)) = (
                            vertices.get(tri[0] as usize),
                            vertices.get(tri[1] as usize),
                            vertices.get(tri[2] as usize),
                        ) {
                            let offset = transform.translation;
                            self.fallback_terrain_tris.push(FallbackTerrainTri {
                                entity,
                                a: Vec3::from_array(a) + offset,
                                b: Vec3::from_array(b) + offset,
                                c: Vec3::from_array(c) + offset,
                            });
                        }
                    }
                } else if let BodyShape::ConvexHull { points, .. } = &desc.shape {
                    // Register hull upper envelope triangles for fallback height sampling
                    if points.len() >= 3 {
                        let offset = transform.translation;
                        for w in points.windows(3) {
                            self.fallback_terrain_tris.push(FallbackTerrainTri {
                                entity,
                                a: Vec3::from_array(w[0]) + offset,
                                b: Vec3::from_array(w[1]) + offset,
                                c: Vec3::from_array(w[2]) + offset,
                            });
                        }
                    }
                }
            }
            let id = self.fallback_bodies.len() as u32 + 1;
            self.fallback_bodies.push(FallbackBody {
                entity,
                shape: desc.shape,
                motion: desc.motion,
                mass: desc.mass.max(0.01),
                restitution: desc.restitution,
                pos: transform.translation,
                rot: transform.rotation,
                vel: Vec3::ZERO,
            });
            id
        };

        #[cfg(not(feature = "jolt-cpp"))]
        rebuild_terrain_grid(&self.fallback_terrain_tris, &mut self.fallback_terrain_grid);
        self.body_to_entity.insert(bid, entity);
        self.entity_to_body.insert(entity, bid);
        self.entity_motions.insert(entity, desc.motion);
        bid
    }

    pub fn remove_entity(&mut self, entity: EntityId) {
        if let Some(body_id) = self.entity_to_body.remove(&entity) {
            self.body_to_entity.remove(&body_id);
            self.entity_motions.remove(&entity);
            #[cfg(feature = "jolt-cpp")]
            unsafe { crate::ffi::voodoo_jolt_remove_body(self.jolt_ptr, body_id); }
            #[cfg(not(feature = "jolt-cpp"))]
            {
                self.fallback_bodies.retain(|body| body.entity != entity);
                self.body_to_entity.clear();
                self.entity_to_body.clear();
                for (index, body) in self.fallback_bodies.iter().enumerate() {
                    let id = index as u32 + 1;
                    self.body_to_entity.insert(id, body.entity);
                    self.entity_to_body.insert(body.entity, id);
                }
                self.fallback_terrain_tris.retain(|tri| tri.entity != entity);
                rebuild_terrain_grid(&self.fallback_terrain_tris, &mut self.fallback_terrain_grid);
            }
        }
    }

    pub fn has_body(&self, entity: EntityId) -> bool {
        self.entity_to_body.contains_key(&entity)
    }

    pub fn motion_type(&self, entity: EntityId) -> Option<MotionType> {
        self.entity_motions.get(&entity).copied()
    }

    /// Switches an existing real-physics body between `Static`, `Kinematic`, and `Dynamic` (RigidBody).
    pub fn set_motion_type(&mut self, entity: EntityId, motion: MotionType) {
        let Some(&bid) = self.entity_to_body.get(&entity) else {
            return;
        };
        self.entity_motions.insert(entity, motion);
        #[cfg(feature = "jolt-cpp")]
        unsafe {
            crate::ffi::voodoo_jolt_set_motion_type(self.jolt_ptr, bid, motion as u8);
        }
        #[cfg(not(feature = "jolt-cpp"))]
        if let Some(body) = self.fallback_bodies.get_mut((bid - 1) as usize) {
            body.motion = motion;
            if motion != MotionType::Dynamic {
                body.vel = Vec3::ZERO;
            }
        }
    }

    /// Switches a real-physics RigidBody to `MotionType::Kinematic` (driven by Transform/MoveKinematic, pushes Dynamic bodies).
    pub fn switch_to_kinematic(&mut self, entity: EntityId) {
        self.set_motion_type(entity, MotionType::Kinematic);
    }

    #[allow(non_snake_case)]
    pub fn switchToKinematic(&mut self, entity: EntityId) {
        self.switch_to_kinematic(entity);
    }

    /// Switches a real-physics Kinematic/Static body to `MotionType::Dynamic` (full RigidBody under gravity & impulses).
    pub fn switch_to_rigidbody(&mut self, entity: EntityId) {
        self.set_motion_type(entity, MotionType::Dynamic);
    }

    #[allow(non_snake_case)]
    pub fn switchToRigidbody(&mut self, entity: EntityId) {
        self.switch_to_rigidbody(entity);
    }

    /// Switches a real-physics body to `MotionType::Static`.
    pub fn switch_to_static(&mut self, entity: EntityId) {
        self.set_motion_type(entity, MotionType::Static);
    }

    #[allow(non_snake_case)]
    pub fn switchToStatic(&mut self, entity: EntityId) {
        self.switch_to_static(entity);
    }

    /// Directly teleports/updates a physics body's world position and rotation.
    pub fn set_body_transform(&mut self, entity: EntityId, pos: Vec3, rot: Quat) {
        let Some(&bid) = self.entity_to_body.get(&entity) else {
            return;
        };
        let q = rot.normalize();
        #[cfg(feature = "jolt-cpp")]
        unsafe {
            crate::ffi::voodoo_jolt_set_position_and_rotation(
                self.jolt_ptr,
                bid,
                pos.x,
                pos.y,
                pos.z,
                q.x,
                q.y,
                q.z,
                q.w,
            );
        }
        #[cfg(not(feature = "jolt-cpp"))]
        if let Some(body) = self.fallback_bodies.get_mut((bid - 1) as usize) {
            body.pos = pos;
            body.rot = q;
        }
    }

    /// Moves a `Kinematic` physics body toward `(pos, rot)` over `dt` seconds so Jolt computes sweep velocity against dynamic bodies.
    pub fn move_kinematic(&mut self, entity: EntityId, pos: Vec3, rot: Quat, dt: f32) {
        let Some(&bid) = self.entity_to_body.get(&entity) else {
            return;
        };
        let q = rot.normalize();
        #[cfg(feature = "jolt-cpp")]
        unsafe {
            crate::ffi::voodoo_jolt_move_kinematic(
                self.jolt_ptr,
                bid,
                pos.x,
                pos.y,
                pos.z,
                q.x,
                q.y,
                q.z,
                q.w,
                dt.max(1e-4),
            );
        }
        #[cfg(not(feature = "jolt-cpp"))]
        if let Some(body) = self.fallback_bodies.get_mut((bid - 1) as usize) {
            let safe_dt = dt.max(1e-4);
            body.vel = (pos - body.pos) / safe_dt;
            body.pos = pos;
            body.rot = q;
        }
    }

    pub fn apply_impulse(&mut self, entity: EntityId, impulse: Vec3) {
        let Some(&bid) = self.entity_to_body.get(&entity) else {
            return;
        };
        #[cfg(feature = "jolt-cpp")]
        unsafe {
            crate::ffi::voodoo_jolt_apply_impulse(
                self.jolt_ptr,
                bid,
                impulse.x,
                impulse.y,
                impulse.z,
            );
        }
        #[cfg(not(feature = "jolt-cpp"))]
        if let Some(body) = self.fallback_bodies.get_mut((bid - 1) as usize) {
            if body.motion == MotionType::Dynamic {
                body.vel += impulse / body.mass;
            }
        }
    }

    pub fn step_and_sync(&mut self, dt: f32, transforms: &mut TransformPool) -> Vec<CollisionEvent> {
        const FIXED_DT: f32 = 1.0 / 60.0;
        const MAX_SUBSTEPS: usize = 4;

        self.accum_dt = (self.accum_dt + dt.clamp(0.0, 0.1)).min(FIXED_DT * MAX_SUBSTEPS as f32);
        let mut substeps = 0usize;
        while self.accum_dt + 1e-6 >= FIXED_DT && substeps < MAX_SUBSTEPS {
            self.accum_dt -= FIXED_DT;
            substeps += 1;
        }
        if substeps == 0 {
            return Vec::new();
        }

        // Push Kinematic body transforms from ECS/VisualScript into PhysicsWorld before stepping
        self.kinematic_targets_scratch.clear();
        for (&eid, &motion) in &self.entity_motions {
            if motion != MotionType::Kinematic {
                continue;
            }
            let Some(&bid) = self.entity_to_body.get(&eid) else {
                continue;
            };
            let Some(tr) = transforms.local(eid) else {
                continue;
            };
            self.kinematic_targets_scratch
                .push((bid, tr.translation, tr.rotation.normalize()));
        }

        #[cfg(feature = "jolt-cpp")]
        {
            for &(bid, pos, rot) in &self.kinematic_targets_scratch {
                unsafe {
                    crate::ffi::voodoo_jolt_move_kinematic(
                        self.jolt_ptr,
                        bid,
                        pos.x,
                        pos.y,
                        pos.z,
                        rot.x,
                        rot.y,
                        rot.z,
                        rot.w,
                        FIXED_DT * substeps as f32,
                    );
                }
            }
            for _ in 0..substeps {
                unsafe { crate::ffi::voodoo_jolt_step(self.jolt_ptr, FIXED_DT) };
            }
            let body_len = self.body_to_entity.len();
            if self.jolt_transform_scratch.len() < body_len {
                self.jolt_transform_scratch
                    .resize(body_len, crate::ffi::VoodooJoltBodyTransform::default());
            }
            let count = if body_len > 0 {
                unsafe {
                    crate::ffi::voodoo_jolt_read_transforms(
                        self.jolt_ptr,
                        self.jolt_transform_scratch.as_mut_ptr(),
                        body_len as u32,
                    )
                }
            } else {
                0
            };
            for bt in &self.jolt_transform_scratch[..count as usize] {
                if let Some(&eid) = self.body_to_entity.get(&bt.body_id) {
                    if self.entity_motions.get(&eid).copied() != Some(MotionType::Dynamic) {
                        continue;
                    }
                    if let Some(mut tr) = transforms.local(eid) {
                        tr.translation = Vec3::from_array(bt.pos);
                        tr.rotation = Quat::from_array(bt.rot);
                        transforms.set_local(eid, tr);
                    }
                }
            }
            let mut ev_buf = [crate::ffi::VoodooJoltCollisionEvent::default(); 64];
            let ev_count = unsafe {
                crate::ffi::voodoo_jolt_poll_collisions(self.jolt_ptr, ev_buf.as_mut_ptr(), 64)
            };
            return ev_buf[..ev_count as usize]
                .iter()
                .filter_map(|e| {
                    Some(CollisionEvent {
                        entity_a: *self.body_to_entity.get(&e.body_a)?,
                        entity_b: *self.body_to_entity.get(&e.body_b)?,
                        impulse: e.impulse,
                    })
                })
                .collect();
        }

        #[cfg(not(feature = "jolt-cpp"))]
        {
            for &(bid, pos, rot) in &self.kinematic_targets_scratch {
                if let Some(body) = self.fallback_bodies.get_mut((bid - 1) as usize) {
                    body.pos = pos;
                    body.rot = rot;
                    body.vel = Vec3::ZERO;
                }
            }
            self.collisions.clear();
            let terrain_grid = &self.fallback_terrain_grid;
            let terrain_tris = &self.fallback_terrain_tris;
            let terrain_y = |x: f32, z: f32| -> f32 {
                let mut best_y = 0.0_f32;
                let cell = ((x / TERRAIN_CELL_SIZE).floor() as i32, (z / TERRAIN_CELL_SIZE).floor() as i32);
                if let Some(indices) = terrain_grid.get(&cell) {
                for &index in indices {
                    let tri = &terrain_tris[index];
                    if let Some(h) = sample_tri_xz_height(tri.a, tri.b, tri.c, x, z) {
                        if h > best_y {
                            best_y = h;
                        }
                    }
                }
                }
                best_y
            };

            for _ in 0..substeps {
                for body in &mut self.fallback_bodies {
                    if body.motion != MotionType::Dynamic {
                        continue;
                    }
                    body.vel += self.gravity * FIXED_DT;
                    body.pos += body.vel * FIXED_DT;

                    let support_y = terrain_y(body.pos.x, body.pos.z);
                    let half_h = match &body.shape {
                        BodyShape::Sphere { radius } => *radius,
                        BodyShape::Box { half_extents } => half_extents.y,
                        BodyShape::ConvexHull { points, .. } => points
                            .iter()
                            .map(|p| p[1].abs())
                            .fold(0.5_f32, f32::max),
                        BodyShape::TriangleMesh { .. } => 0.5,
                    };
                    let min_y = support_y + half_h;
                    if body.pos.y < min_y {
                        body.pos.y = min_y;
                        if body.vel.y < -0.2 {
                            body.vel.y = -body.vel.y * body.restitution.clamp(0.0, 0.9);
                            body.vel.x *= 0.96;
                            body.vel.z *= 0.96;
                        } else {
                            body.vel.y = 0.0;
                        }
                    }
                }
            }
            for body in &self.fallback_bodies {
                if body.motion != MotionType::Dynamic {
                    continue;
                }
                if let Some(mut tr) = transforms.local(body.entity) {
                    tr.translation = body.pos;
                    tr.rotation = body.rot;
                    transforms.set_local(body.entity, tr);
                }
            }
            std::mem::take(&mut self.collisions)
        }
    }
}

#[cfg(not(feature = "jolt-cpp"))]
fn rebuild_terrain_grid(tris: &[FallbackTerrainTri], grid: &mut HashMap<(i32, i32), Vec<usize>>) {
    grid.clear();
    for (index, tri) in tris.iter().enumerate() {
        let min_x = (tri.a.x.min(tri.b.x).min(tri.c.x) / TERRAIN_CELL_SIZE).floor() as i32;
        let max_x = (tri.a.x.max(tri.b.x).max(tri.c.x) / TERRAIN_CELL_SIZE).floor() as i32;
        let min_z = (tri.a.z.min(tri.b.z).min(tri.c.z) / TERRAIN_CELL_SIZE).floor() as i32;
        let max_z = (tri.a.z.max(tri.b.z).max(tri.c.z) / TERRAIN_CELL_SIZE).floor() as i32;
        for x in min_x..=max_x { for z in min_z..=max_z { grid.entry((x,z)).or_default().push(index); } }
    }
}

#[cfg(not(feature = "jolt-cpp"))]
fn sample_tri_xz_height(a: Vec3, b: Vec3, c: Vec3, x: f32, z: f32) -> Option<f32> {
    let v0x = c.x - a.x;
    let v0z = c.z - a.z;
    let v1x = b.x - a.x;
    let v1z = b.z - a.z;
    let v2x = x - a.x;
    let v2z = z - a.z;
    let dot00 = v0x * v0x + v0z * v0z;
    let dot01 = v0x * v1x + v0z * v1z;
    let dot02 = v0x * v2x + v0z * v2z;
    let dot11 = v1x * v1x + v1z * v1z;
    let dot12 = v1x * v2x + v1z * v2z;
    let denom = dot00 * dot11 - dot01 * dot01;
    if denom.abs() < 1e-6 {
        return None;
    }
    let inv = 1.0 / denom;
    let u = (dot11 * dot02 - dot01 * dot12) * inv;
    let v = (dot00 * dot12 - dot01 * dot02) * inv;
    if u >= -0.02 && v >= -0.02 && u + v <= 1.02 {
        let w = 1.0 - u - v;
        Some(w * a.y + v * b.y + u * c.y)
    } else {
        None
    }
}

#[cfg(feature = "jolt-cpp")]
impl Drop for PhysicsWorld {
    fn drop(&mut self) {
        unsafe { crate::ffi::voodoo_jolt_destroy(self.jolt_ptr) };
    }
}
