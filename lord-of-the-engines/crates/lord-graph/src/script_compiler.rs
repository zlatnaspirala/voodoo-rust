use crate::node::{GraphError, NodeGraph, NodeId, PinDef, PinDefault, PinType};
use crate::script_bytecode::{CompiledProgram, EventKind, OpCode, Value};
use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptNodeCategory {
    All,
    Events,
    SceneAndAssets,
    Transform,
    MathAndVector,
    Flow,
    VertexAnimAndPhysics,
    RenderAndNet,
}

impl ScriptNodeCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Events => "Events & Const",
            Self::SceneAndAssets => "Scene & Assets",
            Self::Transform => "Transform (Pos/Rot/Scale)",
            Self::MathAndVector => "Math & Vector",
            Self::Flow => "Logic & Flow",
            Self::VertexAnimAndPhysics => "VertexAnim & Physics",
            Self::RenderAndNet => "Render & Net",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::All,
            Self::Events,
            Self::SceneAndAssets,
            Self::Transform,
            Self::MathAndVector,
            Self::Flow,
            Self::VertexAnimAndPhysics,
            Self::RenderAndNet,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptNodeKind {
    // Events
    Event(EventKind),

    // Constants & Time
    ConstFloat,
    ConstVec3,
    ConstBool,
    ConstString,
    Time,
    DeltaTime,

    // Scene Object Getters
    GetSceneObject,
    GetEntityCount,
    GetPosition,
    GetRotation,
    GetScale,
    GetCameraPosition,
    GetSunIntensity,

    // Math & Trig
    Add,
    Sub,
    Mul,
    Div,
    Sin,
    Cos,
    Abs,
    Min,
    Max,
    Clamp,
    Lerp,

    // Vector
    ComposeVec3,
    SplitVec3,
    Dot,
    Cross,
    Normalize,
    Length,
    Distance,

    // Logic & Control Flow
    CmpGt,
    CmpLt,
    CmpEq,
    And,
    Or,
    Not,
    Branch,

    // Scene & Transform (Position, Rotation, Scale)
    SetPosition,
    TranslateEntity,
    RotateEntity,
    SetRotationEuler,
    RotateEuler,
    LookAt,
    SetScale,
    ScaleEntity,
    AddScale,
    DespawnEntity,

    // Mesh, Assets (.glb / blocking-volumes-v1), Lights & Probes
    AddMesh,
    AddGlb,
    AddJsonTerrain,
    AddVolumetricLight,
    AddReflectionProbe,

    // GPU Vertex Animation Sets & MorphTo
    SetVertexAnim,
    SetMorphWeight,

    // Jolt Physics
    ApplyImpulse,
    AddConvexHullCollider,

    // Render Passes, Lighting, Shadows, Water & PostFX
    AddHZB,
    AddBloom,
    AddSSR,
    AddContactShadows,
    AddPlanarWater,
    SetCullMode,
    SetLightIntensity,
    SetPcssSoftness,
    SetWaterHeight,
    SetWaterWaveSpeed,
    SetBloomStrength,
    SetExposure,

    // Camera, WebRTC & Debug
    SetCameraFov,
    SendImpulseRpc,
    PrintLog,
}

pub fn script_node_category(kind: ScriptNodeKind) -> ScriptNodeCategory {
    match kind {
        ScriptNodeKind::Event(_)
        | ScriptNodeKind::ConstFloat
        | ScriptNodeKind::ConstVec3
        | ScriptNodeKind::ConstBool
        | ScriptNodeKind::ConstString
        | ScriptNodeKind::Time
        | ScriptNodeKind::DeltaTime => ScriptNodeCategory::Events,

        ScriptNodeKind::GetSceneObject
        | ScriptNodeKind::GetEntityCount
        | ScriptNodeKind::GetPosition
        | ScriptNodeKind::GetRotation
        | ScriptNodeKind::GetScale
        | ScriptNodeKind::GetCameraPosition
        | ScriptNodeKind::GetSunIntensity
        | ScriptNodeKind::AddMesh
        | ScriptNodeKind::AddGlb
        | ScriptNodeKind::AddJsonTerrain
        | ScriptNodeKind::DespawnEntity
        | ScriptNodeKind::AddVolumetricLight
        | ScriptNodeKind::AddReflectionProbe => ScriptNodeCategory::SceneAndAssets,

        ScriptNodeKind::SetPosition
        | ScriptNodeKind::TranslateEntity
        | ScriptNodeKind::RotateEntity
        | ScriptNodeKind::SetRotationEuler
        | ScriptNodeKind::RotateEuler
        | ScriptNodeKind::LookAt
        | ScriptNodeKind::SetScale
        | ScriptNodeKind::ScaleEntity
        | ScriptNodeKind::AddScale => ScriptNodeCategory::Transform,

        ScriptNodeKind::Add
        | ScriptNodeKind::Sub
        | ScriptNodeKind::Mul
        | ScriptNodeKind::Div
        | ScriptNodeKind::Sin
        | ScriptNodeKind::Cos
        | ScriptNodeKind::Abs
        | ScriptNodeKind::Min
        | ScriptNodeKind::Max
        | ScriptNodeKind::Clamp
        | ScriptNodeKind::Lerp
        | ScriptNodeKind::ComposeVec3
        | ScriptNodeKind::SplitVec3
        | ScriptNodeKind::Dot
        | ScriptNodeKind::Cross
        | ScriptNodeKind::Normalize
        | ScriptNodeKind::Length
        | ScriptNodeKind::Distance => ScriptNodeCategory::MathAndVector,

        ScriptNodeKind::CmpGt
        | ScriptNodeKind::CmpLt
        | ScriptNodeKind::CmpEq
        | ScriptNodeKind::And
        | ScriptNodeKind::Or
        | ScriptNodeKind::Not
        | ScriptNodeKind::Branch => ScriptNodeCategory::Flow,

        ScriptNodeKind::SetVertexAnim
        | ScriptNodeKind::SetMorphWeight
        | ScriptNodeKind::ApplyImpulse
        | ScriptNodeKind::AddConvexHullCollider => ScriptNodeCategory::VertexAnimAndPhysics,

        ScriptNodeKind::AddHZB
        | ScriptNodeKind::AddBloom
        | ScriptNodeKind::AddSSR
        | ScriptNodeKind::AddContactShadows
        | ScriptNodeKind::AddPlanarWater
        | ScriptNodeKind::SetCullMode
        | ScriptNodeKind::SetLightIntensity
        | ScriptNodeKind::SetPcssSoftness
        | ScriptNodeKind::SetWaterHeight
        | ScriptNodeKind::SetWaterWaveSpeed
        | ScriptNodeKind::SetBloomStrength
        | ScriptNodeKind::SetExposure
        | ScriptNodeKind::SetCameraFov
        | ScriptNodeKind::SendImpulseRpc
        | ScriptNodeKind::PrintLog => ScriptNodeCategory::RenderAndNet,
    }
}

pub fn script_node_catalog() -> &'static [ScriptNodeKind] {
    &[
        ScriptNodeKind::Event(EventKind::OnStart),
        ScriptNodeKind::Event(EventKind::OnTick),
        ScriptNodeKind::Event(EventKind::OnCollision),
        ScriptNodeKind::Event(EventKind::OnNetEvent),
        ScriptNodeKind::ConstFloat,
        ScriptNodeKind::ConstVec3,
        ScriptNodeKind::ConstBool,
        ScriptNodeKind::ConstString,
        ScriptNodeKind::Time,
        ScriptNodeKind::DeltaTime,
        // Scene & Assets
        ScriptNodeKind::GetSceneObject,
        ScriptNodeKind::GetEntityCount,
        ScriptNodeKind::GetPosition,
        ScriptNodeKind::GetRotation,
        ScriptNodeKind::GetScale,
        ScriptNodeKind::GetCameraPosition,
        ScriptNodeKind::GetSunIntensity,
        ScriptNodeKind::AddMesh,
        ScriptNodeKind::AddGlb,
        ScriptNodeKind::AddJsonTerrain,
        ScriptNodeKind::DespawnEntity,
        ScriptNodeKind::AddVolumetricLight,
        ScriptNodeKind::AddReflectionProbe,
        // Transform (Pos, Rot, Scale)
        ScriptNodeKind::SetPosition,
        ScriptNodeKind::TranslateEntity,
        ScriptNodeKind::RotateEntity,
        ScriptNodeKind::SetRotationEuler,
        ScriptNodeKind::RotateEuler,
        ScriptNodeKind::LookAt,
        ScriptNodeKind::SetScale,
        ScriptNodeKind::ScaleEntity,
        ScriptNodeKind::AddScale,
        // Math & Vector
        ScriptNodeKind::Add,
        ScriptNodeKind::Sub,
        ScriptNodeKind::Mul,
        ScriptNodeKind::Div,
        ScriptNodeKind::Sin,
        ScriptNodeKind::Cos,
        ScriptNodeKind::Abs,
        ScriptNodeKind::Min,
        ScriptNodeKind::Max,
        ScriptNodeKind::Clamp,
        ScriptNodeKind::Lerp,
        ScriptNodeKind::ComposeVec3,
        ScriptNodeKind::SplitVec3,
        ScriptNodeKind::Dot,
        ScriptNodeKind::Cross,
        ScriptNodeKind::Normalize,
        ScriptNodeKind::Length,
        ScriptNodeKind::Distance,
        // Flow
        ScriptNodeKind::CmpGt,
        ScriptNodeKind::CmpLt,
        ScriptNodeKind::CmpEq,
        ScriptNodeKind::And,
        ScriptNodeKind::Or,
        ScriptNodeKind::Not,
        ScriptNodeKind::Branch,
        // Vertex Anim & Physics
        ScriptNodeKind::SetVertexAnim,
        ScriptNodeKind::SetMorphWeight,
        ScriptNodeKind::ApplyImpulse,
        ScriptNodeKind::AddConvexHullCollider,
        // Render & Net
        ScriptNodeKind::AddHZB,
        ScriptNodeKind::AddBloom,
        ScriptNodeKind::AddSSR,
        ScriptNodeKind::AddContactShadows,
        ScriptNodeKind::AddPlanarWater,
        ScriptNodeKind::SetCullMode,
        ScriptNodeKind::SetLightIntensity,
        ScriptNodeKind::SetPcssSoftness,
        ScriptNodeKind::SetWaterHeight,
        ScriptNodeKind::SetWaterWaveSpeed,
        ScriptNodeKind::SetBloomStrength,
        ScriptNodeKind::SetExposure,
        ScriptNodeKind::SetCameraFov,
        ScriptNodeKind::SendImpulseRpc,
        ScriptNodeKind::PrintLog,
    ]
}

pub fn script_node_spec(kind: ScriptNodeKind) -> (&'static str, Vec<PinDef>, Vec<PinDef>) {
    match kind {
        ScriptNodeKind::Event(EventKind::OnStart) => (
            "Event: OnStart",
            vec![],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::Event(EventKind::OnTick) => (
            "Event: OnTick",
            vec![],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::Event(EventKind::OnCollision) => (
            "Event: OnCollision",
            vec![],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::Event(EventKind::OnNetEvent) => (
            "Event: OnNetEvent",
            vec![],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::ConstFloat => (
            "Float",
            vec![PinDef::input("val", PinType::Float, PinDefault::Float(1.0))],
            vec![PinDef::output("val", PinType::Float)],
        ),
        ScriptNodeKind::ConstVec3 => (
            "Vec3",
            vec![PinDef::input(
                "xyz",
                PinType::Vec3,
                PinDefault::Vec3([0.0, 1.0, 0.0]),
            )],
            vec![PinDef::output("vec", PinType::Vec3)],
        ),
        ScriptNodeKind::ConstBool => (
            "Bool",
            vec![PinDef::input("flag", PinType::Bool, PinDefault::Bool(true))],
            vec![PinDef::output("val", PinType::Bool)],
        ),
        ScriptNodeKind::ConstString => (
            "String / Asset Path",
            vec![PinDef::input(
                "text",
                PinType::String,
                PinDefault::String("models/pyramid.glb".into()),
            )],
            vec![PinDef::output("str", PinType::String)],
        ),
        ScriptNodeKind::Time => ("Time", vec![], vec![PinDef::output("t", PinType::Float)]),
        ScriptNodeKind::DeltaTime => (
            "DeltaTime",
            vec![],
            vec![PinDef::output("dt", PinType::Float)],
        ),
        ScriptNodeKind::GetSceneObject => (
            "Get Scene Object",
            vec![PinDef::input(
                "name",
                PinType::String,
                PinDefault::String("HeroSphere".into()),
            )],
            vec![
                PinDef::output("slot", PinType::Float),
                PinDef::output("found", PinType::Bool),
            ],
        ),
        ScriptNodeKind::GetEntityCount => (
            "Get Entity Count",
            vec![],
            vec![PinDef::output("count", PinType::Float)],
        ),
        ScriptNodeKind::GetPosition => (
            "Get Position",
            vec![PinDef::input("slot", PinType::Float, PinDefault::Float(0.0))],
            vec![PinDef::output("pos", PinType::Vec3)],
        ),
        ScriptNodeKind::GetRotation => (
            "Get Rotation",
            vec![PinDef::input("slot", PinType::Float, PinDefault::Float(0.0))],
            vec![
                PinDef::output("deg", PinType::Vec3),
                PinDef::output("rad", PinType::Vec3),
            ],
        ),
        ScriptNodeKind::GetScale => (
            "Get Scale",
            vec![PinDef::input("slot", PinType::Float, PinDefault::Float(0.0))],
            vec![PinDef::output("scale", PinType::Vec3)],
        ),
        ScriptNodeKind::GetCameraPosition => (
            "Get Camera Pos",
            vec![],
            vec![PinDef::output("pos", PinType::Vec3)],
        ),
        ScriptNodeKind::GetSunIntensity => (
            "Get Sun Intensity",
            vec![],
            vec![PinDef::output("intensity", PinType::Float)],
        ),
        ScriptNodeKind::Add => (
            "Add",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Sub => (
            "Sub",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Mul => (
            "Mul",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Div => (
            "Div",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(2.0)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Sin => (
            "Sin",
            vec![PinDef::input("x", PinType::Float, PinDefault::Float(0.0))],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Cos => (
            "Cos",
            vec![PinDef::input("x", PinType::Float, PinDefault::Float(0.0))],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Abs => (
            "Abs",
            vec![PinDef::input("x", PinType::Float, PinDefault::Float(-1.0))],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Min => (
            "Min",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Max => (
            "Max",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Clamp => (
            "Clamp",
            vec![
                PinDef::input("x", PinType::Float, PinDefault::Float(0.5)),
                PinDef::input("min", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("max", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::Lerp => (
            "Lerp",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("t", PinType::Float, PinDefault::Float(0.5)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ScriptNodeKind::ComposeVec3 => (
            "Make Vec3",
            vec![
                PinDef::input("x", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("y", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("z", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("vec", PinType::Vec3)],
        ),
        ScriptNodeKind::SplitVec3 => (
            "Break Vec3",
            vec![PinDef::input(
                "vec",
                PinType::Vec3,
                PinDefault::Vec3([0.0, 0.0, 0.0]),
            )],
            vec![
                PinDef::output("x", PinType::Float),
                PinDef::output("y", PinType::Float),
                PinDef::output("z", PinType::Float),
            ],
        ),
        ScriptNodeKind::Dot => (
            "Dot Vec3",
            vec![
                PinDef::input("a", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 0.0])),
                PinDef::input("b", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 0.0])),
            ],
            vec![PinDef::output("dot", PinType::Float)],
        ),
        ScriptNodeKind::Cross => (
            "Cross Vec3",
            vec![
                PinDef::input("a", PinType::Vec3, PinDefault::Vec3([1.0, 0.0, 0.0])),
                PinDef::input("b", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 0.0])),
            ],
            vec![PinDef::output("out", PinType::Vec3)],
        ),
        ScriptNodeKind::Normalize => (
            "Normalize Vec3",
            vec![PinDef::input(
                "v",
                PinType::Vec3,
                PinDefault::Vec3([0.0, 2.0, 0.0]),
            )],
            vec![PinDef::output("unit", PinType::Vec3)],
        ),
        ScriptNodeKind::Length => (
            "Length Vec3",
            vec![PinDef::input(
                "v",
                PinType::Vec3,
                PinDefault::Vec3([1.0, 0.0, 0.0]),
            )],
            vec![PinDef::output("len", PinType::Float)],
        ),
        ScriptNodeKind::Distance => (
            "Distance Vec3",
            vec![
                PinDef::input("a", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
                PinDef::input("b", PinType::Vec3, PinDefault::Vec3([0.0, 3.0, 0.0])),
            ],
            vec![PinDef::output("dist", PinType::Float)],
        ),
        ScriptNodeKind::CmpGt => (
            "Greater (>)",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("res", PinType::Bool)],
        ),
        ScriptNodeKind::CmpLt => (
            "Less (<)",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("res", PinType::Bool)],
        ),
        ScriptNodeKind::CmpEq => (
            "Equal (==)",
            vec![
                PinDef::input("a", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("b", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("res", PinType::Bool)],
        ),
        ScriptNodeKind::And => (
            "And",
            vec![
                PinDef::input("a", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("b", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("res", PinType::Bool)],
        ),
        ScriptNodeKind::Or => (
            "Or",
            vec![
                PinDef::input("a", PinType::Bool, PinDefault::Bool(false)),
                PinDef::input("b", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("res", PinType::Bool)],
        ),
        ScriptNodeKind::Not => (
            "Not",
            vec![PinDef::input("x", PinType::Bool, PinDefault::Bool(false))],
            vec![PinDef::output("res", PinType::Bool)],
        ),
        ScriptNodeKind::Branch => (
            "Branch (If)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("cond", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![
                PinDef::output("true", PinType::Exec),
                PinDef::output("false", PinType::Exec),
            ],
        ),
        ScriptNodeKind::SetPosition => (
            "Set Position",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 2.0, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::TranslateEntity => (
            "Translate Entity",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("delta", PinType::Vec3, PinDefault::Vec3([0.0, 0.01, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::RotateEntity => (
            "Rotate Axis",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("axis", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 0.0])),
                PinDef::input("angle", PinType::Float, PinDefault::Float(0.02)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetRotationEuler => (
            "Set Rotation (Deg)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("euler_deg", PinType::Vec3, PinDefault::Vec3([0.0, 45.0, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::RotateEuler => (
            "Rotate Euler (Deg)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("delta_deg", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::LookAt => (
            "Look At Target",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("target", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetScale => (
            "Set Scale",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("scale", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::ScaleEntity => (
            "Multiply Scale",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("factor", PinType::Vec3, PinDefault::Vec3([1.01, 1.01, 1.01])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddScale => (
            "Add Scale Delta",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("delta", PinType::Vec3, PinDefault::Vec3([0.01, 0.01, 0.01])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::DespawnEntity => (
            "Despawn Entity",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddMesh => (
            "Add Mesh / Asset",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("name", PinType::String, PinDefault::String("ScriptMesh".into())),
                PinDef::input("source", PinType::String, PinDefault::String("torus_knot".into())),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 2.5, 0.0])),
                PinDef::input("rot_deg", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
                PinDef::input("scale", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
                PinDef::input("color", PinType::Vec3, PinDefault::Vec3([0.25, 0.82, 0.96])),
                PinDef::input("metallic", PinType::Float, PinDefault::Float(0.85)),
                PinDef::input("roughness", PinType::Float, PinDefault::Float(0.18)),
            ],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("slot", PinType::Float),
            ],
        ),
        ScriptNodeKind::AddGlb => (
            "Add GLB (assets/)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input(
                    "asset_path",
                    PinType::String,
                    PinDefault::String("models/pyramid.glb".into()),
                ),
                PinDef::input("name", PinType::String, PinDefault::String("GlbAsset".into())),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([3.0, 0.5, 0.0])),
                PinDef::input("rot_deg", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
                PinDef::input("scale", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
            ],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("slot", PinType::Float),
            ],
        ),
        ScriptNodeKind::AddJsonTerrain => (
            "Add Terrain JSON",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input(
                    "asset_path",
                    PinType::String,
                    PinDefault::String("terrains/rolling_hills.json".into()),
                ),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
                PinDef::input("collider", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("slot", PinType::Float),
            ],
        ),
        ScriptNodeKind::AddVolumetricLight => (
            "Add Volumetric Light",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("kind(0..2)", PinType::Float, PinDefault::Float(2.0)),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 6.0, 4.0])),
                PinDef::input("dir", PinType::Vec3, PinDefault::Vec3([0.0, -0.8, -0.5])),
                PinDef::input("color", PinType::Vec3, PinDefault::Vec3([1.0, 0.85, 0.65])),
                PinDef::input("intensity", PinType::Float, PinDefault::Float(6.0)),
                PinDef::input("range", PinType::Float, PinDefault::Float(35.0)),
                PinDef::input("scatter", PinType::Float, PinDefault::Float(0.45)),
                PinDef::input("shadows", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddReflectionProbe => (
            "Add Reflection Probe",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 3.0, 0.0])),
                PinDef::input("extents", PinType::Vec3, PinDefault::Vec3([20.0, 12.0, 20.0])),
                PinDef::input("intensity", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("parallax", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetVertexAnim => (
            "Set Vertex Anim",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("mode(0..5)", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("speed", PinType::Float, PinDefault::Float(2.5)),
                PinDef::input("amp", PinType::Float, PinDefault::Float(0.25)),
                PinDef::input("freq", PinType::Float, PinDefault::Float(2.2)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetMorphWeight => (
            "Set Morph Weight",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("weight", PinType::Float, PinDefault::Float(0.5)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::ApplyImpulse => (
            "Apply Jolt Impulse",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input(
                    "impulse",
                    PinType::Vec3,
                    PinDefault::Vec3([0.0, 8.0, 0.0]),
                ),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddConvexHullCollider => (
            "Add Hull Collider",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("motion(0..2)", PinType::Float, PinDefault::Float(2.0)),
                PinDef::input("mass", PinType::Float, PinDefault::Float(4.0)),
                PinDef::input("restit", PinType::Float, PinDefault::Float(0.4)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddHZB => (
            "Toggle Hi-Z Occlusion",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddBloom => (
            "Toggle Bloom Pass",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("strength", PinType::Float, PinDefault::Float(0.45)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddSSR => (
            "Toggle Hi-Z SSR",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddContactShadows => (
            "Toggle Contact Shadows",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddPlanarWater => (
            "Configure Planar Water",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("height", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("speed", PinType::Float, PinDefault::Float(1.25)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetCullMode => (
            "Set Cull Mode (Meshlet)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("meshlet64", PinType::Bool, PinDefault::Bool(false)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetLightIntensity => (
            "Set Sun Intensity",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("intensity", PinType::Float, PinDefault::Float(4.5)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetPcssSoftness => (
            "Set PCSS Softness",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("softness", PinType::Float, PinDefault::Float(1.5)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetWaterHeight => (
            "Set Water Height",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("height", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetWaterWaveSpeed => (
            "Set Water Speed",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("speed", PinType::Float, PinDefault::Float(1.25)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetBloomStrength => (
            "Set Bloom Strength",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("strength", PinType::Float, PinDefault::Float(0.45)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetExposure => (
            "Set Exposure",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("exposure", PinType::Float, PinDefault::Float(1.15)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetCameraFov => (
            "Set Camera FOV",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("fov_deg", PinType::Float, PinDefault::Float(60.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SendImpulseRpc => (
            "Net Send Impulse",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input(
                    "impulse",
                    PinType::Vec3,
                    PinDefault::Vec3([0.0, 9.0, 0.0]),
                ),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::PrintLog => (
            "Print Log",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("label", PinType::String, PinDefault::String("Tick".into())),
                PinDef::input("value", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
    }
}

pub fn add_script_node(
    graph: &mut NodeGraph<ScriptNodeKind>,
    kind: ScriptNodeKind,
    pos: [f32; 2],
) -> NodeId {
    let (title, inputs, outputs) = script_node_spec(kind);
    graph.add_node(title, kind, pos, inputs, outputs)
}

pub fn demo_visual_script() -> NodeGraph<ScriptNodeKind> {
    let mut g = NodeGraph::new();
    let start = add_script_node(&mut g, ScriptNodeKind::Event(EventKind::OnStart), [20.0, 20.0]);
    let add_pyramid = add_script_node(&mut g, ScriptNodeKind::AddGlb, [280.0, 20.0]);
    if let Some(n) = g.node_mut(add_pyramid) {
        n.inputs[1].default_value = PinDefault::String("models/pyramid.glb".into());
        n.inputs[2].default_value = PinDefault::String("ScriptPyramid".into());
        n.inputs[3].default_value = PinDefault::Vec3([3.2, 0.2, 0.0]);
    }
    let add_knot = add_script_node(&mut g, ScriptNodeKind::AddMesh, [580.0, 20.0]);
    if let Some(n) = g.node_mut(add_knot) {
        n.inputs[1].default_value = PinDefault::String("ScriptKnot".into());
        n.inputs[2].default_value = PinDefault::String("torus_knot".into());
        n.inputs[3].default_value = PinDefault::Vec3([-3.2, 2.4, 0.0]);
    }

    let tick = add_script_node(&mut g, ScriptNodeKind::Event(EventKind::OnTick), [20.0, 270.0]);
    let get_obj = add_script_node(&mut g, ScriptNodeKind::GetSceneObject, [20.0, 350.0]);
    if let Some(n) = g.node_mut(get_obj) {
        n.inputs[0].default_value = PinDefault::String("ScriptPyramid".into());
    }
    let rot_euler = add_script_node(&mut g, ScriptNodeKind::RotateEuler, [320.0, 270.0]);
    if let Some(n) = g.node_mut(rot_euler) {
        n.inputs[2].default_value = PinDefault::Vec3([0.0, 1.2, 0.0]);
    }
    let pulse_sin = add_script_node(&mut g, ScriptNodeKind::Sin, [20.0, 445.0]);
    let time = add_script_node(&mut g, ScriptNodeKind::Time, [20.0, 520.0]);
    let mul = add_script_node(&mut g, ScriptNodeKind::Mul, [320.0, 445.0]);
    if let Some(n) = g.node_mut(mul) {
        n.inputs[1].default_value = PinDefault::Float(0.25);
    }
    let add_scale = add_script_node(&mut g, ScriptNodeKind::Add, [490.0, 445.0]);
    if let Some(n) = g.node_mut(add_scale) {
        n.inputs[0].default_value = PinDefault::Float(1.0);
    }
    let make_scale = add_script_node(&mut g, ScriptNodeKind::ComposeVec3, [650.0, 445.0]);
    let set_scale = add_script_node(&mut g, ScriptNodeKind::SetScale, [840.0, 270.0]);

    let _ = g.connect(start, 0, add_pyramid, 0);
    let _ = g.connect(add_pyramid, 0, add_knot, 0);
    let _ = g.connect(tick, 0, rot_euler, 0);
    let _ = g.connect(get_obj, 0, rot_euler, 1);
    let _ = g.connect(rot_euler, 0, set_scale, 0);
    let _ = g.connect(add_knot, 1, set_scale, 1);
    let _ = g.connect(time, 0, pulse_sin, 0);
    let _ = g.connect(pulse_sin, 0, mul, 0);
    let _ = g.connect(mul, 0, add_scale, 1);
    let _ = g.connect(add_scale, 0, make_scale, 0);
    let _ = g.connect(add_scale, 0, make_scale, 1);
    let _ = g.connect(add_scale, 0, make_scale, 2);
    let _ = g.connect(make_scale, 0, set_scale, 2);
    g
}

fn pin_default_to_value(def: &PinDefault) -> Value {
    match def {
        PinDefault::None => Value::Float(0.0),
        PinDefault::Float(v) => Value::Float(*v),
        PinDefault::Vec2(v) => Value::Vec2(Vec2::from_array(*v)),
        PinDefault::Vec3(v) => Value::Vec3(Vec3::from_array(*v)),
        PinDefault::Vec4(v) => Value::Vec4(Vec4::from_array(*v)),
        PinDefault::Bool(b) => Value::Bool(*b),
        PinDefault::String(s) => Value::Str(s.clone()),
    }
}

pub fn compile_visual_script(
    graph: &NodeGraph<ScriptNodeKind>,
) -> Result<CompiledProgram, GraphError> {
    let order = graph.topological_order()?;
    let mut reg_map: HashMap<(NodeId, usize), u16> = HashMap::new();
    let mut next_reg: u16 = 0;

    let mut alloc_reg = || -> u16 {
        let r = next_reg;
        next_reg = next_reg.saturating_add(1);
        r
    };

    let mut data_ops = Vec::new();

    for id in &order {
        let node = graph.node(*id).ok_or(GraphError::MissingNode(*id))?;

        let resolve = |pin_idx: usize,
                       reg_map: &HashMap<(NodeId, usize), u16>,
                       next_reg: &mut u16,
                       ops: &mut Vec<OpCode>|
         -> u16 {
            if let Some(edge) = graph.input_source(*id, pin_idx) {
                if let Some(&r) = reg_map.get(&(edge.from_node, edge.from_pin)) {
                    return r;
                }
            }
            let r = *next_reg;
            *next_reg = next_reg.saturating_add(1);
            let val = node
                .inputs
                .get(pin_idx)
                .map(|p| pin_default_to_value(&p.default_value))
                .unwrap_or_default();
            ops.push(OpCode::LoadConst { dst: r, val });
            r
        };

        match node.kind {
            ScriptNodeKind::ConstFloat
            | ScriptNodeKind::ConstVec3
            | ScriptNodeKind::ConstBool
            | ScriptNodeKind::ConstString => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                reg_map.insert((*id, 0), src);
            }
            ScriptNodeKind::Time => {
                let dst = alloc_reg();
                data_ops.push(OpCode::LoadTime { dst });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::DeltaTime => {
                let dst = alloc_reg();
                data_ops.push(OpCode::LoadDeltaTime { dst });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetSceneObject => {
                let name_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_slot = alloc_reg();
                let dst_found = alloc_reg();
                data_ops.push(OpCode::GetSceneObject {
                    dst_slot,
                    dst_found,
                    name_reg,
                });
                reg_map.insert((*id, 0), dst_slot);
                reg_map.insert((*id, 1), dst_found);
            }
            ScriptNodeKind::GetEntityCount => {
                let dst = alloc_reg();
                data_ops.push(OpCode::GetEntityCount { dst });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetPosition => {
                let slot_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::GetPosition { dst, slot_reg });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetRotation => {
                let slot_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_deg = alloc_reg();
                let dst_rad = alloc_reg();
                data_ops.push(OpCode::GetRotationEuler {
                    dst_deg,
                    dst_rad,
                    slot_reg,
                });
                reg_map.insert((*id, 0), dst_deg);
                reg_map.insert((*id, 1), dst_rad);
            }
            ScriptNodeKind::GetScale => {
                let slot_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::GetScale { dst, slot_reg });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetCameraPosition => {
                let dst = alloc_reg();
                data_ops.push(OpCode::GetCameraPosition { dst });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetSunIntensity => {
                let dst = alloc_reg();
                data_ops.push(OpCode::GetSunIntensity { dst });
                reg_map.insert((*id, 0), dst);
            }
            // Pre-allocate spawn output slot registers so downstream or cross-event nodes can reference them
            ScriptNodeKind::AddMesh
            | ScriptNodeKind::AddGlb
            | ScriptNodeKind::AddJsonTerrain => {
                let dst_slot = alloc_reg();
                reg_map.insert((*id, 1), dst_slot);
            }
            ScriptNodeKind::Add => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Add { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Sub => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Sub { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Mul => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Mul { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Div => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Div { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Sin => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Sin { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Cos => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Cos { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Abs => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Abs { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Min => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Min { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Max => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Max { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Clamp => {
                let x = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let min = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let max = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Clamp { dst, x, min, max });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Lerp => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let t = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Lerp { dst, a, b, t });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::ComposeVec3 => {
                let x = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let y = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let z = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::ComposeVec3 { dst, x, y, z });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::SplitVec3 => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_x = alloc_reg();
                let dst_y = alloc_reg();
                let dst_z = alloc_reg();
                data_ops.push(OpCode::SplitVec3 {
                    dst_x,
                    dst_y,
                    dst_z,
                    src,
                });
                reg_map.insert((*id, 0), dst_x);
                reg_map.insert((*id, 1), dst_y);
                reg_map.insert((*id, 2), dst_z);
            }
            ScriptNodeKind::Dot => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Dot { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Cross => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Cross { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Normalize => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Normalize { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Length => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Length { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Distance => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Distance { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::CmpGt => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::CmpGt { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::CmpLt => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::CmpLt { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::CmpEq => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::CmpEq { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::And => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::And { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Or => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Or { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Not => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg();
                data_ops.push(OpCode::Not { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            _ => {}
        }
    }

    let mut action_consts: Vec<OpCode> = Vec::new();
    let mut resolve_action_input = |node_id: NodeId, pin_idx: usize| -> u16 {
        if let Some(edge) = graph.input_source(node_id, pin_idx) {
            if let Some(&r) = reg_map.get(&(edge.from_node, edge.from_pin)) {
                return r;
            }
        }
        let r = alloc_reg();
        let val = graph
            .node(node_id)
            .and_then(|n| n.inputs.get(pin_idx))
            .map(|p| pin_default_to_value(&p.default_value))
            .unwrap_or_default();
        action_consts.push(OpCode::LoadConst { dst: r, val });
        r
    };

    // Pre-compile chains first so all action_consts are collected before building preludes
    let collect_chain = |ev: EventKind,
                         resolve_in: &mut dyn FnMut(NodeId, usize) -> u16,
                         reg_map: &HashMap<(NodeId, usize), u16>|
     -> Vec<OpCode> {
        let roots: Vec<NodeId> = graph
            .nodes
            .iter()
            .filter(|n| n.kind == ScriptNodeKind::Event(ev))
            .map(|n| n.id)
            .collect();
        if roots.is_empty() {
            return Vec::new();
        }
        let mut chain_ops = Vec::new();
        let mut visited = HashSet::new();
        for root in roots {
            for next_id in graph.exec_targets(root, 0) {
                emit_exec_node(graph, next_id, resolve_in, reg_map, &mut chain_ops, &mut visited);
            }
        }
        chain_ops
    };

    let start_chain = collect_chain(EventKind::OnStart, &mut resolve_action_input, &reg_map);
    let tick_chain = collect_chain(EventKind::OnTick, &mut resolve_action_input, &reg_map);
    let collision_chain = collect_chain(EventKind::OnCollision, &mut resolve_action_input, &reg_map);
    let net_chain = collect_chain(EventKind::OnNetEvent, &mut resolve_action_input, &reg_map);

    let finalize_chain = |chain: Vec<OpCode>| -> Vec<OpCode> {
        if chain.is_empty() {
            return Vec::new();
        }
        let mut ops = Vec::with_capacity(data_ops.len() + action_consts.len() + chain.len() + 1);
        ops.extend_from_slice(&data_ops);
        ops.extend_from_slice(&action_consts);
        ops.extend(chain);
        ops.push(OpCode::Halt);
        ops
    };

    Ok(CompiledProgram {
        on_start: finalize_chain(start_chain),
        on_tick: finalize_chain(tick_chain),
        on_collision: finalize_chain(collision_chain),
        on_net_event: finalize_chain(net_chain),
        register_count: (next_reg as usize).max(16),
    })
}

fn emit_exec_node(
    graph: &NodeGraph<ScriptNodeKind>,
    node_id: NodeId,
    resolve_in: &mut dyn FnMut(NodeId, usize) -> u16,
    reg_map: &HashMap<(NodeId, usize), u16>,
    ops: &mut Vec<OpCode>,
    visited: &mut HashSet<NodeId>,
) {
    if !visited.insert(node_id) {
        return;
    }
    let Some(node) = graph.node(node_id) else {
        return;
    };

    match node.kind {
        ScriptNodeKind::Branch => {
            let cond = resolve_in(node_id, 1);
            let jmp_false_idx = ops.len();
            ops.push(OpCode::JumpIfFalse { cond, target_ip: 0 });
            for t_id in graph.exec_targets(node_id, 0) {
                emit_exec_node(graph, t_id, resolve_in, reg_map, ops, visited);
            }
            let jmp_end_idx = ops.len();
            ops.push(OpCode::Jump { target_ip: 0 });
            let false_start = ops.len();
            if let OpCode::JumpIfFalse { target_ip, .. } = &mut ops[jmp_false_idx] {
                *target_ip = false_start;
            }
            for f_id in graph.exec_targets(node_id, 1) {
                emit_exec_node(graph, f_id, resolve_in, reg_map, ops, visited);
            }
            let end_ip = ops.len();
            if let OpCode::Jump { target_ip } = &mut ops[jmp_end_idx] {
                *target_ip = end_ip;
            }
            return;
        }
        ScriptNodeKind::SetPosition => {
            let slot_reg = resolve_in(node_id, 1);
            let pos_reg = resolve_in(node_id, 2);
            ops.push(OpCode::SetPosition { slot_reg, pos_reg });
        }
        ScriptNodeKind::TranslateEntity => {
            let slot_reg = resolve_in(node_id, 1);
            let delta_reg = resolve_in(node_id, 2);
            ops.push(OpCode::TranslateEntity {
                slot_reg,
                delta_reg,
            });
        }
        ScriptNodeKind::RotateEntity => {
            let slot_reg = resolve_in(node_id, 1);
            let axis_reg = resolve_in(node_id, 2);
            let angle_reg = resolve_in(node_id, 3);
            ops.push(OpCode::RotateEntity {
                slot_reg,
                axis_reg,
                angle_reg,
            });
        }
        ScriptNodeKind::SetRotationEuler => {
            let slot_reg = resolve_in(node_id, 1);
            let deg_reg = resolve_in(node_id, 2);
            ops.push(OpCode::SetRotationEuler { slot_reg, deg_reg });
        }
        ScriptNodeKind::RotateEuler => {
            let slot_reg = resolve_in(node_id, 1);
            let delta_deg_reg = resolve_in(node_id, 2);
            ops.push(OpCode::RotateEuler {
                slot_reg,
                delta_deg_reg,
            });
        }
        ScriptNodeKind::LookAt => {
            let slot_reg = resolve_in(node_id, 1);
            let target_reg = resolve_in(node_id, 2);
            ops.push(OpCode::LookAt {
                slot_reg,
                target_reg,
            });
        }
        ScriptNodeKind::SetScale => {
            let slot_reg = resolve_in(node_id, 1);
            let scale_reg = resolve_in(node_id, 2);
            ops.push(OpCode::SetScale {
                slot_reg,
                scale_reg,
            });
        }
        ScriptNodeKind::ScaleEntity => {
            let slot_reg = resolve_in(node_id, 1);
            let factor_reg = resolve_in(node_id, 2);
            ops.push(OpCode::ScaleEntity {
                slot_reg,
                factor_reg,
            });
        }
        ScriptNodeKind::AddScale => {
            let slot_reg = resolve_in(node_id, 1);
            let delta_reg = resolve_in(node_id, 2);
            ops.push(OpCode::AddScale {
                slot_reg,
                delta_reg,
            });
        }
        ScriptNodeKind::DespawnEntity => {
            let slot_reg = resolve_in(node_id, 1);
            ops.push(OpCode::DespawnEntity { slot_reg });
        }
        ScriptNodeKind::AddMesh => {
            let dst_slot = reg_map.get(&(node_id, 1)).copied().unwrap_or(0);
            let name_reg = resolve_in(node_id, 1);
            let source_reg = resolve_in(node_id, 2);
            let pos_reg = resolve_in(node_id, 3);
            let rot_deg_reg = resolve_in(node_id, 4);
            let scale_reg = resolve_in(node_id, 5);
            let color_reg = resolve_in(node_id, 6);
            let metallic_reg = resolve_in(node_id, 7);
            let roughness_reg = resolve_in(node_id, 8);
            ops.push(OpCode::AddMesh {
                dst_slot,
                name_reg,
                source_reg,
                pos_reg,
                rot_deg_reg,
                scale_reg,
                color_reg,
                metallic_reg,
                roughness_reg,
            });
        }
        ScriptNodeKind::AddGlb => {
            let dst_slot = reg_map.get(&(node_id, 1)).copied().unwrap_or(0);
            let path_reg = resolve_in(node_id, 1);
            let name_reg = resolve_in(node_id, 2);
            let pos_reg = resolve_in(node_id, 3);
            let rot_deg_reg = resolve_in(node_id, 4);
            let scale_reg = resolve_in(node_id, 5);
            ops.push(OpCode::AddGlb {
                dst_slot,
                path_reg,
                name_reg,
                pos_reg,
                rot_deg_reg,
                scale_reg,
            });
        }
        ScriptNodeKind::AddJsonTerrain => {
            let dst_slot = reg_map.get(&(node_id, 1)).copied().unwrap_or(0);
            let path_reg = resolve_in(node_id, 1);
            let pos_reg = resolve_in(node_id, 2);
            let convex_hull_reg = resolve_in(node_id, 3);
            ops.push(OpCode::AddJsonTerrain {
                dst_slot,
                path_reg,
                pos_reg,
                convex_hull_reg,
            });
        }
        ScriptNodeKind::AddVolumetricLight => {
            let kind_reg = resolve_in(node_id, 1);
            let pos_reg = resolve_in(node_id, 2);
            let dir_reg = resolve_in(node_id, 3);
            let color_reg = resolve_in(node_id, 4);
            let intensity_reg = resolve_in(node_id, 5);
            let range_reg = resolve_in(node_id, 6);
            let scatter_reg = resolve_in(node_id, 7);
            let shadows_reg = resolve_in(node_id, 8);
            ops.push(OpCode::AddVolumetricLight {
                kind_reg,
                pos_reg,
                dir_reg,
                color_reg,
                intensity_reg,
                range_reg,
                scatter_reg,
                shadows_reg,
            });
        }
        ScriptNodeKind::AddReflectionProbe => {
            let pos_reg = resolve_in(node_id, 1);
            let extents_reg = resolve_in(node_id, 2);
            let intensity_reg = resolve_in(node_id, 3);
            let parallax_reg = resolve_in(node_id, 4);
            ops.push(OpCode::AddReflectionProbe {
                pos_reg,
                extents_reg,
                intensity_reg,
                parallax_reg,
            });
        }
        ScriptNodeKind::SetVertexAnim => {
            let slot_reg = resolve_in(node_id, 1);
            let mode_reg = resolve_in(node_id, 2);
            let speed_reg = resolve_in(node_id, 3);
            let amp_reg = resolve_in(node_id, 4);
            let freq_reg = resolve_in(node_id, 5);
            ops.push(OpCode::SetVertexAnim {
                slot_reg,
                mode_reg,
                speed_reg,
                amp_reg,
                freq_reg,
            });
        }
        ScriptNodeKind::SetMorphWeight => {
            let slot_reg = resolve_in(node_id, 1);
            let weight_reg = resolve_in(node_id, 2);
            ops.push(OpCode::SetMorphWeight {
                slot_reg,
                weight_reg,
            });
        }
        ScriptNodeKind::ApplyImpulse => {
            let slot_reg = resolve_in(node_id, 1);
            let impulse_reg = resolve_in(node_id, 2);
            ops.push(OpCode::ApplyImpulse {
                slot_reg,
                impulse_reg,
            });
        }
        ScriptNodeKind::AddConvexHullCollider => {
            let slot_reg = resolve_in(node_id, 1);
            let motion_reg = resolve_in(node_id, 2);
            let mass_reg = resolve_in(node_id, 3);
            let restitution_reg = resolve_in(node_id, 4);
            ops.push(OpCode::AddConvexHullCollider {
                slot_reg,
                motion_reg,
                mass_reg,
                restitution_reg,
            });
        }
        ScriptNodeKind::AddHZB => {
            let enabled_reg = resolve_in(node_id, 1);
            ops.push(OpCode::AddHZB { enabled_reg });
        }
        ScriptNodeKind::AddBloom => {
            let enabled_reg = resolve_in(node_id, 1);
            let strength_reg = resolve_in(node_id, 2);
            ops.push(OpCode::AddBloom {
                enabled_reg,
                strength_reg,
            });
        }
        ScriptNodeKind::AddSSR => {
            let enabled_reg = resolve_in(node_id, 1);
            ops.push(OpCode::AddSSR { enabled_reg });
        }
        ScriptNodeKind::AddContactShadows => {
            let enabled_reg = resolve_in(node_id, 1);
            ops.push(OpCode::AddContactShadows { enabled_reg });
        }
        ScriptNodeKind::AddPlanarWater => {
            let enabled_reg = resolve_in(node_id, 1);
            let height_reg = resolve_in(node_id, 2);
            let speed_reg = resolve_in(node_id, 3);
            ops.push(OpCode::AddPlanarWater {
                enabled_reg,
                height_reg,
                speed_reg,
            });
        }
        ScriptNodeKind::SetCullMode => {
            let meshlet64_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetCullMode { meshlet64_reg });
        }
        ScriptNodeKind::SetLightIntensity => {
            let intensity_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetLightIntensity { intensity_reg });
        }
        ScriptNodeKind::SetPcssSoftness => {
            let softness_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetPcssSoftness { softness_reg });
        }
        ScriptNodeKind::SetWaterHeight => {
            let height_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetWaterHeight { height_reg });
        }
        ScriptNodeKind::SetWaterWaveSpeed => {
            let speed_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetWaterWaveSpeed { speed_reg });
        }
        ScriptNodeKind::SetBloomStrength => {
            let strength_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetBloomStrength { strength_reg });
        }
        ScriptNodeKind::SetExposure => {
            let exposure_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetExposure { exposure_reg });
        }
        ScriptNodeKind::SetCameraFov => {
            let fov_deg_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetCameraFov { fov_deg_reg });
        }
        ScriptNodeKind::SendImpulseRpc => {
            let slot_reg = resolve_in(node_id, 1);
            let impulse_reg = resolve_in(node_id, 2);
            ops.push(OpCode::SendImpulseRpc {
                slot_reg,
                impulse_reg,
            });
        }
        ScriptNodeKind::PrintLog => {
            let msg_reg = resolve_in(node_id, 1);
            let val_reg = resolve_in(node_id, 2);
            ops.push(OpCode::PrintLog { msg_reg, val_reg });
        }
        _ => {}
    }

    for next_id in graph.exec_targets(node_id, 0) {
        emit_exec_node(graph, next_id, resolve_in, reg_map, ops, visited);
    }
}
