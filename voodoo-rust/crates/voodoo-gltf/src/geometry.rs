use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use voodoo_core::BoundingSphere;

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct PackedVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct LodRange {
    pub first_index: u32,
    pub index_count: u32,
    pub base_vertex: i32,
    pub min_screen_radius: f32,
}

/// Modular 64-vertex / 124-triangle cluster descriptor for Phase 2 meshlet culling.
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct Meshlet64 {
    pub index_offset: u32,
    pub index_count: u32,
    pub base_vertex: i32,
    pub _pad: u32,
    pub bounding_sphere: [f32; 4],
    pub cone_axis_cutoff: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct GeometryBucket {
    pub vertices: Vec<PackedVertex>,
    pub lod_indices: [Vec<u32>; 4],
    pub lod_thresholds: [f32; 4],
    pub meshlets: Vec<Meshlet64>,
    pub bounds: BoundingSphere,
}

#[derive(Debug, Clone)]
pub struct PbrMaterialAsset {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub ior: f32,
    pub transmission: f32,
}

impl Default for PbrMaterialAsset {
    fn default() -> Self {
        Self {
            name: "DefaultPBR".into(),
            base_color: [0.82, 0.84, 0.88, 1.0],
            metallic: 0.15,
            roughness: 0.35,
            emissive: [0.0; 3],
            ior: 1.5,
            transmission: 0.0,
        }
    }
}

pub fn compute_bounds(vertices: &[PackedVertex]) -> BoundingSphere {
    if vertices.is_empty() {
        return BoundingSphere::default();
    }
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for v in vertices {
        let p = Vec3::from_array(v.position);
        min = min.min(p);
        max = max.max(p);
    }
    let center = (min + max) * 0.5;
    let mut radius = 0.0_f32;
    for v in vertices {
        let p = Vec3::from_array(v.position);
        radius = radius.max((p - center).length());
    }
    BoundingSphere {
        center,
        radius: radius.max(0.001),
    }
}
