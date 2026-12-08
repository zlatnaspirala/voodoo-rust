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

    #[inline]
    pub fn from_center_half_extents(center: Vec3, half_extents: Vec3) -> Self {
        let h = half_extents.abs();
        Self::new(center - h, center + h)
    }

    #[inline]
    pub fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    #[inline]
    pub fn half_extents(self) -> Vec3 {
        (self.max - self.min) * 0.5
    }

    #[inline]
    pub fn translated(self, delta: Vec3) -> Self {
        Self::new(self.min + delta, self.max + delta)
    }

    #[inline]
    pub fn expanded(self, margin: Vec3) -> Self {
        Self::new(self.min - margin, self.max + margin)
    }

    #[inline]
    pub fn union(self, other: Self) -> Self {
        Self::new(self.min.min(other.min), self.max.max(other.max))
    }

    #[inline]
    pub fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    #[inline]
    pub fn contains_point(self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    /// Cheap minimum translation vector (MTV) pushing `self` out of `other` along the
    /// shallowest penetration axis, or `None` when separated.
    pub fn overlap_mtv(self, other: Self) -> Option<Vec3> {
        let dx1 = other.max.x - self.min.x;
        let dx2 = other.min.x - self.max.x;
        if dx1 <= 0.0 || dx2 >= 0.0 {
            return None;
        }
        let dy1 = other.max.y - self.min.y;
        let dy2 = other.min.y - self.max.y;
        if dy1 <= 0.0 || dy2 >= 0.0 {
            return None;
        }
        let dz1 = other.max.z - self.min.z;
        let dz2 = other.min.z - self.max.z;
        if dz1 <= 0.0 || dz2 >= 0.0 {
            return None;
        }

        let px = if dx1.abs() < dx2.abs() { dx1 } else { dx2 };
        let py = if dy1.abs() < dy2.abs() { dy1 } else { dy2 };
        let pz = if dz1.abs() < dz2.abs() { dz1 } else { dz2 };

        let ax = px.abs();
        let ay = py.abs();
        let az = pz.abs();
        if ax <= ay && ax <= az {
            Some(Vec3::new(px, 0.0, 0.0))
        } else if ay <= az {
            Some(Vec3::new(0.0, py, 0.0))
        } else {
            Some(Vec3::new(0.0, 0.0, pz))
        }
    }

    /// Slab ray-AABB intersection returning `(hit_distance, hit_normal)` in `[0.0, max_dist]`.
    pub fn ray_intersect(self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<(f32, Vec3)> {
        let mut tmin = 0.0_f32;
        let mut tmax = max_dist;
        let mut hit_normal = Vec3::ZERO;

        let axes = [
            (origin.x, dir.x, self.min.x, self.max.x, Vec3::X),
            (origin.y, dir.y, self.min.y, self.max.y, Vec3::Y),
            (origin.z, dir.z, self.min.z, self.max.z, Vec3::Z),
        ];

        for (o, d, bmin, bmax, axis_vec) in axes {
            if d.abs() < 1e-8 {
                if o < bmin || o > bmax {
                    return None;
                }
            } else {
                let inv_d = 1.0 / d;
                let mut t1 = (bmin - o) * inv_d;
                let mut t2 = (bmax - o) * inv_d;
                let mut n = -axis_vec * d.signum();
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                if t1 > tmin {
                    tmin = t1;
                    hit_normal = n;
                }
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return None;
                }
            }
        }

        if (0.0..=max_dist).contains(&tmin) {
            Some((tmin, hit_normal))
        } else {
            None
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frustum_culls_behind_and_off_axis() {
        let view = Mat4::look_to_rh(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        let proj = Mat4::perspective_rh(60.0_f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
        let frustum = Frustum::from_view_proj(proj * view);

        let inside = BoundingSphere {
            center: Vec3::new(0.0, 0.0, -5.0),
            radius: 0.5,
        };
        let behind = BoundingSphere {
            center: Vec3::new(0.0, 0.0, 5.0),
            radius: 0.5,
        };
        let far_right = BoundingSphere {
            center: Vec3::new(40.0, 0.0, -5.0),
            radius: 0.5,
        };

        assert!(frustum.intersects_sphere(inside));
        assert!(!frustum.intersects_sphere(behind));
        assert!(!frustum.intersects_sphere(far_right));
    }

    #[test]
    fn aabb_ray_intersect_normals_follow_entered_face_for_all_axes() {
        let aabb = Aabb::from_center_half_extents(Vec3::ZERO, Vec3::ONE);
        let cases = [
            (Vec3::new(5.0, 0.0, 0.0), Vec3::NEG_X, Vec3::X),
            (Vec3::new(-5.0, 0.0, 0.0), Vec3::X, Vec3::NEG_X),
            (Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, Vec3::Y),
            (Vec3::new(0.0, -5.0, 0.0), Vec3::Y, Vec3::NEG_Y),
            (Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, Vec3::Z),
            (Vec3::new(0.0, 0.0, -5.0), Vec3::Z, Vec3::NEG_Z),
        ];

        for (origin, direction, expected_normal) in cases {
            let (_, normal) = aabb
                .ray_intersect(origin, direction, 10.0)
                .expect("ray should hit the AABB");
            assert_eq!(normal, expected_normal);
        }
    }

    #[test]
    fn aabb_overlap_mtv_and_ray_intersect() {
        let box_a = Aabb::from_center_half_extents(Vec3::new(0.0, 0.0, 0.0), Vec3::ONE);
        let box_b = Aabb::from_center_half_extents(Vec3::new(1.5, 0.0, 0.0), Vec3::ONE);
        let mtv = box_a.overlap_mtv(box_b).expect("overlapping boxes");
        assert!((mtv - Vec3::new(-0.5, 0.0, 0.0)).length() < 1e-5);

        let separated = Aabb::from_center_half_extents(Vec3::new(5.0, 0.0, 0.0), Vec3::ONE);
        assert!(box_a.overlap_mtv(separated).is_none());

        let (dist, normal) = box_a
            .ray_intersect(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, 20.0)
            .expect("ray hit front face");
        assert!((dist - 4.0).abs() < 1e-4);
        assert!((normal - Vec3::Z).length() < 1e-4);
        assert!(box_a
            .ray_intersect(Vec3::new(0.0, 0.0, 5.0), Vec3::Z, 20.0)
            .is_none());
    }
}
