export interface ApiParam {
  name: string;
  ty: string;
  description: string;
}

export interface ApiItem {
  id: string;
  crateName: string;
  modulePath: string;
  kind: 'Struct' | 'Enum' | 'Function' | 'Trait' | 'Pass' | 'Example';
  symbol: string;
  summary: string;
  signature: string;
  params: ApiParam[];
  example?: string;
}

export interface CrateSection {
  id: string;
  crateName: string;
  responsibility: string;
  targetSupport: string;
  items: ApiItem[];
}

export interface PlatformBuildSpec {
  id: 'linux' | 'macos' | 'windows' | 'emscripten' | 'android' | 'ios';
  label: string;
  gpuBackend: string;
  rhiTier: string;
  prereqs: string;
  commands: string;
}

export interface NodeCatalogEntry {
  graph: 'VisualScript' | 'ShaderGraph';
  category: string;
  kind: string;
  title: string;
  inputs: { name: string; ty: string; defaultVal: string }[];
  outputs: { name: string; ty: string }[];
}

export const PLATFORM_BUILDS: PlatformBuildSpec[] = [
  {
    id: 'linux',
    label: 'Linux (Vulkan)',
    gpuBackend: 'wgpu · Vulkan',
    rhiTier: 'Tier 1 (Subgroups + MDI)',
    prereqs: 'Ubuntu/Debian: build-essential cmake pkg-config libvulkan-dev libx11-dev libxkbcommon-dev libwayland-dev',
    commands: `cargo run -p lord-editor --release
cargo run -p lord-signaling --release`,
  },
  {
    id: 'macos',
    label: 'macOS (Metal)',
    gpuBackend: 'wgpu · Metal',
    rhiTier: 'Tier 1 / Tier 2 Auto',
    prereqs: 'Xcode Command Line Tools (xcode-select --install)',
    commands: `cargo run -p lord-editor --release`,
  },
  {
    id: 'windows',
    label: 'Windows (DX12 / Vulkan)',
    gpuBackend: 'wgpu · DirectX 12 / Vulkan',
    rhiTier: 'Tier 1 (Subgroups + MDI)',
    prereqs: 'Visual Studio Build Tools 2022 (Desktop development with C++)',
    commands: `cargo run -p lord-editor --release`,
  },
  {
    id: 'emscripten',
    label: 'Web (Emscripten + WebGPU)',
    gpuBackend: 'lord-rhi-emdawn · --use-port=emdawnwebgpu',
    rhiTier: 'Tier 2 Standard Indirect (Zero JS Rendering)',
    prereqs: 'emsdk 4.0+ activated + rustup target add wasm32-unknown-emscripten',
    commands: `cargo build -p lord-editor --target wasm32-unknown-emscripten --profile wasm-release
python3 -m http.server 8080 --directory target/wasm32-unknown-emscripten/wasm-release`,
  },
  {
    id: 'android',
    label: 'Android (Vulkan GameActivity)',
    gpuBackend: 'wgpu · Android Vulkan',
    rhiTier: 'Tier 1 / Tier 2 Auto',
    prereqs: 'Android NDK + rustup target add aarch64-linux-android + cargo-ndk',
    commands: `cargo ndk -t arm64-v8a -o ./android/app/src/main/jniLibs build -p lord-editor --release`,
  },
  {
    id: 'ios',
    label: 'iOS (Metal XCFramework)',
    gpuBackend: 'wgpu · iOS Metal staticlib',
    rhiTier: 'Tier 2 Standard Indirect',
    prereqs: 'Xcode 15+ + rustup target add aarch64-apple-ios aarch64-apple-ios-sim',
    commands: `chmod +x ios/build_ios.sh
./ios/build_ios.sh`,
  },
];

export const CRATE_SECTIONS: CrateSection[] = [
  {
    id: 'lord-core',
    crateName: 'lord-core',
    responsibility: 'Flat SoA TransformPool, generational SlotMap IDs, Scene graph, camera, lights, probes, planar water, and VertexAnimParams',
    targetSupport: 'All targets (Native · WebAssembly · Android · iOS)',
    items: [
      {
        id: 'transform-pool',
        crateName: 'lord-core',
        modulePath: 'lord_core::transform::TransformPool',
        kind: 'Struct',
        symbol: 'TransformPool',
        summary: 'Depth-bucketed Structure-of-Arrays hierarchy storing locals, worlds, and prev_worlds in tight cache-linear slices with zero pointer chasing.',
        signature: `pub struct TransformPool { /* SoA buffers */ }
impl TransformPool {
    pub fn insert(&mut self, id: EntityId, transform: Transform, parent: Option<EntityId>);
    pub fn set_local(&mut self, id: EntityId, transform: Transform);
    pub fn propagate(&mut self);
    pub fn world_slice(&self) -> &[Mat4];
    pub fn prev_world_slice(&self) -> &[Mat4];
}`,
        params: [
          { name: 'id', ty: 'EntityId', description: 'Generational key returned by Scene::spawn_entity' },
          { name: 'parent', ty: 'Option<EntityId>', description: 'Optional parent entity; depth buckets ensure parent-before-child propagation' },
          { name: 'prev_worlds', ty: 'Vec<Mat4>', description: 'Snapshotted every frame for TAA and Hi-Z SSR temporal reprojection' },
        ],
      },
      {
        id: 'vertex-anim-params',
        crateName: 'lord-core',
        modulePath: 'lord_core::scene::VertexAnimParams',
        kind: 'Struct',
        symbol: 'VertexAnimMode & VertexAnimParams',
        summary: 'Per-instance GPU vertex deformation and morph blending parameters synchronized across prepass, shadow cascades, and forward PBR.',
        signature: `pub enum VertexAnimMode { None = 0, Wave = 1, Tornado = 2, Pulse = 3, FlagFlutter = 4, MorphTarget = 5 }

pub struct VertexAnimParams {
    pub mode: VertexAnimMode,
    pub speed: f32,
    pub amplitude: f32,
    pub frequency: f32,
    pub morph_weight: f32,
    pub morph_base_vertex: i32,
}`,
        params: [
          { name: 'mode', ty: 'VertexAnimMode', description: 'Selects Wave, Tornado twist, Pulse radial, FlagFlutter cloth, or MorphTarget blend' },
          { name: 'morph_weight', ty: 'f32', description: 'Blend factor in [0.0, 1.0] between base vertex and morph_base_vertex target' },
          { name: 'morph_base_vertex', ty: 'i32', description: 'Offset in MegaGeometryPool vertex buffer (-1 when unused)' },
        ],
      },
      {
        id: 'ortho-spritesheet',
        crateName: 'lord-core',
        modulePath: 'lord_core::scene::{ProjectionMode, SpriteSheetAnim}',
        kind: 'Struct',
        symbol: 'ProjectionMode & SpriteSheetAnim',
        summary: 'Switches CameraState between Perspective and Orthographic projection for Pseudo-2D stages, paired with GPU UV sub-rect spritesheet frame stepping and optional Y-billboarding.',
        signature: `pub enum ProjectionMode { Perspective = 0, Orthographic = 1 }

pub struct SpriteSheetAnim {
    pub enabled: bool,
    pub cols: u32,
    pub rows: u32,
    pub start_frame: u32,
    pub frame_count: u32,
    pub fps: f32,
    pub flip_x: bool,
    pub billboard_y: bool,
}

impl Scene {
    pub fn attach_sprite(&mut self, entity: EntityId, mesh: MeshId, mat: MaterialId, bounds: BoundingSphere, sprite: SpriteSheetAnim);
}`,
        params: [
          { name: 'projection', ty: 'ProjectionMode', description: 'Controls CameraState::proj_matrix() (perspective FOV vs ortho_height span)' },
          { name: 'uv_rect', ty: '[f32; 4]', description: 'Uploaded per instance to GPU for alpha-cutout PrePass & ForwardPBR atlas lookup' },
        ],
        example: `camera.projection = ProjectionMode::Orthographic;
camera.ortho_height = 10.5;
scene.attach_sprite(hero, sprite_quad, mat, bounds, SpriteSheetAnim {
    enabled: true, cols: 8, rows: 4, start_frame: 0, frame_count: 8, fps: 11.0, ..Default::default()
});`,
      },
    ],
  },
  {
    id: 'lord-rhi',
    crateName: 'lord-rhi',
    responsibility: 'Backend-agnostic GPU abstraction dispatching wgpu (Vulkan/DX12/Metal) and Emscripten webgpu.h (emdawnwebgpu)',
    targetSupport: 'Native/Mobile via lord-rhi-wgpu · Web via lord-rhi-emdawn',
    items: [
      {
        id: 'rhi-device',
        crateName: 'lord-rhi',
        modulePath: 'lord_rhi::device::RhiDevice',
        kind: 'Trait',
        symbol: 'RhiDevice & RenderTier',
        summary: 'Zero-overhead RHI trait automatically probing hardware capabilities into Tier 1 Subgroup+MDI or Tier 2 Standard Indirect.',
        signature: `pub enum RenderTier { Tier1SubgroupMdi, Tier2StandardIndirect }

pub trait RhiDevice {
    fn caps(&self) -> DeviceCaps;
    fn create_buffer(&mut self, desc: &BufferDescriptor, initial: Option<&[u8]>) -> BufferHandle;
    fn create_compute_pipeline(&mut self, desc: &ComputePipelineDescriptor) -> PipelineHandle;
    fn create_render_pipeline(&mut self, desc: &RenderPipelineDescriptor) -> PipelineHandle;
}`,
        params: [
          { name: 'Tier1SubgroupMdi', ty: 'RenderTier', description: 'Uses subgroupBallot/subgroupExclusiveAdd compaction + multi_draw_indirect_count' },
          { name: 'Tier2StandardIndirect', ty: 'RenderTier', description: 'WebGPU/Metal-safe fallback using atomicAdd stream compaction + draw_indexed_indirect' },
        ],
      },
    ],
  },
  {
    id: 'lord-gltf',
    crateName: 'lord-gltf',
    responsibility: 'glTF/GLB + keyframe animation importer, 10 procedural geometry generators, morphTo projection, LOD/Meshlet builders, and blocking-volumes-v1 JSON',
    targetSupport: 'Pure Rust · Single-source across all platforms',
    items: [
      {
        id: 'procedural-factory',
        crateName: 'lord-gltf',
        modulePath: 'lord_gltf::procedural',
        kind: 'Function',
        symbol: 'Procedural Mesh Factory',
        summary: 'Generates UV/tangent-complete GeometryBuckets with automatic LOD0..LOD3 decimation chains and 64-triangle Meshlet descriptors.',
        signature: `pub fn create_pbr_sphere(radius: f32, rings: u32, sectors: u32) -> GeometryBucket;
pub fn create_box(half_extents: Vec3) -> GeometryBucket;
pub fn create_plane(half_size: f32, subdivisions: u32) -> GeometryBucket;
pub fn create_torus(major_r: f32, minor_r: f32, rings: u32, sides: u32) -> GeometryBucket;
pub fn create_torus_knot(p: u32, q: u32, scale: f32, tube_r: f32, tubular: u32, radial: u32) -> GeometryBucket;
pub fn create_cylinder(radius_top: f32, radius_bottom: f32, height: f32, sectors: u32) -> GeometryBucket;
pub fn create_cone(radius: f32, height: f32, sectors: u32) -> GeometryBucket;
pub fn create_capsule(radius: f32, half_height: f32, rings: u32, sectors: u32) -> GeometryBucket;
pub fn create_icosphere(radius: f32, subdivisions: u32) -> GeometryBucket;
pub fn create_terrain_grid(half_size: f32, subdivisions: u32, amplitude: f32, seed: f32) -> GeometryBucket;
pub fn create_sprite_quad(width: f32, height: f32) -> GeometryBucket;
pub fn create_subdivided_box(half_extents: Vec3, subdivs: u32) -> GeometryBucket;`,
        params: [
          { name: 'lod_indices', ty: '[Vec<u32>; 4]', description: 'Triangle-bucketed LOD0 (100%), LOD1 (50%), LOD2 (25%), LOD3 (12.5%)' },
          { name: 'meshlets', ty: 'Vec<Meshlet64>', description: '64-triangle culling clusters with per-meshlet bounding spheres' },
        ],
        example: `let knot = create_torus_knot(3, 5, 0.45, 0.25, 64, 16);
let mesh_id = renderer.geometry.push_geometry(&knot);`,
      },
      {
        id: 'morph-to',
        crateName: 'lord-gltf',
        modulePath: 'lord_gltf::morph',
        kind: 'Function',
        symbol: 'build_morph_to_target',
        summary: 'Projects any source GeometryBucket onto any target shape via nearest-vertex spatial matching when topologies differ, ready for GPU MegaVertexBuffer blending.',
        signature: `pub fn build_morph_to_target(source: &GeometryBucket, target: &GeometryBucket) -> Vec<PackedVertex>;
pub fn blend_morph_vertices(base: &[PackedVertex], target: &[PackedVertex], weight: f32) -> Vec<PackedVertex>;`,
        params: [
          { name: 'source', ty: '&GeometryBucket', description: 'Origin mesh uploaded with push_geometry' },
          { name: 'target', ty: '&GeometryBucket', description: 'Destination shape; matched vertex-by-vertex and uploaded with push_morph_target' },
        ],
        example: `let morphed = build_morph_to_target(&sphere, &torus_knot);
let morph_base = renderer.geometry.push_morph_target(&morphed);
inst.vertex_anim.mode = VertexAnimMode::MorphTarget;
inst.vertex_anim.morph_base_vertex = morph_base;`,
      },
      {
        id: 'glb-import',
        crateName: 'lord-gltf',
        modulePath: 'lord_gltf::loader & animation',
        kind: 'Function',
        symbol: 'load_glb_bytes & AnimationClip',
        summary: 'Decodes glTF 2.0 / .glb binaries including meshes, PBR materials, KHR_lights_punctual lights, hierarchy parents, and Translation/Rotation/Scale animation tracks.',
        signature: `pub fn load_glb_bytes(bytes: &[u8]) -> Result<SceneImport, GltfError>;
impl AnimationClip {
    pub fn sample(&self, time_sec: f32, transforms: &mut TransformPool, node_entities: &[EntityId]);
}`,
        params: [
          { name: 'animations', ty: 'Vec<AnimationClip>', description: 'Keyframe channels evaluated continuously with slerp/lerp interpolation' },
        ],
      },
      {
        id: 'blocking-volumes-v1',
        crateName: 'lord-gltf',
        modulePath: 'lord_gltf::terrain_json',
        kind: 'Struct',
        symbol: 'BlockingVolumesDocument (blocking-volumes-v1)',
        summary: 'Exact 1:1 Rust serde implementation of the-beast-block JSON export format supporting volumes[], physics metadata, coordinateSpace, and heightmap terrains[].',
        signature: `pub fn build_blocking_volumes_document(preset: TerrainPreset, height_scale: f32) -> BlockingVolumesDocument;
pub fn terrain_entry_to_geometry(terrain: &TerrainEntryJson) -> GeometryBucket;
pub fn export_blocking_volumes_json(doc: &BlockingVolumesDocument) -> Result<String, serde_json::Error>;
pub fn import_blocking_volumes_json(json: &str) -> Result<BlockingVolumesDocument, serde_json::Error>;`,
        params: [
          { name: 'format', ty: 'String', description: 'Must equal "blocking-volumes-v1"' },
          { name: 'volumes', ty: 'Vec<VolumeJson>', description: 'Placed solid/blend blocks with halfExtents, ambientColor, rotationRad (XYZ), and physics' },
          { name: 'terrains', ty: 'Vec<TerrainEntryJson>', description: 'Heightfields with rows, cols, cellSizeX/Z, heightScale, and row-major heights[]' },
        ],
      },
    ],
  },
  {
    id: 'lord-render',
    crateName: 'lord-render',
    responsibility: 'GPU-driven RenderGraph DAG, SDSM/CSM + PCSS + Contact Shadows, Hi-Z SSR + Parallax Probes + Planar Water, Clustered Forward+, Bloom + AgX',
    targetSupport: 'WGSL shaders compiled identically across Native, Mobile & Emscripten WebGPU',
    items: [
      {
        id: 'lord-renderer',
        crateName: 'lord-render',
        modulePath: 'lord_render::renderer::LordRenderer',
        kind: 'Pass',
        symbol: 'LordRenderer & RenderSettings',
        summary: 'Single-bind MegaGeometryPool renderer executing 8 coordinated GPU passes per frame.',
        signature: `pub struct RenderSettings {
    pub enable_hiz_occlusion: bool,
    pub enable_ssr: bool,
    pub enable_contact_shadows: bool,
    pub enable_planar_water: bool,
    pub enable_bloom: bool,
    pub pcss_softness: f32,
    pub bloom_strength: f32,
    pub exposure: f32,
    pub cull_mode: CullModeKind, // LodBuckets | Meshlet64
}`,
        params: [
          { name: 'GPUCullAndLOD', ty: 'Compute', description: 'Frustum + Hi-Z occlusion culling + LOD0..LOD3 selection + Subgroup/Atomic compaction' },
          { name: 'SdsmAndCsmShadows', ty: 'Compute + Render', description: 'Depth min/max reduction + 4 texel-snapped cascades with 2-stage PCSS' },
          { name: 'HiZStochasticSSR', ty: 'Compute', description: 'Hierarchical-Z raymarch + parallax-corrected box probes + temporal reprojection' },
          { name: 'PlanarWater', ty: 'Render', description: 'Fresnel planar reflection pass with Gerstner normal ripple distortion' },
        ],
      },
      {
        id: 'live-mesh-streaming',
        crateName: 'lord-render',
        modulePath: 'lord_render::{MegaGeometryPool, LordRenderer}',
        kind: 'Function',
        symbol: 'update_mesh_vertices & upload_sprite_atlas',
        summary: 'Streams CPU-simulated softbody/cloth vertices directly into MegaVertexBuffer with partial GPU writes and uploads RGBA8 sprite-sheet atlases for alpha-cutout PrePass + ForwardPBR.',
        signature: `impl MegaGeometryPool {
    pub fn update_mesh_vertices(&mut self, rhi: &mut dyn RhiDevice, mesh: MeshId, new_vertices: &[PackedVertex]);
}
impl LordRenderer {
    pub fn upload_sprite_atlas(&mut self, rhi: &mut dyn RhiDevice, width: u32, height: u32, rgba: &[u8]);
}`,
        params: [
          { name: 'new_vertices', ty: '&[PackedVertex]', description: 'Updated world-space positions & smooth normals streamed per frame for softbody meshes' },
          { name: 'rgba', ty: '&[u8]', description: 'Custom RGBA8 spritesheet pixels (defaults to procedural 8x4 hero/coin/slime/tile atlas)' },
        ],
      },
    ],
  },
  {
    id: 'lord-graph',
    crateName: 'lord-graph',
    responsibility: 'Unified node canvas engine with editable per-input-pin PinDefault values, naga-validated WGSL ShaderGraph, and Visual Script register bytecode VM',
    targetSupport: 'Pure Rust · Interactive in lord-editor or headless simulation',
    items: [
      {
        id: 'pin-default',
        crateName: 'lord-graph',
        modulePath: 'lord_graph::node::PinDef',
        kind: 'Struct',
        symbol: 'PinDef & PinDefault',
        summary: 'Every non-Exec input pin holds a typed default value edited directly inside the node UI and emitted automatically when no edge is wired.',
        signature: `pub enum PinDefault {
    None,
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Bool(bool),
    String(String),
}`,
        params: [
          { name: 'ShaderGraph resolution', ty: 'WGSL literal', description: 'Unconnected pins emit e.g. vec3<f32>(0.08, 0.22, 0.42) or 0.22 directly into WGSL' },
          { name: 'ScriptCompiler resolution', ty: 'OpCode::LoadConst', description: 'Unconnected pins allocate a register loaded with the edited PinDefault value' },
        ],
      },
      {
        id: 'engine-script-host',
        crateName: 'lord-graph',
        modulePath: 'lord_graph::script_vm::EngineScriptHost',
        kind: 'Trait',
        symbol: 'EngineScriptHost & ScriptVm',
        summary: 'Register-based VM executing OnStart, OnTick, OnCollision, and OnNetEvent graphs including Branch (JumpIfFalse) control flow.',
        signature: `pub trait EngineScriptHost {
    fn get_scene_object(&self, name: &str) -> (usize, bool);
    fn get_position(&self, slot: usize) -> Vec3;
    fn get_rotation_euler(&self, slot: usize) -> (Vec3, Vec3);
    fn get_scale(&self, slot: usize) -> Vec3;
    fn add_mesh(&mut self, name: &str, source: &str, pos: Vec3, rot_deg: Vec3, scale: Vec3, color: Vec3, metallic: f32, roughness: f32) -> usize;
    fn add_glb(&mut self, asset_path: &str, name: &str, pos: Vec3, rot_deg: Vec3, scale: Vec3) -> usize;
    fn add_json_terrain(&mut self, asset_path: &str, pos: Vec3, convex_hull_collider: bool) -> usize;
    fn set_position(&mut self, slot: usize, pos: Vec3);
    fn translate_entity(&mut self, slot: usize, delta: Vec3);
    fn rotate_entity(&mut self, slot: usize, axis: Vec3, angle_rad: f32);
    fn set_rotation_euler(&mut self, slot: usize, deg: Vec3);
    fn rotate_euler(&mut self, slot: usize, delta_deg: Vec3);
    fn look_at(&mut self, slot: usize, target: Vec3);
    fn set_scale(&mut self, slot: usize, scale: Vec3);
    fn scale_entity(&mut self, slot: usize, factor: Vec3);
    fn add_scale(&mut self, slot: usize, delta: Vec3);
    fn set_vertex_anim(&mut self, slot: usize, mode: u32, speed: f32, amp: f32, freq: f32);
    fn apply_impulse(&mut self, slot: usize, impulse: Vec3);
    fn add_convex_hull_collider(&mut self, slot: usize, motion: u32, mass: f32, restitution: f32);
}`,
        params: [
          { name: 'AssetRegistry', ty: 'assets/', description: 'Scans .glb/.gltf/.json in assets/ (desktop disk, Emscripten --preload-file, and bundled fallbacks)' },
          { name: 'register_count', ty: 'usize', description: 'Allocated dynamically across scene getters, spawn slot outputs, and exec chains' },
        ],
      },
    ],
  },
  {
    id: 'lord-physics-net',
    crateName: 'lord-physics · lord-net · lord-signaling',
    responsibility: 'Jolt Physics C++ bridge with deterministic fallback, plus axum WebSocket WebRTC signaling server & DataChannel RPC transport',
    targetSupport: 'Desktop · Android NDK · iOS Metal · Emscripten WASM',
    items: [
      {
        id: 'physics-world',
        crateName: 'lord-physics',
        modulePath: 'lord_physics::world::PhysicsWorld',
        kind: 'Struct',
        symbol: 'PhysicsWorld',
        summary: 'Fused Jolt C++ world (compiled via build.rs when JOLT_PHYSICS_DIR is set) with an automatic deterministic rigid-body fallback.',
        signature: `pub struct PhysicsWorld { /* ... */ }
impl PhysicsWorld {
    pub fn new(gravity: Vec3) -> Self;
    pub fn add_body(&mut self, entity: EntityId, transform: Transform, desc: BodyDesc) -> u32;
    pub fn apply_impulse(&mut self, entity: EntityId, impulse: Vec3);
    pub fn step_and_sync(&mut self, dt: f32, transforms: &mut TransformPool) -> Vec<CollisionEvent>;
}`,
        params: [
          { name: 'jolt-cpp', ty: 'Cargo feature', description: 'Enables extern "C" linkage against JoltPhysics/libJolt.a' },
        ],
      },
      {
        id: 'softbody-xpbd',
        crateName: 'lord-physics',
        modulePath: 'lord_physics::softbody::SoftBodyMesh',
        kind: 'Struct',
        symbol: 'SoftBodyMesh (XPBD Solver)',
        summary: 'Extended Position Based Dynamics softbody & cloth solver welding mesh seams into particles, solving structural/bending/volumetric constraints, obstacle collisions, and smooth normal recomputation.',
        signature: `pub enum SoftBodyKind { VolumetricGel, Cloth }

impl SoftBodyMesh {
    pub fn from_indexed_mesh(positions: &[[f32; 3]], indices: &[u32], world_offset: Vec3, kind: SoftBodyKind, compliance: f32) -> Self;
    pub fn pin_top_corners(&mut self, x_span_ratio: f32);
    pub fn set_compliance(&mut self, structural_compliance: f32);
    pub fn apply_poke_impulse(&mut self, origin: Vec3, radius: f32, impulse: Vec3);
    pub fn step(&mut self, dt: f32, gravity: Vec3);
    pub fn write_to_mesh(&self, write_vertex: impl FnMut(usize, [f32; 3], [f32; 3]));
}`,
        params: [
          { name: 'compliance', ty: 'f32', description: 'Inverse stiffness (lower = stiffer cloth/gel; higher = extra squishy)' },
          { name: 'obstacles', ty: 'Vec<SphereObstacle>', description: 'Analytic sphere colliders pushing soft vertices smoothly around obstacles' },
        ],
      },
      {
        id: 'net-transport',
        crateName: 'lord-net',
        modulePath: 'lord_net::transport::NetTransport',
        kind: 'Trait',
        symbol: 'NetTransport & ReplicationPacket',
        summary: 'WebRTC peer replication trait routing TransformSnapshot and ApplyImpulseRpc over DataChannels coordinated by lord-signaling.',
        signature: `pub enum ReplicationPacket {
    TransformSnapshot { entity_slot: u32, pos: [f32; 3], rot: [f32; 4] },
    ApplyImpulseRpc { entity_slot: u32, impulse: [f32; 3] },
}`,
        params: [
          { name: 'lord-signaling', ty: 'ws://0.0.0.0:9090/ws', description: 'Axum room relay handling Join, Offer, Answer, and IceCandidate signaling' },
        ],
      },
    ],
  },
  {
    id: 'examples-suite',
    crateName: 'examples/',
    responsibility: 'Nine progressive single-source demos runnable natively or via wasm32-unknown-emscripten',
    targetSupport: 'cargo run -p lord-editor --example <name>',
    items: [
      {
        id: 'all-examples',
        crateName: 'examples/',
        modulePath: 'examples/01..09',
        kind: 'Example',
        symbol: 'Progressive Demo Suite (01–09)',
        summary: 'Covers everything from drawing a minimal PBR cube to GPU morphTo shapes, vertex animations, .glb clips, ragdoll & XPBD softbody physics, first-person exploration, orthographic pseudo-2D spritesheets, and multiplayer visual scripts.',
        signature: `cargo run -p lord-editor --example 01_draw_cube
cargo run -p lord-editor --example 02_procedural_factory_morph
cargo run -p lord-editor --example 03_vertex_anim_sets
cargo run -p lord-editor --example 04_glb_animations
cargo run -p lord-editor --example 05_ragdoll_physics
cargo run -p lord-editor --example 06_visual_script_multiplayer
cargo run -p lord-editor --example 07_first_person_controller
cargo run -p lord-editor --example 08_pseudo2d_spritesheet
cargo run -p lord-editor --example 09_softbody_physics`,
        params: [
          { name: '01_draw_cube', ty: 'Basic', description: 'Spinning hammered copper PBR cube with CSM+PCSS shadows' },
          { name: '02_procedural_factory_morph', ty: 'Geometry', description: 'TorusKnot, Capsule, Icosphere, Terrain + GPU morphTo Sphere->Knot' },
          { name: '03_vertex_anim_sets', ty: 'Shaders', description: 'Wave, Tornado, Pulse & FlagFlutter vertex animations with live shadows' },
          { name: '04_glb_animations', ty: 'Assets', description: 'Loads any .glb clip via CLI arg or runs articulated hierarchical robot rig' },
          { name: '05_ragdoll_physics', ty: 'Physics', description: '7-body articulated ragdoll with capsule limbs and impulse launcher' },
          { name: '06_visual_script_multiplayer', ty: 'Scripting', description: 'OnStart AddMesh + AddGlb(assets/models/pyramid.glb), GetSceneObject, RotateEuler, VertexAnim & WebRTC RPC' },
          { name: '07_first_person_controller', ty: 'FPS', description: 'WASD + Jump walkable platform arena with mouse-look, player spotlight torch, crosshair & crate impulses' },
          { name: '08_pseudo2d_spritesheet', ty: 'Ortho 2D', description: 'ProjectionMode::Orthographic + 8x4 animated Hero/Coin/Slime spritesheets + parallax bricks & 3D shadows' },
          { name: '09_softbody_physics', ty: 'SoftBody', description: 'XPBD Gel Cube, Gel Sphere over rigid pedestal & wind-blown Cloth Banner streaming live to MegaGeometryPool' },
        ],
      },
    ],
  },
];

export const NODE_CATALOG: NodeCatalogEntry[] = [
  // Visual Script Events & Constants
  { graph: 'VisualScript', category: 'Event', kind: 'Event(OnStart)', title: 'Event: OnStart', inputs: [], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Event', kind: 'Event(OnTick)', title: 'Event: OnTick', inputs: [], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Event', kind: 'Event(OnCollision)', title: 'Event: OnCollision', inputs: [], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Event', kind: 'Event(OnNetEvent)', title: 'Event: OnNetEvent', inputs: [], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Scene & Assets', kind: 'GetSceneObject', title: 'Get Scene Object', inputs: [{ name: 'name', ty: 'String', defaultVal: '"HeroSphere"' }], outputs: [{ name: 'slot', ty: 'Float' }, { name: 'found', ty: 'Bool' }] },
  { graph: 'VisualScript', category: 'Scene & Assets', kind: 'GetPosition / GetRotation / GetScale', title: 'Get Entity Transform', inputs: [{ name: 'slot', ty: 'Float', defaultVal: '0' }], outputs: [{ name: 'pos / deg / scale', ty: 'Vec3' }] },
  { graph: 'VisualScript', category: 'Scene & Assets', kind: 'GetEntityCount / GetCameraPos / GetSunIntensity', title: 'Scene & Camera Getters', inputs: [], outputs: [{ name: 'count / pos / val', ty: 'Float/Vec3' }] },
  { graph: 'VisualScript', category: 'Scene & Assets', kind: 'AddMesh', title: 'Add Mesh / Asset', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'name', ty: 'String', defaultVal: '"ScriptMesh"' }, { name: 'source', ty: 'String', defaultVal: '"torus_knot" | assets path' }, { name: 'pos', ty: 'Vec3', defaultVal: '[0, 2.5, 0]' }, { name: 'rot_deg', ty: 'Vec3', defaultVal: '[0, 0, 0]' }, { name: 'scale', ty: 'Vec3', defaultVal: '[1, 1, 1]' }, { name: 'color', ty: 'Vec3', defaultVal: '[0.25, 0.82, 0.96]' }], outputs: [{ name: 'exec', ty: 'Exec' }, { name: 'slot', ty: 'Float' }] },
  { graph: 'VisualScript', category: 'Scene & Assets', kind: 'AddGlb', title: 'Add GLB (assets/)', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'asset_path', ty: 'String', defaultVal: '"models/pyramid.glb"' }, { name: 'name', ty: 'String', defaultVal: '"GlbAsset"' }, { name: 'pos', ty: 'Vec3', defaultVal: '[3, 0.5, 0]' }, { name: 'rot_deg', ty: 'Vec3', defaultVal: '[0, 0, 0]' }, { name: 'scale', ty: 'Vec3', defaultVal: '[1, 1, 1]' }], outputs: [{ name: 'exec', ty: 'Exec' }, { name: 'slot', ty: 'Float' }] },
  { graph: 'VisualScript', category: 'Scene & Assets', kind: 'AddJsonTerrain', title: 'Add Terrain JSON (assets/)', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'asset_path', ty: 'String', defaultVal: '"terrains/rolling_hills.json"' }, { name: 'pos', ty: 'Vec3', defaultVal: '[0, 0, 0]' }, { name: 'collider', ty: 'Bool', defaultVal: 'true' }], outputs: [{ name: 'exec', ty: 'Exec' }, { name: 'slot', ty: 'Float' }] },
  { graph: 'VisualScript', category: 'Scene & Assets', kind: 'AddVolumetricLight / AddReflectionProbe', title: 'Spawn Light & Probe', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'pos', ty: 'Vec3', defaultVal: '[0, 6, 4]' }, { name: 'intensity', ty: 'Float', defaultVal: '6.0' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Scene & Assets', kind: 'DespawnEntity', title: 'Despawn Entity', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'slot', ty: 'Float', defaultVal: '0' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Math', kind: 'Add / Sub / Mul / Div', title: 'Arithmetic Ops', inputs: [{ name: 'a', ty: 'Float', defaultVal: '1.0' }, { name: 'b', ty: 'Float', defaultVal: '1.0' }], outputs: [{ name: 'out', ty: 'Float' }] },
  { graph: 'VisualScript', category: 'Math', kind: 'Clamp / Lerp', title: 'Clamp & Lerp', inputs: [{ name: 'a/x', ty: 'Float', defaultVal: '0.5' }, { name: 'b/min', ty: 'Float', defaultVal: '0.0' }, { name: 't/max', ty: 'Float', defaultVal: '1.0' }], outputs: [{ name: 'out', ty: 'Float' }] },
  { graph: 'VisualScript', category: 'Vector', kind: 'ComposeVec3', title: 'Make Vec3', inputs: [{ name: 'x', ty: 'Float', defaultVal: '0.0' }, { name: 'y', ty: 'Float', defaultVal: '1.0' }, { name: 'z', ty: 'Float', defaultVal: '0.0' }], outputs: [{ name: 'vec', ty: 'Vec3' }] },
  { graph: 'VisualScript', category: 'Vector', kind: 'SplitVec3', title: 'Break Vec3', inputs: [{ name: 'vec', ty: 'Vec3', defaultVal: '[0, 0, 0]' }], outputs: [{ name: 'x', ty: 'Float' }, { name: 'y', ty: 'Float' }, { name: 'z', ty: 'Float' }] },
  { graph: 'VisualScript', category: 'Flow', kind: 'Branch', title: 'Branch (If)', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'cond', ty: 'Bool', defaultVal: 'true' }], outputs: [{ name: 'true', ty: 'Exec' }, { name: 'false', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Transform', kind: 'SetPosition / TranslateEntity', title: 'Position & Translate', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'slot', ty: 'Float', defaultVal: '0' }, { name: 'pos/delta', ty: 'Vec3', defaultVal: '[0, 2, 0]' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Transform', kind: 'RotateEntity / SetRotationEuler / RotateEuler / LookAt', title: 'Rotation Operations (Axis · Euler Deg · LookAt)', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'slot', ty: 'Float', defaultVal: '0' }, { name: 'euler_deg/target', ty: 'Vec3', defaultVal: '[0, 45, 0]' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Transform', kind: 'SetScale / ScaleEntity / AddScale', title: 'Scale Operations (Set · Multiply · Add)', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'slot', ty: 'Float', defaultVal: '0' }, { name: 'scale/factor', ty: 'Vec3', defaultVal: '[1, 1, 1]' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'VertexAnim', kind: 'SetVertexAnim', title: 'Set Vertex Anim', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'slot', ty: 'Float', defaultVal: '0' }, { name: 'mode(0..5)', ty: 'Float', defaultVal: '1' }, { name: 'speed', ty: 'Float', defaultVal: '2.5' }, { name: 'amp', ty: 'Float', defaultVal: '0.25' }, { name: 'freq', ty: 'Float', defaultVal: '2.2' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'VertexAnim', kind: 'SetMorphWeight', title: 'Set Morph Weight', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'slot', ty: 'Float', defaultVal: '0' }, { name: 'weight', ty: 'Float', defaultVal: '0.5' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Physics', kind: 'ApplyImpulse / AddConvexHullCollider', title: 'Jolt Impulse & Hull Collider', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'slot', ty: 'Float', defaultVal: '0' }, { name: 'impulse / mass', ty: 'Vec3/Float', defaultVal: '[0, 8, 0] / 4.0' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Render', kind: 'AddHZB / AddSSR / AddBloom / AddPlanarWater / SetCullMode', title: 'Render Passes & Cull Mode', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'enabled / meshlet64', ty: 'Bool', defaultVal: 'true' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Render', kind: 'SetLightIntensity / SetPcssSoftness', title: 'Sun Intensity & PCSS Softness', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'val', ty: 'Float', defaultVal: '4.5 / 1.5' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Render', kind: 'SetBloomStrength / SetExposure / SetCameraFov', title: 'Post-FX & Camera FOV', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'val', ty: 'Float', defaultVal: '0.45 / 1.15 / 60' }], outputs: [{ name: 'exec', ty: 'Exec' }] },
  { graph: 'VisualScript', category: 'Multiplayer', kind: 'SendImpulseRpc', title: 'Net Send Impulse', inputs: [{ name: 'exec', ty: 'Exec', defaultVal: '-' }, { name: 'slot', ty: 'Float', defaultVal: '0' }, { name: 'impulse', ty: 'Vec3', defaultVal: '[0, 9, 0]' }], outputs: [{ name: 'exec', ty: 'Exec' }] },

  // Shader Nodes (WGSL)
  { graph: 'ShaderGraph', category: 'Input', kind: 'WorldPos / WorldNormal / ViewDir / Time', title: 'Surface Geometry & Time', inputs: [], outputs: [{ name: 'vec3 / f32', ty: 'Vec3/Float' }] },
  { graph: 'ShaderGraph', category: 'Lighting', kind: 'Fresnel', title: 'Fresnel Rim', inputs: [{ name: 'power', ty: 'Float', defaultVal: '4.0' }], outputs: [{ name: 'rim', ty: 'Float' }] },
  { graph: 'ShaderGraph', category: 'Pattern', kind: 'TriplanarWave', title: 'Triplanar Wave', inputs: [{ name: 'pos', ty: 'Vec3', defaultVal: '[0, 0, 0]' }, { name: 'time', ty: 'Float', defaultVal: '0.0' }, { name: 'scale', ty: 'Float', defaultVal: '2.2' }], outputs: [{ name: 'factor', ty: 'Float' }] },
  { graph: 'ShaderGraph', category: 'Pattern', kind: 'VoronoiNoise', title: 'Procedural Cellular', inputs: [{ name: 'pos', ty: 'Vec3', defaultVal: '[0, 0, 0]' }, { name: 'scale', ty: 'Float', defaultVal: '4.0' }], outputs: [{ name: 'cell', ty: 'Float' }] },
  { graph: 'ShaderGraph', category: 'Blend', kind: 'Mix', title: 'Mix Color', inputs: [{ name: 'a', ty: 'Vec3', defaultVal: '[0.08, 0.22, 0.42]' }, { name: 'b', ty: 'Vec3', defaultVal: '[0.12, 0.85, 0.95]' }, { name: 't', ty: 'Float', defaultVal: '0.5' }], outputs: [{ name: 'out', ty: 'Vec3' }] },
  { graph: 'ShaderGraph', category: 'Output', kind: 'PbrOutput', title: 'PBR Surface Output', inputs: [{ name: 'albedo', ty: 'Vec3', defaultVal: '[0.8, 0.8, 0.8]' }, { name: 'roughness', ty: 'Float', defaultVal: '0.22' }, { name: 'emissive', ty: 'Float', defaultVal: '0.15' }], outputs: [] },
];
