use crate::geometry::{GeometryBucket, PackedVertex, compute_bounds};
use crate::lod_builder::{build_lod_chain, build_meshlets};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TerrainPreset {
    Fbm,
    Ridge,
    RollingHills,
    HalfPipe,
    BigHill,
    Valley,
    Crater,
}

impl TerrainPreset {
    pub fn all() -> &'static [TerrainPreset] {
        &[
            TerrainPreset::Fbm,
            TerrainPreset::Ridge,
            TerrainPreset::RollingHills,
            TerrainPreset::HalfPipe,
            TerrainPreset::BigHill,
            TerrainPreset::Valley,
            TerrainPreset::Crater,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            TerrainPreset::Fbm => "Fbm",
            TerrainPreset::Ridge => "Ridge",
            TerrainPreset::RollingHills => "Rolling Hills",
            TerrainPreset::HalfPipe => "HalfPipe",
            TerrainPreset::BigHill => "BigHill",
            TerrainPreset::Valley => "Valley",
            TerrainPreset::Crater => "Crater",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinateSpaceJson {
    pub cube_local_min: [f32; 3],
    pub cube_local_max: [f32; 3],
    pub cube_unit_size: [f32; 3],
    pub handedness: String,
    pub rotation_order: String,
}

impl Default for CoordinateSpaceJson {
    fn default() -> Self {
        Self {
            cube_local_min: [-1.0, -1.0, -1.0],
            cube_local_max: [1.0, 1.0, 1.0],
            cube_unit_size: [2.0, 2.0, 2.0],
            handedness: "right-handed-y-up".into(),
            rotation_order: "XYZ".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RgbColorJson {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Default for RgbColorJson {
    fn default() -> Self {
        Self {
            r: 0.5,
            g: 0.5,
            b: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumePhysicsJson {
    pub enabled: bool,
    pub mass: f32,
    pub group: u32,
    pub mesh_type: String,
}

impl Default for VolumePhysicsJson {
    fn default() -> Self {
        Self {
            enabled: false,
            mass: 0.0,
            group: 1,
            mesh_type: "Cube".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeJson {
    pub id: String,
    pub name: String,
    pub category: String,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub rotation_rad: [f32; 3],
    pub scale: [f32; 3],
    pub half_extents: [f32; 3],
    pub local_min: [f32; 3],
    pub local_max: [f32; 3],
    pub ambient_color: RgbColorJson,
    pub is_blend: bool,
    pub blend_alpha: f32,
    pub physics: VolumePhysicsJson,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainEntryJson {
    pub id: String,
    pub name: String,
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub rotation_rad: [f32; 3],
    pub width: f32,
    pub depth: f32,
    pub segments_x: u32,
    pub segments_z: u32,
    pub rows: u32,
    pub cols: u32,
    pub cell_size_x: f32,
    pub cell_size_z: f32,
    pub min_height: f32,
    pub max_height: f32,
    pub height_scale: f32,
    pub heights: Vec<f32>,
}

/// 1:1 schema-compatible serializer/deserializer for `zlatnaspirala/the-beast-block`
/// `"blocking-volumes-v1"` terrain & blocking-volume exports.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockingVolumesDocument {
    pub format: String,
    pub exported_at: String,
    #[serde(default)]
    pub coordinate_space: CoordinateSpaceJson,
    pub count: usize,
    pub terrain_count: usize,
    #[serde(default)]
    pub volumes: Vec<VolumeJson>,
    #[serde(default)]
    pub terrains: Vec<TerrainEntryJson>,
}

/// Evaluates normalized procedural heightfield elevation for `(nx, nz)` in `[-1.0, 1.0]`.
pub fn sample_terrain_preset(preset: TerrainPreset, nx: f32, nz: f32, seed: f32) -> f32 {
    let r = (nx * nx + nz * nz).sqrt();
    match preset {
        TerrainPreset::Fbm => {
            let p = Vec2::new(nx * 3.2 + seed, nz * 3.2 - seed);
            let h1 = p.x.sin() * p.y.cos();
            let h2 = ((p.x * 2.3 + 1.1).cos() * (p.y * 2.1 - 0.7).sin()) * 0.4;
            let h3 = ((p.x * 5.1).sin() + (p.y * 4.7).cos()) * 0.12;
            (h1 + h2 + h3 + 1.5).max(0.0)
        }
        TerrainPreset::Ridge => {
            let ridge = 1.0 - (nx * 1.45 + (nz * 2.4 + seed).sin() * 0.25).abs();
            (ridge.max(0.0).powf(1.8)) * 4.5
        }
        TerrainPreset::RollingHills => {
            let h = 2.6 + (nx * 3.5 + seed).sin() * 1.6 + (nz * 3.2 - seed * 0.5).cos() * 1.4;
            let detail = ((nx * 7.5 + nz * 5.0).sin() * 0.6).abs();
            (h + detail).max(0.0)
        }
        TerrainPreset::HalfPipe => (nx * nx * 5.0).clamp(0.0, 6.0),
        TerrainPreset::BigHill => (-r * r * 2.8).exp() * 6.0,
        TerrainPreset::Valley => (r * r * 3.2).min(5.0),
        TerrainPreset::Crater => {
            let rim = (-(r - 0.55).powi(2) * 18.0).exp() * 3.5;
            let bowl = (-r * r * 10.0).exp() * 2.8;
            (rim - bowl + 2.8).max(0.0)
        }
    }
}

pub fn build_terrain_entry(
    id: impl Into<String>,
    name: impl Into<String>,
    preset: TerrainPreset,
    width: f32,
    depth: f32,
    segments_x: u32,
    segments_z: u32,
    height_scale: f32,
    seed: f32,
) -> TerrainEntryJson {
    let sx = segments_x.max(2);
    let sz = segments_z.max(2);
    let cols = sx + 1;
    let rows = sz + 1;
    let mut heights = Vec::with_capacity((rows * cols) as usize);
    let mut min_height = f32::MAX;
    let mut max_height = f32::MIN;

    for z in 0..rows {
        let nz = (z as f32 / sz as f32) * 2.0 - 1.0;
        for x in 0..cols {
            let nx = (x as f32 / sx as f32) * 2.0 - 1.0;
            let h = sample_terrain_preset(preset, nx, nz, seed);
            min_height = min_height.min(h);
            max_height = max_height.max(h);
            heights.push(h);
        }
    }

    TerrainEntryJson {
        id: id.into(),
        name: name.into(),
        position: [0.0, 0.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        rotation_rad: [0.0, 0.0, 0.0],
        width,
        depth,
        segments_x: sx,
        segments_z: sz,
        rows,
        cols,
        cell_size_x: width / sx as f32,
        cell_size_z: depth / sz as f32,
        min_height,
        max_height,
        height_scale,
        heights,
    }
}

pub fn build_blocking_volumes_document(
    preset: TerrainPreset,
    height_scale: f32,
) -> BlockingVolumesDocument {
    let terrain = build_terrain_entry(
        "terr_voodoo_01",
        format!("{} Terrain", preset.label()),
        preset,
        120.0,
        120.0,
        48,
        48,
        height_scale,
        1.0,
    );
    BlockingVolumesDocument {
        format: "blocking-volumes-v1".into(),
        exported_at: "2026-12-06T00:00:00.000Z".into(),
        coordinate_space: CoordinateSpaceJson::default(),
        count: 0,
        terrain_count: 1,
        volumes: Vec::new(),
        terrains: vec![terrain],
    }
}

pub fn terrain_entry_to_geometry(terrain: &TerrainEntryJson) -> GeometryBucket {
    let cols = terrain.cols.max(terrain.segments_x + 1).max(2);
    let rows = terrain.rows.max(terrain.segments_z + 1).max(2);
    let seg_x = (cols - 1).max(1);
    let seg_z = (rows - 1).max(1);

    let total_w = if terrain.width > 0.0 {
        terrain.width
    } else {
        seg_x as f32 * terrain.cell_size_x.max(0.5)
    };
    let total_d = if terrain.depth > 0.0 {
        terrain.depth
    } else {
        seg_z as f32 * terrain.cell_size_z.max(0.5)
    };
    let cell_x = total_w / seg_x as f32;
    let cell_z = total_d / seg_z as f32;
    let half_w = total_w * 0.5;
    let half_d = total_d * 0.5;

    let h_at = |ix: u32, iz: u32| -> f32 {
        let x = ix.min(cols - 1);
        let z = iz.min(rows - 1);
        let idx = (z * cols + x) as usize;
        terrain.heights.get(idx).copied().unwrap_or(0.0) * terrain.height_scale
    };

    let mut vertices = Vec::with_capacity((rows * cols) as usize);
    let mut indices = Vec::with_capacity((seg_x * seg_z * 6) as usize);

    for z in 0..rows {
        let tz = z as f32 / seg_z as f32;
        let wz = tz * total_d - half_d;
        for x in 0..cols {
            let tx = x as f32 / seg_x as f32;
            let wx = tx * total_w - half_w;
            let wy = h_at(x, z);

            let hl = h_at(x.saturating_sub(1), z);
            let hr = h_at(x + 1, z);
            let hd = h_at(x, z.saturating_sub(1));
            let hu = h_at(x, z + 1);
            let dx = if x == 0 || x == cols - 1 { cell_x } else { cell_x * 2.0 };
            let dz = if z == 0 || z == rows - 1 { cell_z } else { cell_z * 2.0 };
            let normal = Vec3::new(-(hr - hl) / dx, 1.0, -(hu - hd) / dz).normalize();
            let tangent = Vec3::new(dx, hr - hl, 0.0).normalize();

            vertices.push(PackedVertex {
                position: [wx, wy, wz],
                normal: normal.to_array(),
                tangent: [tangent.x, tangent.y, tangent.z, 1.0],
                uv: [tx * 8.0, tz * 8.0],
            });
        }
    }

    for z in 0..seg_z {
        for x in 0..seg_x {
            let a = z * cols + x;
            let b = a + 1;
            let c = (z + 1) * cols + x;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    let (mut lod_indices, lod_thresholds) = build_lod_chain(&vertices, &indices);
    let (meshlets, meshlet_indices) = build_meshlets(&vertices, &lod_indices[0]);
    lod_indices[0] = meshlet_indices;
    let bounds = compute_bounds(&vertices);
    GeometryBucket {
        vertices,
        lod_indices,
        lod_thresholds,
        meshlets,
        bounds,
    }
}

pub fn export_blocking_volumes_json(
    doc: &BlockingVolumesDocument,
) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(doc)
}

pub fn import_blocking_volumes_json(
    json: &str,
) -> Result<BlockingVolumesDocument, serde_json::Error> {
    serde_json::from_str(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_blocking_volumes_v1() {
        let mut doc = build_blocking_volumes_document(TerrainPreset::RollingHills, 1.0);
        doc.volumes.push(VolumeJson {
            id: "vol_test_1".into(),
            name: "Block 09".into(),
            category: "solid".into(),
            position: [-11.0, 3.486, -11.0],
            rotation_deg: [0.0, 0.0, 0.0],
            rotation_rad: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            half_extents: [1.0, 1.0, 1.0],
            local_min: [-1.0, -1.0, -1.0],
            local_max: [1.0, 1.0, 1.0],
            ambient_color: RgbColorJson::default(),
            is_blend: false,
            blend_alpha: 0.5,
            physics: VolumePhysicsJson::default(),
        });
        doc.count = doc.volumes.len();

        let json = export_blocking_volumes_json(&doc).expect("serialize");
        let parsed = import_blocking_volumes_json(&json).expect("deserialize");
        assert_eq!(parsed.format, "blocking-volumes-v1");
        assert_eq!(parsed.volumes.len(), 1);
        assert_eq!(parsed.terrains.len(), 1);
        let bucket = terrain_entry_to_geometry(&parsed.terrains[0]);
        assert_eq!(bucket.vertices.len(), (49 * 49) as usize);
    }
}
