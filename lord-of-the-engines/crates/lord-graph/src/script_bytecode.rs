use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    OnStart,
    OnTick,
    OnCollision,
    OnNetEvent,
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

    // Camera, Multiplayer WebRTC & Debug
    SetCameraFov { fov_deg_reg: u16 },
    SendImpulseRpc { slot_reg: u16, impulse_reg: u16 },
    PrintLog { msg_reg: u16, val_reg: u16 },

    Halt,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompiledProgram {
    pub on_start: Vec<OpCode>,
    pub on_tick: Vec<OpCode>,
    pub on_collision: Vec<OpCode>,
    pub on_net_event: Vec<OpCode>,
    pub register_count: usize,
}
