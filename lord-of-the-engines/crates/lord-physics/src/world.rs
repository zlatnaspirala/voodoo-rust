use glam::{Quat, Vec3};
use lord_core::{EntityId, Transform, TransformPool};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MotionType {
    Static = 0,
    Kinematic = 1,
    Dynamic = 2,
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
    a: Vec3,
    b: Vec3,
    c: Vec3,
}

pub struct PhysicsWorld {
    gravity: Vec3,
    body_to_entity: HashMap<u32, EntityId>,
    entity_to_body: HashMap<EntityId, u32>,
    #[cfg(feature = "jolt-cpp")]
    jolt_ptr: *mut crate::ffi::LordJoltWorld,
    #[cfg(not(feature = "jolt-cpp"))]
    fallback_bodies: Vec<FallbackBody>,
    #[cfg(not(feature = "jolt-cpp"))]
    fallback_terrain_tris: Vec<FallbackTerrainTri>,
    #[cfg(not(feature = "jolt-cpp"))]
    collisions: Vec<CollisionEvent>,
}

unsafe impl Send for PhysicsWorld {}
unsafe impl Sync for PhysicsWorld {}

impl PhysicsWorld {
    pub fn new(gravity: Vec3) -> Self {
        #[cfg(feature = "jolt-cpp")]
        let jolt_ptr = unsafe { crate::ffi::lord_jolt_create(gravity.x, gravity.y, gravity.z) };
        Self {
            gravity,
            body_to_entity: HashMap::new(),
            entity_to_body: HashMap::new(),
            #[cfg(feature = "jolt-cpp")]
            jolt_ptr,
            #[cfg(not(feature = "jolt-cpp"))]
            fallback_bodies: Vec::new(),
            #[cfg(not(feature = "jolt-cpp"))]
            fallback_terrain_tris: Vec::new(),
            #[cfg(not(feature = "jolt-cpp"))]
            collisions: Vec::new(),
        }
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
                BodyShape::Box { half_extents } => crate::ffi::lord_jolt_add_box(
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
                BodyShape::Sphere { radius } => crate::ffi::lord_jolt_add_sphere(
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
                } => crate::ffi::lord_jolt_add_convex_hull(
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
                BodyShape::TriangleMesh { vertices, indices } => crate::ffi::lord_jolt_add_mesh(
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

        self.body_to_entity.insert(bid, entity);
        self.entity_to_body.insert(entity, bid);
        bid
    }

    pub fn apply_impulse(&mut self, entity: EntityId, impulse: Vec3) {
        let Some(&bid) = self.entity_to_body.get(&entity) else {
            return;
        };
        #[cfg(feature = "jolt-cpp")]
        unsafe {
            crate::ffi::lord_jolt_apply_impulse(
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
        let clamped_dt = dt.clamp(1.0 / 240.0, 1.0 / 30.0);

        #[cfg(feature = "jolt-cpp")]
        {
            unsafe { crate::ffi::lord_jolt_step(self.jolt_ptr, clamped_dt) };
            let mut buf =
                vec![crate::ffi::LordJoltBodyTransform::default(); self.body_to_entity.len()];
            let count = unsafe {
                crate::ffi::lord_jolt_read_transforms(
                    self.jolt_ptr,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                )
            };
            for bt in &buf[..count as usize] {
                if let Some(&eid) = self.body_to_entity.get(&bt.body_id) {
                    if let Some(mut tr) = transforms.local(eid) {
                        tr.translation = Vec3::from_array(bt.pos);
                        tr.rotation = Quat::from_array(bt.rot);
                        transforms.set_local(eid, tr);
                    }
                }
            }
            let mut ev_buf = [crate::ffi::LordJoltCollisionEvent::default(); 64];
            let ev_count = unsafe {
                crate::ffi::lord_jolt_poll_collisions(self.jolt_ptr, ev_buf.as_mut_ptr(), 64)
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
            self.collisions.clear();
            let terrain_y = |x: f32, z: f32| -> f32 {
                let mut best_y = 0.0_f32;
                for tri in &self.fallback_terrain_tris {
                    if let Some(h) = sample_tri_xz_height(tri.a, tri.b, tri.c, x, z) {
                        if h > best_y {
                            best_y = h;
                        }
                    }
                }
                best_y
            };

            for body in &mut self.fallback_bodies {
                if body.motion != MotionType::Dynamic {
                    continue;
                }
                body.vel += self.gravity * clamped_dt;
                body.pos += body.vel * clamped_dt;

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
        unsafe { crate::ffi::lord_jolt_destroy(self.jolt_ptr) };
    }
}
