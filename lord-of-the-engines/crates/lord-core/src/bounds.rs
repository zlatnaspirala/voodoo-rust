use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct BoundingSphere {
    pub center: Vec3,
    pub radius: f32,
}

impl Default for BoundingSphere {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            radius: 1.0,
        }
    }
}

impl BoundingSphere {
    pub fn from_aabb(aabb: Aabb) -> Self {
        let center = (aabb.min + aabb.max) * 0.5;
        let radius = (aabb.max - center).length();
        Self { center, radius }
    }

    pub fn transformed(&self, world: Mat4) -> Self {
        let center = world.transform_point3(self.center);
        let sx = world.x_axis.truncate().length();
        let sy = world.y_axis.truncate().length();
        let sz = world.z_axis.truncate().length();
        let max_scale = sx.max(sy).max(sz);
        Self {
            center,
            radius: self.radius * max_scale,
        }
    }
}

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct Aabb {
    pub min: Vec3,
    pub _pad0: f32,
    pub max: Vec3,
    pub _pad1: f32,
}

impl Default for Aabb {
    fn default() -> Self {
        Self {
            min: Vec3::splat(-0.5),
            _pad0: 0.0,
            max: Vec3::splat(0.5),
            _pad1: 0.0,
        }
    }
}

impl Aabb {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self {
            min,
            _pad0: 0.0,
            max,
            _pad1: 0.0,
        }
    }

    pub fn union(self, other: Self) -> Self {
        Self::new(self.min.min(other.min), self.max.max(other.max))
    }
}

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct Frustum {
    pub planes: [Vec4; 6],
}

impl Frustum {
    /// Gribb-Hartmann frustum plane extraction for column-major row-normalized WebGPU clip space (z in [0, 1]).
    pub fn from_view_proj(m: Mat4) -> Self {
        let r0 = m.row(0);
        let r1 = m.row(1);
        let r2 = m.row(2);
        let r3 = m.row(3);

        let raw = [
            r3 + r0, // Left
            r3 - r0, // Right
            r3 + r1, // Bottom
            r3 - r1, // Top
            r2,      // Near (WebGPU [0, 1] NDC)
            r3 - r2, // Far
        ];

        let mut planes = [Vec4::ZERO; 6];
        for (i, p) in raw.into_iter().enumerate() {
            let inv_len = 1.0 / p.truncate().length().max(1e-8);
            planes[i] = p * inv_len;
        }
        Self { planes }
    }

    #[inline]
    pub fn intersects_sphere(&self, sphere: BoundingSphere) -> bool {
        for plane in self.planes {
            let dist = plane.truncate().dot(sphere.center) + plane.w;
            if dist < -sphere.radius {
                return false;
            }
        }
        true
    }
}
