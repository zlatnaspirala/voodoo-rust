use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    OnStart,
    OnTick,
    OnCollision,
    OnNetEvent,
    OnRayHit,
    OnHover,
    LoadedInScene,
    OnUiClick,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Value {
    Float(f32),
    Vec2(Vec2),
    Vec3(Vec3),
    Vec4(Vec4),
    Bool(bool),
    Str(String),
}

impl Default for Value {
    fn default() -> Self {
        Self::Float(0.0)
    }
}

impl Value {
    pub fn as_f32(&self) -> f32 {
        match self {
            Value::Float(v) => *v,
            Value::Vec2(v) => v.x,
            Value::Vec3(v) => v.x,
            Value::Vec4(v) => v.x,
            Value::Bool(b) => if *b { 1.0 } else { 0.0 },
            Value::Str(s) => s.parse::<f32>().unwrap_or(0.0),
        }
    }

    pub fn as_usize(&self) -> usize {
        self.as_f32().max(0.0).round() as usize
    }

    pub fn as_vec2(&self) -> Vec2 {
        match self {
            Value::Vec2(v) => *v,
            Value::Vec3(v) => v.truncate(),
            Value::Vec4(v) => v.truncate().truncate(),
            Value::Float(v) => Vec2::splat(*v),
            _ => Vec2::ZERO,
        }
    }

    pub fn as_vec3(&self) -> Vec3 {
        match self {
            Value::Vec3(v) => *v,
            Value::Vec2(v) => Vec3::new(v.x, v.y, 0.0),
            Value::Vec4(v) => v.truncate(),
            Value::Float(v) => Vec3::splat(*v),
            Value::Bool(b) => Vec3::splat(if *b { 1.0 } else { 0.0 }),
            Value::Str(_) => Vec3::ZERO,
        }
    }

    pub fn as_vec4(&self) -> Vec4 {
        match self {
            Value::Vec4(v) => *v,
            Value::Vec3(v) => v.extend(1.0),
            Value::Vec2(v) => Vec4::new(v.x, v.y, 0.0, 1.0),
            Value::Float(v) => Vec4::splat(*v),
            _ => Vec4::ZERO,
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Float(v) => *v > 0.5,
            Value::Vec2(v) => v.length_squared() > 0.001,
            Value::Vec3(v) => v.length_squared() > 0.001,
            Value::Vec4(v) => v.length_squared() > 0.001,
            Value::Str(s) => !s.is_empty(),
        }
    }

    pub fn as_str(&self) -> String {
        match self {
            Value::Str(s) => s.clone(),
            Value::Float(v) => format!("{v:.3}"),
            Value::Vec2(v) => format!("({:.2}, {:.2})", v.x, v.y),
            Value::Vec3(v) => format!("({:.2}, {:.2}, {:.2})", v.x, v.y, v.z),
            Value::Vec4(v) => format!("({:.2}, {:.2}, {:.2}, {:.2})", v.x, v.y, v.z, v.w),
            Value::Bool(b) => b.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OpCode {
    LoadConst { dst: u16, val: Value },
    LoadTime { dst: u16 },
    LoadDeltaTime { dst: u16 },

    // Scene Object & Transform Getters
    GetSceneObject {
        dst_slot: u16,
        dst_found: u16,
        name_reg: u16,
    },
    GetPosition { dst: u16, slot_reg: u16 },
    GetRotationEuler {
        dst_deg: u16,
        dst_rad: u16,
        slot_reg: u16,
    },
    GetScale { dst: u16, slot_reg: u16 },
    GetCameraPosition { dst: u16 },
    GetSunIntensity { dst: u16 },
    GetPointerHit {
        dst_entity: u16,
        dst_position: u16,
        dst_distance: u16,
        dst_is_enter: u16,
    },
    GetEntityCount { dst: u16 },

    // Scalar & polymorphic math
    Add { dst: u16, a: u16, b: u16 },
    Sub { dst: u16, a: u16, b: u16 },
    Mul { dst: u16, a: u16, b: u16 },
    Div { dst: u16, a: u16, b: u16 },
    Sin { dst: u16, src: u16 },
    Cos { dst: u16, src: u16 },
    Abs { dst: u16, src: u16 },
    Min { dst: u16, a: u16, b: u16 },
    Max { dst: u16, a: u16, b: u16 },
    Clamp { dst: u16, x: u16, min: u16, max: u16 },
    Lerp { dst: u16, a: u16, b: u16, t: u16 },

    // Vector math
    ComposeVec3 { dst: u16, x: u16, y: u16, z: u16 },
    SplitVec3 {
        dst_x: u16,
        dst_y: u16,
        dst_z: u16,
        src: u16,
    },
    Dot { dst: u16, a: u16, b: u16 },
    Cross { dst: u16, a: u16, b: u16 },
    Normalize { dst: u16, src: u16 },
    Length { dst: u16, src: u16 },
    Distance { dst: u16, a: u16, b: u16 },

    // Logic & branching
    CmpGt { dst: u16, a: u16, b: u16 },
    CmpLt { dst: u16, a: u16, b: u16 },
    CmpEq { dst: u16, a: u16, b: u16 },
    And { dst: u16, a: u16, b: u16 },
    Or { dst: u16, a: u16, b: u16 },
    Not { dst: u16, src: u16 },
    JumpIfFalse { cond: u16, target_ip: usize },
    Jump { target_ip: usize },

    // Scene & Transform actions (Position, Rotation, Scale)
    SetPosition { slot_reg: u16, pos_reg: u16 },
    TranslateEntity { slot_reg: u16, delta_reg: u16 },
    RotateEntity {
        slot_reg: u16,
        axis_reg: u16,
        angle_reg: u16,
    },
    SetRotationEuler { slot_reg: u16, deg_reg: u16 },
    RotateEuler { slot_reg: u16, delta_deg_reg: u16 },
    LookAt { slot_reg: u16, target_reg: u16 },
    SetScale { slot_reg: u16, scale_reg: u16 },
    ScaleEntity { slot_reg: u16, factor_reg: u16 },
    AddScale { slot_reg: u16, delta_reg: u16 },
    DespawnEntity { slot_reg: u16 },

    // Asset Folder, Procedural Mesh, Terrain & Probe Spawning
    AddMesh {
        dst_slot: u16,
        name_reg: u16,
        source_reg: u16,
        pos_reg: u16,
        rot_deg_reg: u16,
        scale_reg: u16,
        color_reg: u16,
        metallic_reg: u16,
        roughness_reg: u16,
    },
    AddGlb {
        dst_slot: u16,
        path_reg: u16,
        name_reg: u16,
        pos_reg: u16,
        rot_deg_reg: u16,
        scale_reg: u16,
    },
    AddPlySplat {
        dst_slot: u16,
        path_reg: u16,
        name_reg: u16,
        pos_reg: u16,
        rot_deg_reg: u16,
        scale_reg: u16,
        splat_scale_reg: u16,
    },
    SetSplatScale {
        slot_reg: u16,
        splat_scale_reg: u16,
        opacity_scale_reg: u16,
    },
    AddJsonTerrain {
        dst_slot: u16,
        path_reg: u16,
        pos_reg: u16,
        convex_hull_reg: u16,
    },
    AddVolumetricLight {
        kind_reg: u16,
        pos_reg: u16,
        dir_reg: u16,
        color_reg: u16,
        intensity_reg: u16,
        range_reg: u16,
        scatter_reg: u16,
        shadows_reg: u16,
    },
    AddReflectionProbe {
        pos_reg: u16,
        extents_reg: u16,
        intensity_reg: u16,
        parallax_reg: u16,
    },

    // Vertex Animation Sets & MorphTo blending
    SetVertexAnim {
        slot_reg: u16,
        mode_reg: u16,
        speed_reg: u16,
        amp_reg: u16,
        freq_reg: u16,
    },
    SetMorphWeight { slot_reg: u16, weight_reg: u16 },

    // Jolt Physics actions
    ApplyImpulse { slot_reg: u16, impulse_reg: u16 },
    AddConvexHullCollider {
        slot_reg: u16,
        motion_reg: u16,
        mass_reg: u16,
        restitution_reg: u16,
    },
    PhysicsSwitchToKinematic { slot_reg: u16 },
    PhysicsSwitchToRigidbody { slot_reg: u16 },
    PhysicsSwitchToStatic { slot_reg: u16 },
    PhysicsMoveKinematic {
        slot_reg: u16,
        pos_reg: u16,
        euler_deg_reg: u16,
    },
    PhysicsGetMotion {
        dst_motion: u16,
        dst_is_kinematic: u16,
        dst_is_rigidbody: u16,
        slot_reg: u16,
    },

    // Core Non-Physics Custom AABB Collision (KinematicCustomSystem)
    AddKinematicBox {
        slot_reg: u16,
        role_reg: u16,
        half_extents_reg: u16,
    },
    KinematicMoveAndSlide {
        dst_grounded: u16,
        dst_hit_wall: u16,
        slot_reg: u16,
        delta_reg: u16,
    },
    KinematicRaycast {
        dst_hit: u16,
        dst_dist: u16,
        dst_point: u16,
        origin_reg: u16,
        dir_reg: u16,
        max_dist_reg: u16,
    },
    KinematicOverlapCheck {
        dst_hit: u16,
        dst_count: u16,
        center_reg: u16,
        half_extents_reg: u16,
        mask_reg: u16,
    },

    // Material, MorphTo & Ortho 2D SpriteSheet
    SetMaterial {
        slot_reg: u16,
        color_reg: u16,
        alpha_reg: u16,
        metallic_reg: u16,
        roughness_reg: u16,
        emissive_reg: u16,
    },
    AttachMorphTarget {
        slot_reg: u16,
        target_shape_reg: u16,
    },
    SetCameraMode {
        mode_reg: u16,
        ortho_height_reg: u16,
    },
    SwitchController { controller_reg: u16 },
    SetSpriteAnim {
        slot_reg: u16,
        enabled_reg: u16,
        cols_reg: u16,
        rows_reg: u16,
        start_frame_reg: u16,
        frame_count_reg: u16,
        fps_reg: u16,
        flip_x_reg: u16,
        billboard_y_reg: u16,
    },
    SetTexture {
        slot_reg: u16,
        path_reg: u16,
        cols_reg: u16,
        rows_reg: u16,
    },
    LoadBvhAnim {
        dst_duration: u16,
        slot_reg: u16,
        path_reg: u16,
        speed_reg: u16,
        looping_reg: u16,
    },

    // Render Feature Passes, Lighting, Shadows, Water & PostFX
    AddHZB { enabled_reg: u16 },
    AddBloom { enabled_reg: u16, strength_reg: u16 },
    AddSSR { enabled_reg: u16 },
    AddContactShadows { enabled_reg: u16 },
    AddPlanarWater {
        enabled_reg: u16,
        height_reg: u16,
        speed_reg: u16,
    },
    SetCullMode { meshlet64_reg: u16 },
    SetLightIntensity { intensity_reg: u16 },
    SetPcssSoftness { softness_reg: u16 },
    SetWaterHeight { height_reg: u16 },
    SetWaterWaveSpeed { speed_reg: u16 },
    SetBloomStrength { strength_reg: u16 },
    SetExposure { exposure_reg: u16 },
    SetPostProcessing { enabled_reg: u16 },
    AddFXAA { enabled_reg: u16 },
    AddMotionBlur { enabled_reg: u16, strength_reg: u16 },
    SetMotionBlurStrength { strength_reg: u16 },
    ConfigurePostProcessing {
        enabled_reg: u16,
        bloom_reg: u16,
        fxaa_reg: u16,
        motion_blur_reg: u16,
    },

    // Camera, Granular Multiplayer WebRTC Sync/Emit & Debug
    SetCameraFov { fov_deg_reg: u16 },
    SendImpulseRpc { slot_reg: u16, impulse_reg: u16 },
    NetConnect { url_reg: u16, room_reg: u16 },
    FetchUrl {
        method_reg: u16,
        url_reg: u16,
        body_reg: u16,
        content_type_reg: u16,
    },
    GetHttpResponse {
        dst_status: u16,
        dst_body: u16,
        dst_success: u16,
        dst_completed: u16,
    },
    NetGetPeers { dst_peers: u16, dst_connected: u16 },
    NetActivateFullPosRot {
        slot_reg: u16,
        enabled_reg: u16,
        rate_hz_reg: u16,
    },
    NetSetEntitySync {
        slot_reg: u16,
        pos_reg: u16,
        rot_reg: u16,
        scale_reg: u16,
        anim_reg: u16,
        sprite_reg: u16,
        material_reg: u16,
        rate_hz_reg: u16,
    },
    NetEmitPosition { slot_reg: u16, pos_reg: u16 },
    NetEmitRotation { slot_reg: u16, euler_deg_reg: u16 },
    NetEmitScale { slot_reg: u16, scale_reg: u16 },
    NetEmitTransform {
        slot_reg: u16,
        pos_reg: u16,
        euler_deg_reg: u16,
    },
    NetEmitVertexAnim {
        slot_reg: u16,
        mode_reg: u16,
        speed_reg: u16,
        amp_reg: u16,
        freq_reg: u16,
        morph_weight_reg: u16,
    },
    NetEmitSpriteAnim {
        slot_reg: u16,
        enabled_reg: u16,
        start_frame_reg: u16,
        frame_count_reg: u16,
        fps_reg: u16,
        flip_x_reg: u16,
    },
    NetEmitMaterial {
        slot_reg: u16,
        color_reg: u16,
        alpha_reg: u16,
        metallic_reg: u16,
        roughness_reg: u16,
        emissive_reg: u16,
    },
    PrintLog { msg_reg: u16, val_reg: u16 },

    // String, scalar, boolean and vector conversions
    StringEqual { dst: u16, a: u16, b: u16 },
    StringStartsWith { dst: u16, text: u16, prefix: u16 },
    StringReplace { dst: u16, text: u16, find: u16, replacement: u16 },
    StringToNumber { dst: u16, success: u16, src: u16 },
    NumberToString { dst: u16, src: u16, decimals: u16 },
    StringToBool { dst: u16, success: u16, src: u16 },
    BoolToString { dst: u16, src: u16 },
    NumberToBool { dst: u16, src: u16 },
    BoolToNumber { dst: u16, src: u16 },
    StringToVec2 { dst: u16, success: u16, src: u16 },
    StringToVec3 { dst: u16, success: u16, src: u16 },
    StringToVec4 { dst: u16, success: u16, src: u16 },
    Vec2ToString { dst: u16, src: u16 },
    Vec3ToString { dst: u16, src: u16 },
    Vec4ToString { dst: u16, src: u16 },

    // App & Game UI Operations
    GetLastUiEvent { dst_name: u16, dst_checked: u16 },
    GetLastUiEventEx {
        dst_name: u16,
        dst_checked: u16,
        dst_value: u16,
        dst_kind: u16,
    },
    UiEventMatch {
        dst_matched: u16,
        expected_name_reg: u16,
        kind_filter: u8,
    },
    UiSetText { name_reg: u16, text_reg: u16 },
    UiGetText { dst: u16, name_reg: u16 },
    UiSetSwitch { name_reg: u16, val_reg: u16 },
    UiGetSwitch { dst: u16, name_reg: u16 },
    UiSetSlider { name_reg: u16, val_reg: u16 },
    UiGetSlider { dst: u16, name_reg: u16 },
    UiSetVisible { name_reg: u16, val_reg: u16 },
    UiGetVisible { dst: u16, name_reg: u16 },
    UiSetPosition { name_reg: u16, x_reg: u16, y_reg: u16, w_reg: u16, h_reg: u16 },
    UiGetPosition { dst_x: u16, dst_y: u16, dst_w: u16, dst_h: u16, name_reg: u16 },
    UiSetFont { name_reg: u16, size_reg: u16, color_reg: u16 },
    UiGetFont { dst_size: u16, dst_color: u16, name_reg: u16 },
    UiSetColor { name_reg: u16, bg_reg: u16, border_reg: u16 },

    Halt,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompiledProgram {
    pub on_start: Vec<OpCode>,
    pub on_tick: Vec<OpCode>,
    pub on_collision: Vec<OpCode>,
    pub on_net_event: Vec<OpCode>,
    pub on_ray_hit: Vec<OpCode>,
    pub on_hover: Vec<OpCode>,
    pub loaded_in_scene: Vec<OpCode>,
    pub on_ui_click: Vec<OpCode>,
    pub register_count: usize,
}
