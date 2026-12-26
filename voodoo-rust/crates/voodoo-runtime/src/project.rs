//! Versioned, editor-independent project document format shared by tools and game runtimes.

use serde::{Deserialize, Serialize};
use voodoo_core::{LightData, ReflectionProbeData, SpriteSheetAnim, Transform, VertexAnimParams, WaterPlaneData};
use voodoo_graph::{NodeGraph, ScriptNodeKind, ScriptVariable};
use voodoo_gltf::geometry::compute_bounds;
use voodoo_gltf::{AnimationClip, GeometryBucket, Meshlet64, PackedVertex};
use voodoo_physics::SoftBodySettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum CameraPathInterpolation {
    Linear,
    #[default]
    CatmullRom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum CameraPathLoopMode {
    #[default]
    Once,
    Loop,
    PingPong,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CameraPathKeyframe {
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub fov_deg: f32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CinematicCameraPath {
    pub keyframes: Vec<CameraPathKeyframe>,
    pub duration_sec: f32,
    pub interpolation: CameraPathInterpolation,
    pub loop_mode: CameraPathLoopMode,
}

impl Default for CinematicCameraPath {
    fn default() -> Self {
        Self {
            keyframes: Vec::new(),
            duration_sec: 8.0,
            interpolation: CameraPathInterpolation::CatmullRom,
            loop_mode: CameraPathLoopMode::Once,
        }
    }
}




#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SavedPrimitiveKind {
    #[default]
    Empty,
    /// Transform-only scene marker with no render geometry.
    SceneEntity,
    Sphere,
    Box,
    Plane,
    PlanarWater,
    Light,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedMaterial {
    #[serde(default)]
    pub textures: voodoo_gltf::PbrMaterialTextureSet,
    /// Optional live video input; decoder and GPU state remain transient.
    #[serde(default)]
    pub video: Option<voodoo_gltf::VideoMaterialAsset>,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
}

/// Material assignment for one mesh slot on a scene entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedMeshMaterial {
    pub slot_index: usize,
    #[serde(default)]
    pub material: Option<SavedMaterial>,
    #[serde(default)]
    pub material_asset: Option<String>,
}

/// Serializable CPU geometry for one scene mesh. GPU handles are deliberately not persisted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedMeshGeometry {
    pub vertices: Vec<SavedMeshVertex>,
    pub lod_indices: [Vec<u32>; 4],
    pub lod_thresholds: [f32; 4],
    pub meshlets: Vec<SavedMeshlet64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SavedMeshlet64 {
    pub index_offset: u32,
    pub index_count: u32,
    pub base_vertex: i32,
    pub _pad: u32,
    pub bounding_sphere: [f32; 4],
    pub cone_axis_cutoff: [f32; 4],
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SavedMeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
}

impl SavedMeshGeometry {
    pub fn from_bucket(bucket: &GeometryBucket) -> Self {
        Self {
            vertices: bucket.vertices.iter().map(|vertex| SavedMeshVertex {
                position: vertex.position,
                normal: vertex.normal,
                tangent: vertex.tangent,
                uv: vertex.uv,
            }).collect(),
            lod_indices: bucket.lod_indices.clone(),
            lod_thresholds: bucket.lod_thresholds,
            meshlets: bucket.meshlets.iter().map(|meshlet| SavedMeshlet64 {
                index_offset: meshlet.index_offset,
                index_count: meshlet.index_count,
                base_vertex: meshlet.base_vertex,
                _pad: meshlet._pad,
                bounding_sphere: meshlet.bounding_sphere,
                cone_axis_cutoff: meshlet.cone_axis_cutoff,
            }).collect(),
        }
    }

    pub fn into_bucket(self) -> GeometryBucket {
        let vertices: Vec<PackedVertex> = self.vertices.into_iter().map(|vertex| PackedVertex {
            position: vertex.position,
            normal: vertex.normal,
            tangent: vertex.tangent,
            uv: vertex.uv,
        }).collect();
        let meshlets: Vec<Meshlet64> = self.meshlets.into_iter().map(|meshlet| Meshlet64 {
            index_offset: meshlet.index_offset,
            index_count: meshlet.index_count,
            base_vertex: meshlet.base_vertex,
            _pad: meshlet._pad,
            bounding_sphere: meshlet.bounding_sphere,
            cone_axis_cutoff: meshlet.cone_axis_cutoff,
        }).collect();
        let bounds = compute_bounds(&vertices);
        GeometryBucket {
            vertices,
            lod_indices: self.lod_indices,
            lod_thresholds: self.lod_thresholds,
            meshlets,
            bounds,
        }
    }
}

/// Complete persisted state for one attached mesh instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedMeshSlot {
    pub slot_index: usize,
    /// Legacy index into SavedProjectFile::mesh_geometries. New projects use geometry_asset.
    #[serde(default)]
    pub geometry_index: usize,
    /// Reusable geometry asset reference, relative to the project's assets root.
    #[serde(default)]
    pub geometry_asset: Option<SavedGeometryRef>,
    #[serde(default)]
    pub material: Option<SavedMaterial>,
    #[serde(default)]
    pub material_asset: Option<String>,
    #[serde(default)]
    pub vertex_anim: Option<VertexAnimParams>,
    #[serde(default)]
    pub sprite: Option<SpriteSheetAnim>,
    #[serde(default = "default_true")]
    pub cast_shadows: bool,
    #[serde(default = "default_true")]
    pub visible: bool,
}

/// Stable reference to geometry stored under the project's assets directory.
/// mesh_index selects a mesh within imported multi-mesh assets; None means a single-geometry asset.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedGeometryRef {
    pub asset: String,
    #[serde(default)]
    pub mesh_index: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPhysics {
    /// 0 = Box, 1 = Sphere, 2 = finite Plane, 3 = parent-mesh convex hull, 4 = parent-mesh static triangle mesh
    pub shape_kind: u8,
    pub half_extents: [f32; 3],
    pub radius: f32,
    /// Asset containing collider geometry. Prefer this over inline geometry in new projects.
    #[serde(default)]
    pub mesh_asset: Option<SavedGeometryRef>,
    /// Legacy triangle-mesh vertices in collider-local space; retained for migration only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_vertices: Vec<[f32; 3]>,
    /// Legacy triangle-mesh indices; retained for migration only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_indices: Vec<u32>,
    /// 0 = Static, 1 = Kinematic, 2 = Dynamic
    pub motion: u8,
    pub mass: f32,
    pub restitution: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubScriptData {
    pub id: String,
    pub name: String,
    pub is_controller: bool,
    pub graph: NodeGraph<ScriptNodeKind>,
}

impl SubScriptData {
    pub fn new(owner_name: &str, is_controller: bool) -> Self {
        let ts = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
            }
            #[cfg(target_arch = "wasm32")]
            {
                0
            }
        };
        let clean_owner = owner_name.to_lowercase().replace(' ', "_");
        let id = format!("subscript_{clean_owner}_{ts}");
        let name = if is_controller {
            format!("{owner_name}_Controller")
        } else {
            format!("{owner_name}_SubScript")
        };
        let graph = voodoo_graph::create_subscript_graph(owner_name, is_controller);
        Self {
            id,
            name,
            is_controller,
            graph,
        }
    }
}

/// Small per-entity networking configuration. Runtime counters and ownership leases are transient.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedNetworkSettings {
    /// NetEmitMask bit flags: position, rotation, scale, vertex animation, sprite animation, material.
    pub mask: u32,
    pub rate_hz: f32,
}

impl Default for SavedNetworkSettings {
    fn default() -> Self {
        Self { mask: 0, rate_hz: 20.0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedEntity {
    pub name: String,
    pub active: bool,
    pub transform: Transform,
    /// Optional entity-attached scene camera; its framebuffer remains a runtime GPU resource.
    #[serde(default)]
    pub scene_camera: Option<voodoo_core::SceneCameraData>,
    pub primitive: SavedPrimitiveKind,
    pub water: Option<WaterPlaneData>,
    #[serde(default)]
    pub light: Option<LightData>,
    pub material: Option<SavedMaterial>,
    /// Optional shared material asset path, relative to the project's assets root.
    #[serde(default)]
    pub material_asset: Option<String>,
    /// Per-mesh material assignments; legacy material fields above remain as fallback.
    #[serde(default)]
    pub material_slots: Vec<SavedMeshMaterial>,
    /// Geometry and render state for every attached mesh instance.
    #[serde(default)]
    pub mesh_slots: Vec<SavedMeshSlot>,
    pub physics: Option<SavedPhysics>,
    /// Optional XPBD cloth / volumetric soft-body simulation attached to a mesh slot.
    #[serde(default)]
    pub soft_body: Option<SoftBodySettings>,
    /// Per-entity automatic replication channels; legacy projects default to disabled.
    #[serde(default)]
    pub network: SavedNetworkSettings,
    pub vertex_anim: Option<VertexAnimParams>,
    pub sprite: Option<SpriteSheetAnim>,
    #[serde(default)]
    pub parent_name: Option<String>,
    #[serde(default)]
    pub sub_script: Option<SubScriptData>,
}

fn default_true() -> bool {
    true
}

fn default_motion_blur_strength() -> f32 {
    0.5
}

fn default_next_script_variable_id() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedRenderSettings {
    pub enable_hiz_occlusion: bool,
    pub enable_ssr: bool,
    pub enable_contact_shadows: bool,
    pub enable_planar_water: bool,
    #[serde(default = "default_true")]
    pub enable_postfx: bool,
    pub enable_bloom: bool,
    #[serde(default = "default_true")]
    pub enable_fxaa: bool,
    #[serde(default = "default_true")]
    pub enable_motion_blur: bool,
    pub pcss_softness: f32,
    pub bloom_strength: f32,
    #[serde(default = "default_motion_blur_strength")]
    pub motion_blur_strength: f32,
    pub exposure: f32,
    pub cull_meshlet64: bool,
}

/// Animation clip data and its node mapping in the saved entity array.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedAnimationClip {
    pub clip: AnimationClip,
    #[serde(default)]
    pub node_entity_indices: Vec<Option<usize>>,
    #[serde(default = "default_true")]
    pub looping: bool,
    #[serde(default = "default_animation_speed")]
    pub speed: f32,
    #[serde(default = "default_true")]
    pub playing: bool,
}

fn default_animation_speed() -> f32 {
    1.0
}

/// A reusable cinematic camera path stored as a project asset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedCinematicPath {
    /// Stable project-local identifier referenced by visual scripts.
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub path: CinematicCameraPath,
}

impl SavedCinematicPath {
    pub fn new(id: u64, name: impl Into<String>, path: CinematicCameraPath) -> Self {
        Self { id, name: name.into(), path }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedProjectFile {
    pub version: u32,
    pub project_name: String,
    pub camera_mode: u8,
    /// Legacy single-path field retained for loading older project files.
    #[serde(default)]
    pub cinematic_path: CinematicCameraPath,
    /// Reusable cinematic path assets. VM nodes reference these by stable ID.
    #[serde(default)]
    pub cinematic_paths: Vec<SavedCinematicPath>,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub camera_dist: f32,
    pub camera_target: [f32; 3],
    pub ortho_height: f32,
    pub render: SavedRenderSettings,
    pub entities: Vec<SavedEntity>,
    /// Skeletal animation clips mapped to stable indices in the saved entity array.
    #[serde(default)]
    pub animations: Vec<SavedAnimationClip>,
    /// Legacy inline geometry table retained for loading older projects during migration.
    /// New projects should store geometry in Assets and leave this empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_geometries: Vec<SavedMeshGeometry>,
    pub lights: Vec<LightData>,
    pub probes: Vec<ReflectionProbeData>,
    /// Opaque editor-authored shader graph JSON; runtime builds preserve it without enabling shader-authoring/Naga.
    pub shader_graph: serde_json::Value,
    pub script_graph: NodeGraph<ScriptNodeKind>,
    #[serde(default)]
    pub script_variables: Vec<ScriptVariable>,
    #[serde(default = "default_next_script_variable_id")]
    pub next_script_variable_id: u64,
    #[serde(default)]
    pub ui_canvas: Option<voodoo_ui::UiCanvas>,
}



impl SavedProjectFile {
    /// Decode a project document while preserving the established on-disk JSON schema.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut project: Self = serde_json::from_str(json)
            .map_err(|error| format!("Invalid Voodoo project JSON: {error}"))?;
        // Migrate the historical single camera path into the asset collection.
        // Keep the legacy field populated as well so older editor/runtime builds
        // can still read projects saved by newer versions.
        if project.cinematic_paths.is_empty() && !project.cinematic_path.keyframes.is_empty() {
            project.cinematic_paths.push(SavedCinematicPath::new(
                1,
                "Cinematic Path",
                project.cinematic_path.clone(),
            ));
        }
        Ok(project)
    }

    /// Encode a project document using the established on-disk JSON schema.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|error| format!("Could not encode Voodoo project JSON: {error}"))
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use voodoo_gltf::{AnimationChannel, AnimationValues};

    #[test]
    fn legacy_saved_material_defaults_video_to_none() {
        let json = r#"{
            "textures":{},
            "base_color":[1.0,1.0,1.0,1.0],
            "metallic":0.0,
            "roughness":1.0,
            "emissive":[0.0,0.0,0.0]
        }"#;
        let material: SavedMaterial = serde_json::from_str(json).unwrap();
        assert!(material.video.is_none());
    }

    #[test]
    fn video_material_source_and_playback_settings_round_trip() {
        let material = SavedMaterial {
            textures: Default::default(),
            video: Some(voodoo_gltf::VideoMaterialAsset {
                source: Some(voodoo_gltf::VideoMaterialSource::File {
                    asset: "videos/intro.mp4".into(),
                }),
                autoplay: false,
                looping: false,
                muted: true,
                fit: voodoo_gltf::VideoMaterialFit::Cover,
                uv_scale: [1.0, 1.0],
                uv_offset: [0.0, 0.0],
            }),
            base_color: [1.0; 4],
            metallic: 0.0,
            roughness: 1.0,
            emissive: [0.0; 3],
        };
        let json = serde_json::to_string(&material).unwrap();
        let decoded: SavedMaterial = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.video.unwrap().source,
            Some(voodoo_gltf::VideoMaterialSource::File { asset: "videos/intro.mp4".into() }));
    }

    #[test]
    fn legacy_entity_without_scene_camera_deserializes() {
        let json = r#"{
            "name":"LegacyCube","active":true,
            "transform":{"translation":[0.0,0.0,0.0],"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0]},
            "primitive":"Box","water":null,"light":null,"material":null,
            "physics":null,"vertex_anim":null,"sprite":null
        }"#;
        let entity: SavedEntity = serde_json::from_str(json).unwrap();
        assert!(entity.scene_camera.is_none());
    }

    #[test]
    fn scene_camera_settings_round_trip_without_gpu_resources() {
        let mut entity: SavedEntity = serde_json::from_str(r#"{
            "name":"Camera","active":true,
            "transform":{"translation":[0.0,0.0,0.0],"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0]},
            "primitive":"SceneEntity","water":null,"light":null,"material":null,
            "physics":null,"vertex_anim":null,"sprite":null
        }"#).unwrap();
        entity.scene_camera = Some(voodoo_core::SceneCameraData {
            target: "security_feed".into(),
            width: 1024,
            height: 576,
            ..Default::default()
        });
        let encoded = serde_json::to_string(&entity).unwrap();
        let decoded: SavedEntity = serde_json::from_str(&encoded).unwrap();
        let camera = decoded.scene_camera.unwrap();
        assert_eq!(camera.target, "security_feed");
        assert_eq!((camera.width, camera.height), (1024, 576));
    }

    #[test]
    fn network_settings_round_trip_and_legacy_defaults() {
        let legacy = r#"{
            "name":"LegacyCube","active":true,
            "transform":{"translation":[0.0,0.0,0.0],"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0]},
            "primitive":"Box","water":null,"light":null,"material":null,
            "physics":null,"vertex_anim":null,"sprite":null
        }"#;
        let old_entity: SavedEntity = serde_json::from_str(legacy).unwrap();
        assert_eq!(old_entity.network.mask, 0);
        assert_eq!(old_entity.network.rate_hz, 20.0);

        let mut entity = old_entity;
        entity.network = SavedNetworkSettings { mask: 0b11_0101, rate_hz: 48.0 };
        let json = serde_json::to_string(&entity).unwrap();
        let decoded: SavedEntity = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.network.mask, 0b11_0101);
        assert_eq!(decoded.network.rate_hz, 48.0);
    }

    #[test]
    fn legacy_entity_json_remains_compatible() {
        let json = r#"{
            "name":"LegacyCube","active":true,
            "transform":{"translation":[0.0,0.0,0.0],"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0]},
            "primitive":"Box","water":null,"light":null,"material":null,
            "physics":null,"vertex_anim":null,"sprite":null
        }"#;
        let entity: SavedEntity = serde_json::from_str(json).expect("legacy entity should decode");
        assert!(entity.mesh_slots.is_empty());
        assert!(entity.material_asset.is_none());
    }

    #[test]
    fn saved_animation_clip_round_trips_node_mapping_and_playback() {
        let saved = SavedAnimationClip {
            clip: AnimationClip {
                name: "Walk".into(),
                duration_sec: 1.25,
                channels: vec![AnimationChannel {
                    node_index: 0,
                    timestamps: vec![0.0, 1.25],
                    values: AnimationValues::Translations(vec![
                        glam::Vec3::ZERO,
                        glam::Vec3::X,
                    ]),
                }],
            },
            node_entity_indices: vec![Some(3), None],
            looping: false,
            speed: 1.5,
            playing: false,
        };

        let json = serde_json::to_string(&saved).expect("serialize saved animation");
        let decoded: SavedAnimationClip =
            serde_json::from_str(&json).expect("deserialize saved animation");
        assert_eq!(decoded.clip.name, "Walk");
        assert!((decoded.clip.duration_sec - 1.25).abs() < f32::EPSILON);
        assert_eq!(decoded.node_entity_indices, vec![Some(3), None]);
        assert!(!decoded.looping);
        assert!((decoded.speed - 1.5).abs() < f32::EPSILON);
        assert!(!decoded.playing);
        assert_eq!(decoded.clip.channels.len(), 1);
    }


    #[test]
    fn geometry_asset_reference_round_trips() {
        let reference = SavedGeometryRef { asset: "models/props/rock.glb".into(), mesh_index: Some(2) };
        let slot = SavedMeshSlot {
            slot_index: 1, geometry_index: 0, geometry_asset: Some(reference.clone()),
            material: None, material_asset: None, vertex_anim: None, sprite: None,
            cast_shadows: true, visible: true,
        };
        let json = serde_json::to_string(&slot).expect("serialize mesh slot");
        let decoded: SavedMeshSlot = serde_json::from_str(&json).expect("deserialize mesh slot");
        assert_eq!(decoded.geometry_asset, Some(reference));
        assert_eq!(decoded.geometry_index, 0);
    }

    #[test]
    fn legacy_inline_collider_geometry_remains_readable_and_empty_data_is_omitted() {
        let legacy = r#"{
            "shape_kind":4,"half_extents":[0.0,0.0,0.0],"radius":0.0,
            "mesh_vertices":[[0.0,0.0,0.0],[1.0,0.0,0.0],[0.0,1.0,0.0]],
            "mesh_indices":[0,1,2],"motion":0,"mass":1.0,"restitution":0.0
        }"#;
        let decoded: SavedPhysics = serde_json::from_str(legacy).expect("read legacy collider");
        assert_eq!(decoded.mesh_indices, vec![0, 1, 2]);
        assert!(decoded.mesh_asset.is_none());
        let current = SavedPhysics {
            shape_kind: 4, half_extents: [0.0; 3], radius: 0.0,
            mesh_asset: Some(SavedGeometryRef { asset: "models/rock.glb".into(), mesh_index: Some(1) }),
            mesh_vertices: Vec::new(), mesh_indices: Vec::new(),
            motion: 0, mass: 1.0, restitution: 0.0,
        };
        let json = serde_json::to_string(&current).expect("serialize asset-backed collider");
        assert!(!json.contains("mesh_vertices"));
        assert!(!json.contains("mesh_indices"));
        assert!(json.contains("models/rock.glb"));
    }

    #[test]
    fn project_json_codec_reports_invalid_input() {
        assert!(SavedProjectFile::from_json("{").is_err());
    }
}
