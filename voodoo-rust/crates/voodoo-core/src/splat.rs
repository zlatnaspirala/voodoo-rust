use crate::bounds::BoundingSphere;
use crate::id::{EntityId, SplatId};
use bytemuck::{Pod, Zeroable};

/// GPU-aligned 3D Gaussian Splat / point-cloud element (64 bytes, 16-byte aligned).
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct GaussianSplat {
    /// Local-space XYZ position + opacity (w in 0..=1).
    pub position_opacity: [f32; 4],
    /// Local-space 3D Gaussian standard deviation scale (sx, sy, sz, pad).
    pub scale_pad: [f32; 4],
    /// Normalized quaternion [x, y, z, w] rotating local axes into entity space.
    pub rotation: [f32; 4],
    /// Linear RGB color + alpha multiplier (rgba).
    pub color: [f32; 4],
}

impl Default for GaussianSplat {
    fn default() -> Self {
        Self {
            position_opacity: [0.0, 0.0, 0.0, 1.0],
            scale_pad: [0.05, 0.05, 0.05, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            color: [1.0, 1.0, 1.0, 1.0],
        }
    }
}

/// Scene attachment linking an EntityId + Transform to an uploaded splat cloud.
#[derive(Debug, Clone, Copy)]
pub struct SplatInstanceData {
    pub entity: EntityId,
    pub splat: SplatId,
    pub local_bounds: BoundingSphere,
    pub visible: bool,
    pub splat_scale: f32,
    pub opacity_scale: f32,
}
