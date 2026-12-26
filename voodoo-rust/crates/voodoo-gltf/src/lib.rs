pub mod animation;
pub mod geometry;
pub mod loader;
pub mod lod_builder;
pub mod morph;
pub mod ply;
pub mod procedural;
pub mod terrain_json;

pub use animation::{AnimationChannel, AnimationClip, AnimationValues, parse_bvh_animation};
pub use geometry::{GeometryBucket, LodRange, Meshlet64, PackedVertex, PbrMapChannel, PbrMaterialAsset, PbrMaterialTextureSet, NormalMapType, VideoMaterialAsset, VideoMaterialFit, VideoMaterialSource};
pub use loader::{
    GltfError, ImportedMesh, ImportedNode, ImportedSplatCloud, SceneImport, load_glb_async,
    load_glb_bytes, load_obj_async, load_obj_bytes,
};
pub use lod_builder::{build_lod_chain, build_lod_chain_with_optimization, build_meshlets};
pub use morph::{blend_morph_vertices, build_morph_to_target};
pub use ply::{PlyFormat, PlyKind, load_ply_bytes};
#[cfg(feature = "editor-inspection")]
pub use ply::{PlySummary, inspect_ply_summary};
pub use procedural::{
    create_box, create_capsule, create_cone, create_cylinder, create_icosphere, create_pbr_sphere,
    create_plane, create_sprite_quad, create_subdivided_box, create_terrain_grid, create_torus,
    create_torus_knot, create_named_geometry,
};
pub use terrain_json::{
    BlockingVolumesDocument, CoordinateSpaceJson, RgbColorJson, TerrainEntryJson, TerrainPreset,
    VolumeJson, VolumePhysicsJson, build_blocking_volumes_document, build_terrain_entry,
    export_blocking_volumes_json, import_blocking_volumes_json, sample_terrain_preset,
    terrain_entry_to_geometry,
};
