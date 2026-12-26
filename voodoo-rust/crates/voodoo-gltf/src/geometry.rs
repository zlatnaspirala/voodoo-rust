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

/// Video source assigned to a PBR material. The source is resolved by the runtime;
/// decoder/media handles and GPU resources are never serialized into project assets.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VideoMaterialSource {
    File { asset: String },
    Webcam { device_id: Option<String> },
    CameraRenderTarget { target: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum VideoMaterialFit {
    #[default]
    Stretch,
    Contain,
    Cover,
}

/// Small, serializable video-material settings. Frame data remains transient GPU content.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct VideoMaterialAsset {
    pub source: Option<VideoMaterialSource>,
    pub autoplay: bool,
    pub looping: bool,
    pub muted: bool,
    pub fit: VideoMaterialFit,
    pub uv_scale: [f32; 2],
    pub uv_offset: [f32; 2],
}

impl Default for VideoMaterialAsset {
    fn default() -> Self {
        Self {
            source: None,
            autoplay: true,
            looping: true,
            muted: true,
            fit: VideoMaterialFit::Stretch,
            uv_scale: [1.0, 1.0],
            uv_offset: [0.0, 0.0],
        }
    }
}

/// Texture references and sampling conventions shared by editor-authored and glTF materials.
/// Paths are relative to the project's assets directory. Packed ORM follows glTF channel order:
/// R = occlusion, G = roughness, B = metallic.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct PbrMaterialTextureSet {
    #[serde(default)] pub base_color: Option<String>,
    #[serde(default)] pub normal: Option<String>,
    #[serde(default)] pub roughness: Option<String>,
    #[serde(default)] pub metallic: Option<String>,
    #[serde(default)] pub ao: Option<String>,
    #[serde(default)] pub orm: Option<String>,
    #[serde(default)] pub displacement: Option<String>,
    #[serde(default)] pub normal_map_type: NormalMapType,
    #[serde(default)] pub uv_scale: [f32; 2],
    #[serde(default)] pub uv_offset: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum NormalMapType { DirectX, #[default] OpenGL }

impl PbrMaterialTextureSet {
    /// Resolve an individually configured map, falling back to packed ORM when applicable.
    pub fn map_path(&self, channel: PbrMapChannel) -> Option<&str> {
        match channel {
            PbrMapChannel::Roughness => self.roughness.as_deref().or(self.orm.as_deref()),
            PbrMapChannel::Metallic => self.metallic.as_deref().or(self.orm.as_deref()),
            PbrMapChannel::Ao => self.ao.as_deref().or(self.orm.as_deref()),
            PbrMapChannel::BaseColor => self.base_color.as_deref(),
            PbrMapChannel::Normal => self.normal.as_deref(),
            PbrMapChannel::Displacement => self.displacement.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PbrMapChannel { BaseColor, Normal, Roughness, Metallic, Ao, Displacement }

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
