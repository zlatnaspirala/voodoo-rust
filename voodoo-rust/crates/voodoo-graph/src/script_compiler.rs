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
    Conversions,
    Flow,
    VertexAnimAndPhysics,
    RenderAndNet,
    Controllers,
    GameUI,
    Comments,
}

impl ScriptNodeCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Events => "Events & Const",
            Self::SceneAndAssets => "Scene & Assets",
            Self::Transform => "Transform (Pos/Rot/Scale)",
            Self::MathAndVector => "Math & Vector",
            Self::Conversions => "Conversions & Parsing",
            Self::Flow => "Logic & Flow",
            Self::VertexAnimAndPhysics => "VertexAnim & Physics",
            Self::RenderAndNet => "Render & Net",
            Self::Controllers => "Controllers",
            Self::GameUI => "App & Game UI",
            Self::Comments => "Comments",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::All,
            Self::Events,
            Self::SceneAndAssets,
            Self::Transform,
            Self::MathAndVector,
            Self::Conversions,
            Self::Flow,
            Self::VertexAnimAndPhysics,
            Self::RenderAndNet,
            Self::Controllers,
            Self::GameUI,
            Self::Comments,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptNodeKind {
    /// Editor-only annotation; ignored by the VM compiler.
    Comment,

    // Events
    Event(EventKind),

    // Constants & Time
    ConstFloat,
    ConstVec3,
    ConstBool,
    ConstString,
    ConstTextureAsset,
    ConstGlbAsset,
    ConstPlyAsset,
    ConstBvhAsset,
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

    // Type Conversions & Parsing
    StringToNumber,
    StringEqual,
    StringStartsWith,
    StringReplace,
    NumberToString,
    StringToBool,
    BoolToString,
    NumberToBool,
    BoolToNumber,
    StringToVec2,
    StringToVec3,
    StringToVec4,
    Vec2ToString,
    Vec3ToString,
    Vec4ToString,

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
    AddPlySplat,
    SetSplatScale,
    AddJsonTerrain,
    AddVolumetricLight,
    AddReflectionProbe,

    // GPU Vertex Animation Sets & MorphTo
    SetVertexAnim,
    SetMorphWeight,

    // Jolt Physics
    ApplyImpulse,
    AddConvexHullCollider,
    SwitchToKinematic,
    SwitchToRigidbody,
    SwitchToStatic,
    MoveKinematicPhysics,
    GetPhysicsMotion,

    // Core Non-Physics Custom AABB Collision (KinematicCustomSystem)
    AddKinematicBox,
    KinematicMoveAndSlide,
    KinematicRaycast,
    KinematicOverlapCheck,

    // Material, MorphTo & Ortho 2D SpriteSheet
    SetMaterial,
    AttachMorphTarget,
    SetCameraMode,
    SwitchController,
    SetSpriteAnim,
    SetTexture,
    LoadBvhAnim,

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
    SetPostProcessing,
    AddFXAA,
    AddMotionBlur,
    SetMotionBlurStrength,
    ConfigurePostProcessing,

    // Camera, Granular Multiplayer WebRTC Sync/Emit & Debug
    SetCameraFov,
    SendImpulseRpc,
    NetConnect,
    NetGetPeers,
    NetActivateFullPosRot,
    NetSetEntitySync,
    NetEmitPosition,
    NetEmitRotation,
    NetEmitScale,
    NetEmitTransform,
    NetEmitVertexAnim,
    NetEmitSpriteAnim,
    NetEmitMaterial,
    PrintLog,
    FetchUrl,
    GetHttpResponse,

    // App & Game UI Operations
    UiOnClickElement,
    UiOnSwitchToggle,
    UiOnSliderChange,
    UiSetText,
    UiGetText,
    UiSetSwitch,
    UiGetSwitch,
    UiSetSlider,
    UiGetSlider,
    UiSetVisible,
    UiGetVisible,
    UiSetPosition,
    UiGetPosition,
    UiSetFont,
    UiGetFont,
    UiSetColor,
}

pub fn script_node_category(kind: ScriptNodeKind) -> ScriptNodeCategory {
    match kind {
        ScriptNodeKind::Event(
            EventKind::OnStart
            | EventKind::OnTick
            | EventKind::OnCollision
            | EventKind::OnNetEvent
            | EventKind::OnRayHit
            | EventKind::OnHover
            | EventKind::LoadedInScene,
        )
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
        | ScriptNodeKind::GetSunIntensity
        | ScriptNodeKind::ConstTextureAsset
        | ScriptNodeKind::ConstGlbAsset
        | ScriptNodeKind::ConstPlyAsset
        | ScriptNodeKind::ConstBvhAsset
        | ScriptNodeKind::AddMesh
        | ScriptNodeKind::AddGlb
        | ScriptNodeKind::AddPlySplat
        | ScriptNodeKind::SetSplatScale
        | ScriptNodeKind::AddJsonTerrain
        | ScriptNodeKind::SetTexture
        | ScriptNodeKind::LoadBvhAnim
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

        ScriptNodeKind::StringToNumber
        | ScriptNodeKind::StringEqual
        | ScriptNodeKind::StringStartsWith
        | ScriptNodeKind::StringReplace
        | ScriptNodeKind::NumberToString
        | ScriptNodeKind::StringToBool
        | ScriptNodeKind::BoolToString
        | ScriptNodeKind::NumberToBool
        | ScriptNodeKind::BoolToNumber
        | ScriptNodeKind::StringToVec2
        | ScriptNodeKind::StringToVec3
        | ScriptNodeKind::StringToVec4
        | ScriptNodeKind::Vec2ToString
        | ScriptNodeKind::Vec3ToString
        | ScriptNodeKind::Vec4ToString => ScriptNodeCategory::Conversions,

        ScriptNodeKind::CmpGt
        | ScriptNodeKind::CmpLt
        | ScriptNodeKind::CmpEq
        | ScriptNodeKind::And
        | ScriptNodeKind::Or
        | ScriptNodeKind::Not
        | ScriptNodeKind::Branch => ScriptNodeCategory::Flow,

        ScriptNodeKind::SetVertexAnim
        | ScriptNodeKind::SetMorphWeight
        | ScriptNodeKind::AttachMorphTarget
        | ScriptNodeKind::ApplyImpulse
        | ScriptNodeKind::AddConvexHullCollider
        | ScriptNodeKind::SwitchToKinematic
        | ScriptNodeKind::SwitchToRigidbody
        | ScriptNodeKind::SwitchToStatic
        | ScriptNodeKind::MoveKinematicPhysics
        | ScriptNodeKind::GetPhysicsMotion
        | ScriptNodeKind::AddKinematicBox
        | ScriptNodeKind::KinematicMoveAndSlide
        | ScriptNodeKind::KinematicRaycast
        | ScriptNodeKind::KinematicOverlapCheck => ScriptNodeCategory::VertexAnimAndPhysics,

        ScriptNodeKind::SwitchController
        | ScriptNodeKind::SetCameraMode
        | ScriptNodeKind::SetCameraFov
        | ScriptNodeKind::GetCameraPosition => ScriptNodeCategory::Controllers,

        ScriptNodeKind::SetMaterial
        | ScriptNodeKind::SetSpriteAnim
        | ScriptNodeKind::AddHZB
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
        | ScriptNodeKind::SetPostProcessing
        | ScriptNodeKind::AddFXAA
        | ScriptNodeKind::AddMotionBlur
        | ScriptNodeKind::SetMotionBlurStrength
        | ScriptNodeKind::ConfigurePostProcessing
        | ScriptNodeKind::SendImpulseRpc
        | ScriptNodeKind::NetConnect
        | ScriptNodeKind::NetGetPeers
        | ScriptNodeKind::NetActivateFullPosRot
        | ScriptNodeKind::NetSetEntitySync
        | ScriptNodeKind::NetEmitPosition
        | ScriptNodeKind::NetEmitRotation
        | ScriptNodeKind::NetEmitScale
        | ScriptNodeKind::NetEmitTransform
        | ScriptNodeKind::NetEmitVertexAnim
        | ScriptNodeKind::NetEmitSpriteAnim
        | ScriptNodeKind::NetEmitMaterial
        | ScriptNodeKind::PrintLog
        | ScriptNodeKind::FetchUrl
        | ScriptNodeKind::GetHttpResponse => ScriptNodeCategory::RenderAndNet,

        ScriptNodeKind::Comment => ScriptNodeCategory::Comments,

        ScriptNodeKind::Event(EventKind::OnUiClick)
        | ScriptNodeKind::UiOnClickElement
        | ScriptNodeKind::UiOnSwitchToggle
        | ScriptNodeKind::UiOnSliderChange
        | ScriptNodeKind::UiSetText
        | ScriptNodeKind::UiGetText
        | ScriptNodeKind::UiSetSwitch
        | ScriptNodeKind::UiGetSwitch
        | ScriptNodeKind::UiSetSlider
        | ScriptNodeKind::UiGetSlider
        | ScriptNodeKind::UiSetVisible
        | ScriptNodeKind::UiGetVisible
        | ScriptNodeKind::UiSetPosition
        | ScriptNodeKind::UiGetPosition
        | ScriptNodeKind::UiSetFont
        | ScriptNodeKind::UiGetFont
        | ScriptNodeKind::UiSetColor => ScriptNodeCategory::GameUI,
    }
}

pub fn script_node_catalog() -> &'static [ScriptNodeKind] {
    &[
        ScriptNodeKind::Comment,
        ScriptNodeKind::Event(EventKind::OnStart),
        ScriptNodeKind::Event(EventKind::OnTick),
        ScriptNodeKind::Event(EventKind::OnCollision),
        ScriptNodeKind::Event(EventKind::OnNetEvent),
        ScriptNodeKind::Event(EventKind::OnRayHit),
        ScriptNodeKind::Event(EventKind::OnHover),
        ScriptNodeKind::Event(EventKind::LoadedInScene),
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
        ScriptNodeKind::ConstTextureAsset,
        ScriptNodeKind::ConstGlbAsset,
        ScriptNodeKind::ConstPlyAsset,
        ScriptNodeKind::ConstBvhAsset,
        ScriptNodeKind::AddMesh,
        ScriptNodeKind::AddGlb,
        ScriptNodeKind::AddPlySplat,
        ScriptNodeKind::SetSplatScale,
        ScriptNodeKind::AddJsonTerrain,
        ScriptNodeKind::SetTexture,
        ScriptNodeKind::LoadBvhAnim,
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
        // Conversions & Parsing
        ScriptNodeKind::StringToNumber,
        ScriptNodeKind::StringEqual,
        ScriptNodeKind::StringStartsWith,
        ScriptNodeKind::StringReplace,
        ScriptNodeKind::NumberToString,
        ScriptNodeKind::StringToBool,
        ScriptNodeKind::BoolToString,
        ScriptNodeKind::NumberToBool,
        ScriptNodeKind::BoolToNumber,
        ScriptNodeKind::StringToVec2,
        ScriptNodeKind::StringToVec3,
        ScriptNodeKind::StringToVec4,
        ScriptNodeKind::Vec2ToString,
        ScriptNodeKind::Vec3ToString,
        ScriptNodeKind::Vec4ToString,
        // Flow
        ScriptNodeKind::CmpGt,
        ScriptNodeKind::CmpLt,
        ScriptNodeKind::CmpEq,
        ScriptNodeKind::And,
        ScriptNodeKind::Or,
        ScriptNodeKind::Not,
        ScriptNodeKind::Branch,
        // Vertex Anim, Morph & Collision (Jolt + KinematicCustomSystem)
        ScriptNodeKind::SetVertexAnim,
        ScriptNodeKind::SetMorphWeight,
        ScriptNodeKind::AttachMorphTarget,
        ScriptNodeKind::ApplyImpulse,
        ScriptNodeKind::AddConvexHullCollider,
        ScriptNodeKind::SwitchToKinematic,
        ScriptNodeKind::SwitchToRigidbody,
        ScriptNodeKind::SwitchToStatic,
        ScriptNodeKind::MoveKinematicPhysics,
        ScriptNodeKind::GetPhysicsMotion,
        ScriptNodeKind::AddKinematicBox,
        ScriptNodeKind::KinematicMoveAndSlide,
        ScriptNodeKind::KinematicRaycast,
        ScriptNodeKind::KinematicOverlapCheck,
        // Material, Ortho/Sprite & Render
        ScriptNodeKind::SetMaterial,
        ScriptNodeKind::SetCameraMode,
        ScriptNodeKind::SwitchController,
        ScriptNodeKind::SetSpriteAnim,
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
        ScriptNodeKind::SetPostProcessing,
        ScriptNodeKind::AddFXAA,
        ScriptNodeKind::AddMotionBlur,
        ScriptNodeKind::SetMotionBlurStrength,
        ScriptNodeKind::ConfigurePostProcessing,
        ScriptNodeKind::SetCameraFov,
        // Granular WebRTC Net & Debug
        ScriptNodeKind::NetConnect,
        ScriptNodeKind::NetGetPeers,
        ScriptNodeKind::NetActivateFullPosRot,
        ScriptNodeKind::NetSetEntitySync,
        ScriptNodeKind::NetEmitPosition,
        ScriptNodeKind::NetEmitRotation,
        ScriptNodeKind::NetEmitScale,
        ScriptNodeKind::NetEmitTransform,
        ScriptNodeKind::NetEmitVertexAnim,
        ScriptNodeKind::NetEmitSpriteAnim,
        ScriptNodeKind::NetEmitMaterial,
        ScriptNodeKind::SendImpulseRpc,
        ScriptNodeKind::PrintLog,
        ScriptNodeKind::FetchUrl,
        ScriptNodeKind::GetHttpResponse,
        // App & Game UI Operations
        ScriptNodeKind::Event(EventKind::OnUiClick),
        ScriptNodeKind::UiOnClickElement,
        ScriptNodeKind::UiOnSwitchToggle,
        ScriptNodeKind::UiOnSliderChange,
        ScriptNodeKind::UiSetText,
        ScriptNodeKind::UiGetText,
        ScriptNodeKind::UiSetSwitch,
        ScriptNodeKind::UiGetSwitch,
        ScriptNodeKind::UiSetSlider,
        ScriptNodeKind::UiGetSlider,
        ScriptNodeKind::UiSetVisible,
        ScriptNodeKind::UiGetVisible,
        ScriptNodeKind::UiSetPosition,
        ScriptNodeKind::UiGetPosition,
        ScriptNodeKind::UiSetFont,
        ScriptNodeKind::UiGetFont,
        ScriptNodeKind::UiSetColor,
    ]
}

pub fn script_node_spec(kind: ScriptNodeKind) -> (&'static str, Vec<PinDef>, Vec<PinDef>) {
    match kind {
        ScriptNodeKind::Comment => (
            "Comment",
            vec![PinDef::input(
                "text",
                PinType::String,
                PinDefault::String("Write a note...".into()),
            )],
            vec![],
        ),
        ScriptNodeKind::Event(EventKind::OnStart) => (
            "Event: OnStart",
            vec![],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::Event(EventKind::LoadedInScene) => (
            "Event: Loaded In Scene",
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
        ScriptNodeKind::Event(EventKind::OnRayHit) => (
            "Event: OnRayHit",
            vec![],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("entity_slot", PinType::Float),
                PinDef::output("world_position", PinType::Vec3),
                PinDef::output("distance", PinType::Float),
            ],
        ),
        ScriptNodeKind::Event(EventKind::OnHover) => (
            "Event: OnHover",
            vec![],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("entity_slot", PinType::Float),
                PinDef::output("world_position", PinType::Vec3),
                PinDef::output("distance", PinType::Float),
                PinDef::output("is_enter", PinType::Bool),
            ],
        ),
        ScriptNodeKind::Event(EventKind::OnUiClick) => (
            "Event: On UI Click",
            vec![],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("element_name", PinType::String),
                PinDef::output("is_checked", PinType::Bool),
                PinDef::output("value", PinType::Float),
            ],
        ),
        ScriptNodeKind::UiOnClickElement => (
            "UI On Click (Element)",
            vec![PinDef::input(
                "element_name",
                PinType::String,
                PinDefault::String("ActionButton".into()),
            )],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("element_name", PinType::String),
                PinDef::output("is_checked", PinType::Bool),
            ],
        ),
        ScriptNodeKind::UiOnSwitchToggle => (
            "UI On Switch Toggle",
            vec![PinDef::input(
                "element_name",
                PinType::String,
                PinDefault::String("SoundSwitch".into()),
            )],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("element_name", PinType::String),
                PinDef::output("is_checked", PinType::Bool),
            ],
        ),
        ScriptNodeKind::UiOnSliderChange => (
            "UI On Slider Change",
            vec![PinDef::input(
                "element_name",
                PinType::String,
                PinDefault::String("Slider".into()),
            )],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("element_name", PinType::String),
                PinDef::output("value", PinType::Float),
            ],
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
                PinDefault::String("models/obj/pyramid.glb".into()),
            )],
            vec![PinDef::output("str", PinType::String)],
        ),
        ScriptNodeKind::ConstTextureAsset => (
            "Texture Asset (assets/)",
            vec![PinDef::input(
                "texture_path",
                PinType::String,
                PinDefault::String("textures/monster-tex/mutant.png".into()),
            )],
            vec![PinDef::output("path", PinType::String)],
        ),
        ScriptNodeKind::ConstGlbAsset => (
            "GLB Model Asset (assets/)",
            vec![PinDef::input(
                "glb_path",
                PinType::String,
                PinDefault::String("models/obj/pyramid.glb".into()),
            )],
            vec![PinDef::output("path", PinType::String)],
        ),
        ScriptNodeKind::ConstPlyAsset => (
            "PLY / Splat Asset (assets/)",
            vec![PinDef::input(
                "ply_path",
                PinType::String,
                PinDefault::String("models/ply/beast.ply".into()),
            )],
            vec![PinDef::output("path", PinType::String)],
        ),
        ScriptNodeKind::ConstBvhAsset => (
            "BVH Anim Asset (assets/)",
            vec![PinDef::input(
                "bvh_path",
                PinType::String,
                PinDefault::String("bvh/example.bvh".into()),
            )],
            vec![PinDef::output("path", PinType::String)],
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
        ScriptNodeKind::StringToNumber => (
            "String To Number",
            vec![PinDef::input("text", PinType::String, PinDefault::String("12.5".into()))],
            vec![PinDef::output("number", PinType::Float), PinDef::output("success", PinType::Bool)],
        ),
        ScriptNodeKind::StringEqual => (
            "String Is Equal",
            vec![PinDef::input("a", PinType::String, PinDefault::String("hello".into())), PinDef::input("b", PinType::String, PinDefault::String("hello".into()))],
            vec![PinDef::output("equal", PinType::Bool)],
        ),
        ScriptNodeKind::StringStartsWith => (
            "String Starts With",
            vec![PinDef::input("text", PinType::String, PinDefault::String("hello world".into())), PinDef::input("prefix", PinType::String, PinDefault::String("hello".into()))],
            vec![PinDef::output("starts_with", PinType::Bool)],
        ),
        ScriptNodeKind::StringReplace => (
            "String Replace",
            vec![PinDef::input("text", PinType::String, PinDefault::String("hello world".into())), PinDef::input("find", PinType::String, PinDefault::String("world".into())), PinDef::input("replace_with", PinType::String, PinDefault::String("there".into()))],
            vec![PinDef::output("result", PinType::String)],
        ),
        ScriptNodeKind::NumberToString => (
            "Number To String",
            vec![
                PinDef::input("number", PinType::Float, PinDefault::Float(12.5)),
                PinDef::input("decimals", PinType::Float, PinDefault::Float(3.0)),
            ],
            vec![PinDef::output("text", PinType::String)],
        ),
        ScriptNodeKind::StringToBool => (
            "String To Bool",
            vec![PinDef::input("text", PinType::String, PinDefault::String("true".into()))],
            vec![PinDef::output("value", PinType::Bool), PinDef::output("success", PinType::Bool)],
        ),
        ScriptNodeKind::BoolToString => (
            "Bool To String",
            vec![PinDef::input("value", PinType::Bool, PinDefault::Bool(true))],
            vec![PinDef::output("text", PinType::String)],
        ),
        ScriptNodeKind::NumberToBool => (
            "Number To Bool",
            vec![PinDef::input("number", PinType::Float, PinDefault::Float(1.0))],
            vec![PinDef::output("value", PinType::Bool)],
        ),
        ScriptNodeKind::BoolToNumber => (
            "Bool To Number",
            vec![PinDef::input("value", PinType::Bool, PinDefault::Bool(true))],
            vec![PinDef::output("number", PinType::Float)],
        ),
        ScriptNodeKind::StringToVec2 => (
            "String To Vec2",
            vec![PinDef::input("text", PinType::String, PinDefault::String("1, 2".into()))],
            vec![PinDef::output("value", PinType::Vec2), PinDef::output("success", PinType::Bool)],
        ),
        ScriptNodeKind::StringToVec3 => (
            "String To Vec3",
            vec![PinDef::input("text", PinType::String, PinDefault::String("1, 2, 3".into()))],
            vec![PinDef::output("value", PinType::Vec3), PinDef::output("success", PinType::Bool)],
        ),
        ScriptNodeKind::StringToVec4 => (
            "String To Vec4",
            vec![PinDef::input("text", PinType::String, PinDefault::String("1, 2, 3, 4".into()))],
            vec![PinDef::output("value", PinType::Vec4), PinDef::output("success", PinType::Bool)],
        ),
        ScriptNodeKind::Vec2ToString => (
            "Vec2 To String",
            vec![PinDef::input("value", PinType::Vec2, PinDefault::Vec2([0.0, 0.0]))],
            vec![PinDef::output("text", PinType::String)],
        ),
        ScriptNodeKind::Vec3ToString => (
            "Vec3 To String",
            vec![PinDef::input("value", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0]))],
            vec![PinDef::output("text", PinType::String)],
        ),
        ScriptNodeKind::Vec4ToString => (
            "Vec4 To String",
            vec![PinDef::input("value", PinType::Vec4, PinDefault::Vec4([0.0, 0.0, 0.0, 1.0]))],
            vec![PinDef::output("text", PinType::String)],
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
                    PinDefault::String("models/obj/pyramid.glb".into()),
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
        ScriptNodeKind::AddPlySplat => (
            "Add PLY / Splat (assets/)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input(
                    "ply_path",
                    PinType::String,
                    PinDefault::String("models/ply/beast.ply".into()),
                ),
                PinDef::input("name", PinType::String, PinDefault::String("PlySplat".into())),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 0.5, 0.0])),
                PinDef::input("rot_deg", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
                PinDef::input("scale", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
                PinDef::input("splat_scale", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("slot", PinType::Float),
            ],
        ),
        ScriptNodeKind::SetSplatScale => (
            "Set Splat Scale",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("splat_scale", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("opacity", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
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
        ScriptNodeKind::SwitchToKinematic => (
            "Physics: Switch To Kinematic",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SwitchToRigidbody => (
            "Physics: Switch To RigidBody",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SwitchToStatic => (
            "Physics: Switch To Static",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::MoveKinematicPhysics => (
            "Physics: Move Kinematic Body",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 3.0, 0.0])),
                PinDef::input(
                    "euler_deg",
                    PinType::Vec3,
                    PinDefault::Vec3([0.0, 0.0, 0.0]),
                ),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::GetPhysicsMotion => (
            "Physics: Get Motion Mode",
            vec![PinDef::input("slot", PinType::Float, PinDefault::Float(0.0))],
            vec![
                PinDef::output("motion(0..2)", PinType::Float),
                PinDef::output("is_kinematic", PinType::Bool),
                PinDef::output("is_rigidbody", PinType::Bool),
            ],
        ),
        ScriptNodeKind::AddKinematicBox => (
            "Add Kinematic AABB (Non-Physics)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("role(0=Box,1=Trig,2=Move)", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("half_ext", PinType::Vec3, PinDefault::Vec3([0.75, 0.75, 0.75])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::KinematicMoveAndSlide => (
            "Kinematic Move & Slide (AABB)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("delta", PinType::Vec3, PinDefault::Vec3([0.05, 0.0, 0.0])),
            ],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("grounded", PinType::Bool),
                PinDef::output("hit_wall", PinType::Bool),
            ],
        ),
        ScriptNodeKind::KinematicRaycast => (
            "Kinematic Raycast AABB",
            vec![
                PinDef::input("origin", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 5.0])),
                PinDef::input("dir", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, -1.0])),
                PinDef::input("max_dist", PinType::Float, PinDefault::Float(25.0)),
            ],
            vec![
                PinDef::output("hit", PinType::Bool),
                PinDef::output("dist", PinType::Float),
                PinDef::output("point", PinType::Vec3),
            ],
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
        ScriptNodeKind::SetPostProcessing => (
            "Activate / Deactivate PostFX",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddFXAA => (
            "Toggle FXAA Anti-Aliasing",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AddMotionBlur => (
            "Toggle Motion Blur",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("strength", PinType::Float, PinDefault::Float(0.5)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetMotionBlurStrength => (
            "Set Motion Blur Strength",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("strength", PinType::Float, PinDefault::Float(0.5)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::ConfigurePostProcessing => (
            "Configure Post-Processing",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("bloom", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("fxaa", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("motion_blur", PinType::Bool, PinDefault::Bool(true)),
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
        ScriptNodeKind::KinematicOverlapCheck => (
            "Kinematic Overlap AABB",
            vec![
                PinDef::input("center", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 0.0])),
                PinDef::input("half_ext", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
                PinDef::input("mask", PinType::Float, PinDefault::Float(7.0)),
            ],
            vec![
                PinDef::output("hit_any", PinType::Bool),
                PinDef::output("count", PinType::Float),
            ],
        ),
        ScriptNodeKind::SetMaterial => (
            "Set PBR Material",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("color", PinType::Vec3, PinDefault::Vec3([0.18, 0.85, 0.96])),
                PinDef::input("alpha", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("metallic", PinType::Float, PinDefault::Float(0.65)),
                PinDef::input("roughness", PinType::Float, PinDefault::Float(0.22)),
                PinDef::input("emissive", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::AttachMorphTarget => (
            "Attach MorphTo Target",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input(
                    "target_shape",
                    PinType::String,
                    PinDefault::String("torus_knot".into()),
                ),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetCameraMode => (
            "Set Camera Mode (Orbit/FPS/Ortho2D)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("mode(0..2)", PinType::Float, PinDefault::Float(2.0)),
                PinDef::input("ortho_height", PinType::Float, PinDefault::Float(12.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SwitchController => (
            "Switch Active Controller",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("controller", PinType::String, PinDefault::String("FirstPerson".into())),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetSpriteAnim => (
            "Set SpriteSheet Anim (2D)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("cols", PinType::Float, PinDefault::Float(8.0)),
                PinDef::input("rows", PinType::Float, PinDefault::Float(4.0)),
                PinDef::input("start_frame", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("frame_count", PinType::Float, PinDefault::Float(8.0)),
                PinDef::input("fps", PinType::Float, PinDefault::Float(10.0)),
                PinDef::input("flip_x", PinType::Bool, PinDefault::Bool(false)),
                PinDef::input("billboard_y", PinType::Bool, PinDefault::Bool(false)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::SetTexture => (
            "Set Texture (assets/)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input(
                    "texture_path",
                    PinType::String,
                    PinDefault::String("textures/monster-tex/mutant.png".into()),
                ),
                PinDef::input("cols", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("rows", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::LoadBvhAnim => (
            "Play BVH Anim (assets/)",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input(
                    "bvh_path",
                    PinType::String,
                    PinDefault::String("bvh/example.bvh".into()),
                ),
                PinDef::input("speed", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("looping", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![
                PinDef::output("exec", PinType::Exec),
                PinDef::output("duration", PinType::Float),
            ],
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
        ScriptNodeKind::NetConnect => (
            "Net Connect Signaling",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input(
                    "url",
                    PinType::String,
                    PinDefault::String("ws://127.0.0.1:9090/ws".into()),
                ),
                PinDef::input("room", PinType::String, PinDefault::String("arena-01".into())),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::FetchUrl => (
            "Fetch URL",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("method", PinType::String, PinDefault::String("GET".into())),
                PinDef::input(
                    "url",
                    PinType::String,
                    PinDefault::String("https://example.com/".into()),
                ),
                PinDef::input("body", PinType::String, PinDefault::String(String::new())),
                PinDef::input(
                    "content_type",
                    PinType::String,
                    PinDefault::String("application/json".into()),
                ),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::GetHttpResponse => (
            "Get HTTP Response",
            vec![],
            vec![
                PinDef::output("status", PinType::Float),
                PinDef::output("response", PinType::String),
                PinDef::output("success", PinType::Bool),
                PinDef::output("completed", PinType::Bool),
            ],
        ),
        ScriptNodeKind::NetGetPeers => (
            "Net Get Peers",
            vec![],
            vec![
                PinDef::output("peers", PinType::Float),
                PinDef::output("connected", PinType::Bool),
            ],
        ),
        ScriptNodeKind::NetActivateFullPosRot => (
            "Net Activate Full Pos+Rot Sync",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("rate_hz", PinType::Float, PinDefault::Float(20.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::NetSetEntitySync => (
            "Net Configure Emit Channels",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("emit_pos", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("emit_rot", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("emit_scale", PinType::Bool, PinDefault::Bool(false)),
                PinDef::input("emit_anim", PinType::Bool, PinDefault::Bool(false)),
                PinDef::input("emit_sprite", PinType::Bool, PinDefault::Bool(false)),
                PinDef::input("emit_material", PinType::Bool, PinDefault::Bool(false)),
                PinDef::input("rate_hz", PinType::Float, PinDefault::Float(20.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::NetEmitPosition => (
            "Net Emit Position Only",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::NetEmitRotation => (
            "Net Emit Rotation Only",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("euler_deg", PinType::Vec3, PinDefault::Vec3([0.0, 45.0, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::NetEmitScale => (
            "Net Emit Scale Only",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("scale", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::NetEmitTransform => (
            "Net Emit Full Pos+Rot",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 1.0, 0.0])),
                PinDef::input("euler_deg", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::NetEmitVertexAnim => (
            "Net Emit Anim State",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("mode(0..5)", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("speed", PinType::Float, PinDefault::Float(2.5)),
                PinDef::input("amp", PinType::Float, PinDefault::Float(0.25)),
                PinDef::input("freq", PinType::Float, PinDefault::Float(2.2)),
                PinDef::input("morph_w", PinType::Float, PinDefault::Float(0.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::NetEmitSpriteAnim => (
            "Net Emit Sprite State",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("enabled", PinType::Bool, PinDefault::Bool(true)),
                PinDef::input("start_frame", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("frame_count", PinType::Float, PinDefault::Float(8.0)),
                PinDef::input("fps", PinType::Float, PinDefault::Float(10.0)),
                PinDef::input("flip_x", PinType::Bool, PinDefault::Bool(false)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::NetEmitMaterial => (
            "Net Emit Material Change",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("slot", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("color", PinType::Vec3, PinDefault::Vec3([0.95, 0.35, 0.25])),
                PinDef::input("alpha", PinType::Float, PinDefault::Float(1.0)),
                PinDef::input("metallic", PinType::Float, PinDefault::Float(0.5)),
                PinDef::input("roughness", PinType::Float, PinDefault::Float(0.25)),
                PinDef::input("emissive", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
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
        ScriptNodeKind::UiSetText => (
            "UI Set Text",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("name", PinType::String, PinDefault::String("Button1".into())),
                PinDef::input("text", PinType::String, PinDefault::String("Click Me".into())),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::UiGetText => (
            "UI Get Text",
            vec![
                PinDef::input("name", PinType::String, PinDefault::String("Label1".into())),
            ],
            vec![PinDef::output("text", PinType::String)],
        ),
        ScriptNodeKind::UiSetSwitch => (
            "UI Set Switch",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("name", PinType::String, PinDefault::String("Switch1".into())),
                PinDef::input("checked", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::UiGetSwitch => (
            "UI Get Switch",
            vec![
                PinDef::input("name", PinType::String, PinDefault::String("Switch1".into())),
            ],
            vec![PinDef::output("checked", PinType::Bool)],
        ),
        ScriptNodeKind::UiSetSlider => (
            "UI Set Slider",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("name", PinType::String, PinDefault::String("Slider".into())),
                PinDef::input("value", PinType::Float, PinDefault::Float(0.5)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::UiGetSlider => (
            "UI Get Slider",
            vec![
                PinDef::input("name", PinType::String, PinDefault::String("Slider".into())),
            ],
            vec![PinDef::output("value", PinType::Float)],
        ),
        ScriptNodeKind::UiSetVisible => (
            "UI Set Visible",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("name", PinType::String, PinDefault::String("Panel1".into())),
                PinDef::input("visible", PinType::Bool, PinDefault::Bool(true)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::UiGetVisible => (
            "UI Get Visible",
            vec![
                PinDef::input("name", PinType::String, PinDefault::String("Panel1".into())),
            ],
            vec![PinDef::output("visible", PinType::Bool)],
        ),
        ScriptNodeKind::UiSetPosition => (
            "UI Set Position",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("name", PinType::String, PinDefault::String("Panel1".into())),
                PinDef::input("x", PinType::Float, PinDefault::Float(20.0)),
                PinDef::input("y", PinType::Float, PinDefault::Float(20.0)),
                PinDef::input("w", PinType::Float, PinDefault::Float(200.0)),
                PinDef::input("h", PinType::Float, PinDefault::Float(100.0)),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::UiGetPosition => (
            "UI Get Position",
            vec![
                PinDef::input("name", PinType::String, PinDefault::String("Panel1".into())),
            ],
            vec![
                PinDef::output("x", PinType::Float),
                PinDef::output("y", PinType::Float),
                PinDef::output("w", PinType::Float),
                PinDef::output("h", PinType::Float),
            ],
        ),
        ScriptNodeKind::UiSetFont => (
            "UI Set Font",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("name", PinType::String, PinDefault::String("Label1".into())),
                PinDef::input("size", PinType::Float, PinDefault::Float(16.0)),
                PinDef::input("color", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
            ],
            vec![PinDef::output("exec", PinType::Exec)],
        ),
        ScriptNodeKind::UiGetFont => (
            "UI Get Font",
            vec![
                PinDef::input("name", PinType::String, PinDefault::String("Label1".into())),
            ],
            vec![
                PinDef::output("size", PinType::Float),
                PinDef::output("color", PinType::Vec3),
            ],
        ),
        ScriptNodeKind::UiSetColor => (
            "UI Set Color",
            vec![
                PinDef::input_exec("exec"),
                PinDef::input("name", PinType::String, PinDefault::String("Panel1".into())),
                PinDef::input("bg_color", PinType::Vec3, PinDefault::Vec3([0.15, 0.17, 0.22])),
                PinDef::input("border_color", PinType::Vec3, PinDefault::Vec3([0.3, 0.35, 0.45])),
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
        n.inputs[1].default_value = PinDefault::String("models/obj/pyramid.glb".into());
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

pub fn create_subscript_graph(_owner_name: &str, _is_controller: bool) -> NodeGraph<ScriptNodeKind> {
    let mut g = NodeGraph::new();
    let _loaded = add_script_node(
        &mut g,
        ScriptNodeKind::Event(EventKind::LoadedInScene),
        [60.0, 60.0],
    );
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

fn alloc_reg(next_reg: &mut u16) -> u16 {
    let r = *next_reg;
    *next_reg = (*next_reg).saturating_add(1);
    r
}

pub fn compile_visual_script(
    graph: &NodeGraph<ScriptNodeKind>,
) -> Result<CompiledProgram, GraphError> {
    let order = graph.topological_order()?;
    let mut reg_map: HashMap<(NodeId, usize), u16> = HashMap::new();
    let mut next_reg: u16 = 0;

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
            ScriptNodeKind::Event(EventKind::OnRayHit) => {
                let dst_entity = alloc_reg(&mut next_reg);
                let dst_position = alloc_reg(&mut next_reg);
                let dst_distance = alloc_reg(&mut next_reg);
                let dst_is_enter = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetPointerHit {
                    dst_entity,
                    dst_position,
                    dst_distance,
                    dst_is_enter,
                });
                reg_map.insert((*id, 1), dst_entity);
                reg_map.insert((*id, 2), dst_position);
                reg_map.insert((*id, 3), dst_distance);
            }
            ScriptNodeKind::Event(EventKind::OnHover) => {
                let dst_entity = alloc_reg(&mut next_reg);
                let dst_position = alloc_reg(&mut next_reg);
                let dst_distance = alloc_reg(&mut next_reg);
                let dst_is_enter = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetPointerHit {
                    dst_entity,
                    dst_position,
                    dst_distance,
                    dst_is_enter,
                });
                reg_map.insert((*id, 1), dst_entity);
                reg_map.insert((*id, 2), dst_position);
                reg_map.insert((*id, 3), dst_distance);
                reg_map.insert((*id, 4), dst_is_enter);
            }
            ScriptNodeKind::Event(EventKind::OnUiClick) => {
                let dst_name = alloc_reg(&mut next_reg);
                let dst_checked = alloc_reg(&mut next_reg);
                let dst_value = alloc_reg(&mut next_reg);
                let dst_kind = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetLastUiEventEx {
                    dst_name,
                    dst_checked,
                    dst_value,
                    dst_kind,
                });
                reg_map.insert((*id, 1), dst_name);
                reg_map.insert((*id, 2), dst_checked);
                reg_map.insert((*id, 3), dst_value);
            }
            ScriptNodeKind::UiOnClickElement
            | ScriptNodeKind::UiOnSwitchToggle
            | ScriptNodeKind::UiOnSliderChange => {
                let dst_name = alloc_reg(&mut next_reg);
                let dst_checked = alloc_reg(&mut next_reg);
                let dst_value = alloc_reg(&mut next_reg);
                let dst_kind = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetLastUiEventEx {
                    dst_name,
                    dst_checked,
                    dst_value,
                    dst_kind,
                });
                reg_map.insert((*id, 1), dst_name);
                if matches!(node.kind, ScriptNodeKind::UiOnSliderChange) {
                    reg_map.insert((*id, 2), dst_value);
                } else {
                    reg_map.insert((*id, 2), dst_checked);
                }
            }
            ScriptNodeKind::ConstFloat
            | ScriptNodeKind::ConstVec3
            | ScriptNodeKind::ConstBool
            | ScriptNodeKind::ConstString
            | ScriptNodeKind::ConstTextureAsset
            | ScriptNodeKind::ConstGlbAsset
            | ScriptNodeKind::ConstPlyAsset
            | ScriptNodeKind::ConstBvhAsset => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                reg_map.insert((*id, 0), src);
            }
            ScriptNodeKind::Time => {
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::LoadTime { dst });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::DeltaTime => {
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::LoadDeltaTime { dst });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetSceneObject => {
                let name_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_slot = alloc_reg(&mut next_reg);
                let dst_found = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetSceneObject {
                    dst_slot,
                    dst_found,
                    name_reg,
                });
                reg_map.insert((*id, 0), dst_slot);
                reg_map.insert((*id, 1), dst_found);
            }
            ScriptNodeKind::GetEntityCount => {
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetEntityCount { dst });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetPosition => {
                let slot_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetPosition { dst, slot_reg });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetRotation => {
                let slot_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_deg = alloc_reg(&mut next_reg);
                let dst_rad = alloc_reg(&mut next_reg);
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
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetScale { dst, slot_reg });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetCameraPosition => {
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetCameraPosition { dst });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::GetSunIntensity => {
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetSunIntensity { dst });
                reg_map.insert((*id, 0), dst);
            }
            // Pre-allocate spawn output slot registers so downstream or cross-event nodes can reference them
            ScriptNodeKind::AddMesh
            | ScriptNodeKind::AddGlb
            | ScriptNodeKind::AddPlySplat
            | ScriptNodeKind::AddJsonTerrain
            | ScriptNodeKind::LoadBvhAnim => {
                let dst_slot = alloc_reg(&mut next_reg);
                reg_map.insert((*id, 1), dst_slot);
            }
            ScriptNodeKind::KinematicMoveAndSlide => {
                let dst_grounded = alloc_reg(&mut next_reg);
                let dst_hit_wall = alloc_reg(&mut next_reg);
                reg_map.insert((*id, 1), dst_grounded);
                reg_map.insert((*id, 2), dst_hit_wall);
            }
            ScriptNodeKind::GetPhysicsMotion => {
                let slot_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_motion = alloc_reg(&mut next_reg);
                let dst_is_kinematic = alloc_reg(&mut next_reg);
                let dst_is_rigidbody = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::PhysicsGetMotion {
                    dst_motion,
                    dst_is_kinematic,
                    dst_is_rigidbody,
                    slot_reg,
                });
                reg_map.insert((*id, 0), dst_motion);
                reg_map.insert((*id, 1), dst_is_kinematic);
                reg_map.insert((*id, 2), dst_is_rigidbody);
            }
            ScriptNodeKind::KinematicRaycast => {
                let origin_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dir_reg = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let max_dist_reg = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                let dst_hit = alloc_reg(&mut next_reg);
                let dst_dist = alloc_reg(&mut next_reg);
                let dst_point = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::KinematicRaycast {
                    dst_hit,
                    dst_dist,
                    dst_point,
                    origin_reg,
                    dir_reg,
                    max_dist_reg,
                });
                reg_map.insert((*id, 0), dst_hit);
                reg_map.insert((*id, 1), dst_dist);
                reg_map.insert((*id, 2), dst_point);
            }
            ScriptNodeKind::KinematicOverlapCheck => {
                let center_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let half_extents_reg = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let mask_reg = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                let dst_hit = alloc_reg(&mut next_reg);
                let dst_count = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::KinematicOverlapCheck {
                    dst_hit,
                    dst_count,
                    center_reg,
                    half_extents_reg,
                    mask_reg,
                });
                reg_map.insert((*id, 0), dst_hit);
                reg_map.insert((*id, 1), dst_count);
            }
            ScriptNodeKind::NetGetPeers => {
                let dst_peers = alloc_reg(&mut next_reg);
                let dst_connected = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::NetGetPeers {
                    dst_peers,
                    dst_connected,
                });
                reg_map.insert((*id, 0), dst_peers);
                reg_map.insert((*id, 1), dst_connected);
            }
            ScriptNodeKind::GetHttpResponse => {
                let dst_status = alloc_reg(&mut next_reg);
                let dst_body = alloc_reg(&mut next_reg);
                let dst_success = alloc_reg(&mut next_reg);
                let dst_completed = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::GetHttpResponse {
                    dst_status,
                    dst_body,
                    dst_success,
                    dst_completed,
                });
                reg_map.insert((*id, 0), dst_status);
                reg_map.insert((*id, 1), dst_body);
                reg_map.insert((*id, 2), dst_success);
                reg_map.insert((*id, 3), dst_completed);
            }
            ScriptNodeKind::Add => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Add { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Sub => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Sub { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Mul => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Mul { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Div => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Div { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Sin => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Sin { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Cos => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Cos { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Abs => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Abs { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Min => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Min { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Max => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Max { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Clamp => {
                let x = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let min = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let max = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Clamp { dst, x, min, max });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Lerp => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let t = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Lerp { dst, a, b, t });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::ComposeVec3 => {
                let x = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let y = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let z = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::ComposeVec3 { dst, x, y, z });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::SplitVec3 => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_x = alloc_reg(&mut next_reg);
                let dst_y = alloc_reg(&mut next_reg);
                let dst_z = alloc_reg(&mut next_reg);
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
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Dot { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Cross => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Cross { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Normalize => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Normalize { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Length => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Length { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Distance => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Distance { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::StringToNumber => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                let success = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::StringToNumber { dst, success, src });
                reg_map.insert((*id, 0), dst);
                reg_map.insert((*id, 1), success);
            }
            ScriptNodeKind::StringEqual | ScriptNodeKind::StringStartsWith | ScriptNodeKind::StringReplace => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                match node.kind {
                    ScriptNodeKind::StringEqual => data_ops.push(OpCode::StringEqual { dst, a, b }),
                    ScriptNodeKind::StringStartsWith => data_ops.push(OpCode::StringStartsWith { dst, text: a, prefix: b }),
                    ScriptNodeKind::StringReplace => {
                        let replacement = resolve(2, &reg_map, &mut next_reg, &mut data_ops);
                        data_ops.push(OpCode::StringReplace { dst, text: a, find: b, replacement });
                    }
                    _ => unreachable!(),
                }
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::NumberToString => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let decimals = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::NumberToString { dst, src, decimals });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::StringToBool => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                let success = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::StringToBool { dst, success, src });
                reg_map.insert((*id, 0), dst);
                reg_map.insert((*id, 1), success);
            }
            ScriptNodeKind::BoolToString => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::BoolToString { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::NumberToBool => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::NumberToBool { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::BoolToNumber => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::BoolToNumber { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::StringToVec2 => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                let success = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::StringToVec2 { dst, success, src });
                reg_map.insert((*id, 0), dst);
                reg_map.insert((*id, 1), success);
            }
            ScriptNodeKind::StringToVec3 => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                let success = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::StringToVec3 { dst, success, src });
                reg_map.insert((*id, 0), dst);
                reg_map.insert((*id, 1), success);
            }
            ScriptNodeKind::StringToVec4 => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                let success = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::StringToVec4 { dst, success, src });
                reg_map.insert((*id, 0), dst);
                reg_map.insert((*id, 1), success);
            }
            ScriptNodeKind::Vec2ToString => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Vec2ToString { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Vec3ToString => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Vec3ToString { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Vec4ToString => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Vec4ToString { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::CmpGt => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::CmpGt { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::CmpLt => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::CmpLt { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::CmpEq => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::CmpEq { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::And => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::And { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Or => {
                let a = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let b = resolve(1, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Or { dst, a, b });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::Not => {
                let src = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::Not { dst, src });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::UiGetText => {
                let name_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::UiGetText { dst, name_reg });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::UiGetSwitch => {
                let name_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::UiGetSwitch { dst, name_reg });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::UiGetSlider => {
                let name_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::UiGetSlider { dst, name_reg });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::UiGetVisible => {
                let name_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::UiGetVisible { dst, name_reg });
                reg_map.insert((*id, 0), dst);
            }
            ScriptNodeKind::UiGetPosition => {
                let name_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_x = alloc_reg(&mut next_reg);
                let dst_y = alloc_reg(&mut next_reg);
                let dst_w = alloc_reg(&mut next_reg);
                let dst_h = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::UiGetPosition {
                    dst_x,
                    dst_y,
                    dst_w,
                    dst_h,
                    name_reg,
                });
                reg_map.insert((*id, 0), dst_x);
                reg_map.insert((*id, 1), dst_y);
                reg_map.insert((*id, 2), dst_w);
                reg_map.insert((*id, 3), dst_h);
            }
            ScriptNodeKind::UiGetFont => {
                let name_reg = resolve(0, &reg_map, &mut next_reg, &mut data_ops);
                let dst_size = alloc_reg(&mut next_reg);
                let dst_color = alloc_reg(&mut next_reg);
                data_ops.push(OpCode::UiGetFont {
                    dst_size,
                    dst_color,
                    name_reg,
                });
                reg_map.insert((*id, 0), dst_size);
                reg_map.insert((*id, 1), dst_color);
            }
            _ => {}
        }
    }

    let ui_match_cond_reg = alloc_reg(&mut next_reg);
    let mut action_consts: Vec<OpCode> = Vec::new();
    let mut resolve_action_input = |node_id: NodeId, pin_idx: usize| -> u16 {
        if let Some(edge) = graph.input_source(node_id, pin_idx) {
            if let Some(&r) = reg_map.get(&(edge.from_node, edge.from_pin)) {
                return r;
            }
        }
        let r = alloc_reg(&mut next_reg);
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
        for root in roots {
            let mut visited = HashSet::new();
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
    let ray_hit_chain = collect_chain(EventKind::OnRayHit, &mut resolve_action_input, &reg_map);
    let hover_chain = collect_chain(EventKind::OnHover, &mut resolve_action_input, &reg_map);
    let loaded_in_scene_chain =
        collect_chain(EventKind::LoadedInScene, &mut resolve_action_input, &reg_map);
    let mut ui_click_chain =
        collect_chain(EventKind::OnUiClick, &mut resolve_action_input, &reg_map);

    let targeted_ui_roots: Vec<(NodeId, u8)> = graph
        .nodes
        .iter()
        .filter_map(|n| match n.kind {
            ScriptNodeKind::UiOnClickElement => Some((n.id, 1)),
            ScriptNodeKind::UiOnSwitchToggle => Some((n.id, 2)),
            ScriptNodeKind::UiOnSliderChange => Some((n.id, 3)),
            _ => None,
        })
        .collect();
    for (root, kind_filter) in targeted_ui_roots {
        let targets = graph.exec_targets(root, 0);
        if targets.is_empty() {
            continue;
        }
        let expected_name_reg = resolve_action_input(root, 0);
        ui_click_chain.push(OpCode::UiEventMatch {
            dst_matched: ui_match_cond_reg,
            expected_name_reg,
            kind_filter,
        });
        let jmp_skip_idx = ui_click_chain.len();
        ui_click_chain.push(OpCode::JumpIfFalse {
            cond: ui_match_cond_reg,
            target_ip: 0,
        });
        let mut visited = HashSet::new();
        for next_id in targets {
            emit_exec_node(
                graph,
                next_id,
                &mut resolve_action_input,
                &reg_map,
                &mut ui_click_chain,
                &mut visited,
            );
        }
        let skip_target = ui_click_chain.len();
        if let OpCode::JumpIfFalse { target_ip, .. } = &mut ui_click_chain[jmp_skip_idx] {
            *target_ip = skip_target;
        }
    }

    let finalize_chain = |mut chain: Vec<OpCode>| -> Vec<OpCode> {
        if chain.is_empty() {
            return Vec::new();
        }
        let prelude_len = data_ops.len() + action_consts.len();
        for op in &mut chain {
            match op {
                OpCode::JumpIfFalse { target_ip, .. } | OpCode::Jump { target_ip } => {
                    *target_ip += prelude_len;
                }
                _ => {}
            }
        }
        let mut ops = Vec::with_capacity(prelude_len + chain.len() + 1);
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
        on_ray_hit: finalize_chain(ray_hit_chain),
        on_hover: finalize_chain(hover_chain),
        loaded_in_scene: finalize_chain(loaded_in_scene_chain),
        on_ui_click: finalize_chain(ui_click_chain),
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
        ScriptNodeKind::AddPlySplat => {
            let dst_slot = reg_map.get(&(node_id, 1)).copied().unwrap_or(0);
            let path_reg = resolve_in(node_id, 1);
            let name_reg = resolve_in(node_id, 2);
            let pos_reg = resolve_in(node_id, 3);
            let rot_deg_reg = resolve_in(node_id, 4);
            let scale_reg = resolve_in(node_id, 5);
            let splat_scale_reg = resolve_in(node_id, 6);
            ops.push(OpCode::AddPlySplat {
                dst_slot,
                path_reg,
                name_reg,
                pos_reg,
                rot_deg_reg,
                scale_reg,
                splat_scale_reg,
            });
        }
        ScriptNodeKind::SetSplatScale => {
            let slot_reg = resolve_in(node_id, 1);
            let splat_scale_reg = resolve_in(node_id, 2);
            let opacity_scale_reg = resolve_in(node_id, 3);
            ops.push(OpCode::SetSplatScale {
                slot_reg,
                splat_scale_reg,
                opacity_scale_reg,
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
        ScriptNodeKind::SwitchToKinematic => {
            let slot_reg = resolve_in(node_id, 1);
            ops.push(OpCode::PhysicsSwitchToKinematic { slot_reg });
        }
        ScriptNodeKind::SwitchToRigidbody => {
            let slot_reg = resolve_in(node_id, 1);
            ops.push(OpCode::PhysicsSwitchToRigidbody { slot_reg });
        }
        ScriptNodeKind::SwitchToStatic => {
            let slot_reg = resolve_in(node_id, 1);
            ops.push(OpCode::PhysicsSwitchToStatic { slot_reg });
        }
        ScriptNodeKind::MoveKinematicPhysics => {
            let slot_reg = resolve_in(node_id, 1);
            let pos_reg = resolve_in(node_id, 2);
            let euler_deg_reg = resolve_in(node_id, 3);
            ops.push(OpCode::PhysicsMoveKinematic {
                slot_reg,
                pos_reg,
                euler_deg_reg,
            });
        }
        ScriptNodeKind::AddKinematicBox => {
            let slot_reg = resolve_in(node_id, 1);
            let role_reg = resolve_in(node_id, 2);
            let half_extents_reg = resolve_in(node_id, 3);
            ops.push(OpCode::AddKinematicBox {
                slot_reg,
                role_reg,
                half_extents_reg,
            });
        }
        ScriptNodeKind::KinematicMoveAndSlide => {
            let dst_grounded = reg_map.get(&(node_id, 1)).copied().unwrap_or(0);
            let dst_hit_wall = reg_map.get(&(node_id, 2)).copied().unwrap_or(0);
            let slot_reg = resolve_in(node_id, 1);
            let delta_reg = resolve_in(node_id, 2);
            ops.push(OpCode::KinematicMoveAndSlide {
                dst_grounded,
                dst_hit_wall,
                slot_reg,
                delta_reg,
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
        ScriptNodeKind::SetPostProcessing => {
            let enabled_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetPostProcessing { enabled_reg });
        }
        ScriptNodeKind::AddFXAA => {
            let enabled_reg = resolve_in(node_id, 1);
            ops.push(OpCode::AddFXAA { enabled_reg });
        }
        ScriptNodeKind::AddMotionBlur => {
            let enabled_reg = resolve_in(node_id, 1);
            let strength_reg = resolve_in(node_id, 2);
            ops.push(OpCode::AddMotionBlur {
                enabled_reg,
                strength_reg,
            });
        }
        ScriptNodeKind::SetMotionBlurStrength => {
            let strength_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SetMotionBlurStrength { strength_reg });
        }
        ScriptNodeKind::ConfigurePostProcessing => {
            let enabled_reg = resolve_in(node_id, 1);
            let bloom_reg = resolve_in(node_id, 2);
            let fxaa_reg = resolve_in(node_id, 3);
            let motion_blur_reg = resolve_in(node_id, 4);
            ops.push(OpCode::ConfigurePostProcessing {
                enabled_reg,
                bloom_reg,
                fxaa_reg,
                motion_blur_reg,
            });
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
        ScriptNodeKind::SetMaterial => {
            let slot_reg = resolve_in(node_id, 1);
            let color_reg = resolve_in(node_id, 2);
            let alpha_reg = resolve_in(node_id, 3);
            let metallic_reg = resolve_in(node_id, 4);
            let roughness_reg = resolve_in(node_id, 5);
            let emissive_reg = resolve_in(node_id, 6);
            ops.push(OpCode::SetMaterial {
                slot_reg,
                color_reg,
                alpha_reg,
                metallic_reg,
                roughness_reg,
                emissive_reg,
            });
        }
        ScriptNodeKind::AttachMorphTarget => {
            let slot_reg = resolve_in(node_id, 1);
            let target_shape_reg = resolve_in(node_id, 2);
            ops.push(OpCode::AttachMorphTarget {
                slot_reg,
                target_shape_reg,
            });
        }
        ScriptNodeKind::SetCameraMode => {
            let mode_reg = resolve_in(node_id, 1);
            let ortho_height_reg = resolve_in(node_id, 2);
            ops.push(OpCode::SetCameraMode {
                mode_reg,
                ortho_height_reg,
            });
        }
        ScriptNodeKind::SwitchController => {
            let controller_reg = resolve_in(node_id, 1);
            ops.push(OpCode::SwitchController { controller_reg });
        }
        ScriptNodeKind::SetSpriteAnim => {
            let slot_reg = resolve_in(node_id, 1);
            let enabled_reg = resolve_in(node_id, 2);
            let cols_reg = resolve_in(node_id, 3);
            let rows_reg = resolve_in(node_id, 4);
            let start_frame_reg = resolve_in(node_id, 5);
            let frame_count_reg = resolve_in(node_id, 6);
            let fps_reg = resolve_in(node_id, 7);
            let flip_x_reg = resolve_in(node_id, 8);
            let billboard_y_reg = resolve_in(node_id, 9);
            ops.push(OpCode::SetSpriteAnim {
                slot_reg,
                enabled_reg,
                cols_reg,
                rows_reg,
                start_frame_reg,
                frame_count_reg,
                fps_reg,
                flip_x_reg,
                billboard_y_reg,
            });
        }
        ScriptNodeKind::SetTexture => {
            let slot_reg = resolve_in(node_id, 1);
            let path_reg = resolve_in(node_id, 2);
            let cols_reg = resolve_in(node_id, 3);
            let rows_reg = resolve_in(node_id, 4);
            ops.push(OpCode::SetTexture {
                slot_reg,
                path_reg,
                cols_reg,
                rows_reg,
            });
        }
        ScriptNodeKind::LoadBvhAnim => {
            let dst_duration = reg_map.get(&(node_id, 1)).copied().unwrap_or(0);
            let slot_reg = resolve_in(node_id, 1);
            let path_reg = resolve_in(node_id, 2);
            let speed_reg = resolve_in(node_id, 3);
            let looping_reg = resolve_in(node_id, 4);
            ops.push(OpCode::LoadBvhAnim {
                dst_duration,
                slot_reg,
                path_reg,
                speed_reg,
                looping_reg,
            });
        }
        ScriptNodeKind::NetConnect => {
            let url_reg = resolve_in(node_id, 1);
            let room_reg = resolve_in(node_id, 2);
            ops.push(OpCode::NetConnect { url_reg, room_reg });
        }
        ScriptNodeKind::FetchUrl => {
            let method_reg = resolve_in(node_id, 1);
            let url_reg = resolve_in(node_id, 2);
            let body_reg = resolve_in(node_id, 3);
            let content_type_reg = resolve_in(node_id, 4);
            ops.push(OpCode::FetchUrl {
                method_reg,
                url_reg,
                body_reg,
                content_type_reg,
            });
        }
        ScriptNodeKind::NetActivateFullPosRot => {
            let slot_reg = resolve_in(node_id, 1);
            let enabled_reg = resolve_in(node_id, 2);
            let rate_hz_reg = resolve_in(node_id, 3);
            ops.push(OpCode::NetActivateFullPosRot {
                slot_reg,
                enabled_reg,
                rate_hz_reg,
            });
        }
        ScriptNodeKind::NetSetEntitySync => {
            let slot_reg = resolve_in(node_id, 1);
            let pos_reg = resolve_in(node_id, 2);
            let rot_reg = resolve_in(node_id, 3);
            let scale_reg = resolve_in(node_id, 4);
            let anim_reg = resolve_in(node_id, 5);
            let sprite_reg = resolve_in(node_id, 6);
            let material_reg = resolve_in(node_id, 7);
            let rate_hz_reg = resolve_in(node_id, 8);
            ops.push(OpCode::NetSetEntitySync {
                slot_reg,
                pos_reg,
                rot_reg,
                scale_reg,
                anim_reg,
                sprite_reg,
                material_reg,
                rate_hz_reg,
            });
        }
        ScriptNodeKind::NetEmitPosition => {
            let slot_reg = resolve_in(node_id, 1);
            let pos_reg = resolve_in(node_id, 2);
            ops.push(OpCode::NetEmitPosition { slot_reg, pos_reg });
        }
        ScriptNodeKind::NetEmitRotation => {
            let slot_reg = resolve_in(node_id, 1);
            let euler_deg_reg = resolve_in(node_id, 2);
            ops.push(OpCode::NetEmitRotation {
                slot_reg,
                euler_deg_reg,
            });
        }
        ScriptNodeKind::NetEmitScale => {
            let slot_reg = resolve_in(node_id, 1);
            let scale_reg = resolve_in(node_id, 2);
            ops.push(OpCode::NetEmitScale {
                slot_reg,
                scale_reg,
            });
        }
        ScriptNodeKind::NetEmitTransform => {
            let slot_reg = resolve_in(node_id, 1);
            let pos_reg = resolve_in(node_id, 2);
            let euler_deg_reg = resolve_in(node_id, 3);
            ops.push(OpCode::NetEmitTransform {
                slot_reg,
                pos_reg,
                euler_deg_reg,
            });
        }
        ScriptNodeKind::NetEmitVertexAnim => {
            let slot_reg = resolve_in(node_id, 1);
            let mode_reg = resolve_in(node_id, 2);
            let speed_reg = resolve_in(node_id, 3);
            let amp_reg = resolve_in(node_id, 4);
            let freq_reg = resolve_in(node_id, 5);
            let morph_weight_reg = resolve_in(node_id, 6);
            ops.push(OpCode::NetEmitVertexAnim {
                slot_reg,
                mode_reg,
                speed_reg,
                amp_reg,
                freq_reg,
                morph_weight_reg,
            });
        }
        ScriptNodeKind::NetEmitSpriteAnim => {
            let slot_reg = resolve_in(node_id, 1);
            let enabled_reg = resolve_in(node_id, 2);
            let start_frame_reg = resolve_in(node_id, 3);
            let frame_count_reg = resolve_in(node_id, 4);
            let fps_reg = resolve_in(node_id, 5);
            let flip_x_reg = resolve_in(node_id, 6);
            ops.push(OpCode::NetEmitSpriteAnim {
                slot_reg,
                enabled_reg,
                start_frame_reg,
                frame_count_reg,
                fps_reg,
                flip_x_reg,
            });
        }
        ScriptNodeKind::NetEmitMaterial => {
            let slot_reg = resolve_in(node_id, 1);
            let color_reg = resolve_in(node_id, 2);
            let alpha_reg = resolve_in(node_id, 3);
            let metallic_reg = resolve_in(node_id, 4);
            let roughness_reg = resolve_in(node_id, 5);
            let emissive_reg = resolve_in(node_id, 6);
            ops.push(OpCode::NetEmitMaterial {
                slot_reg,
                color_reg,
                alpha_reg,
                metallic_reg,
                roughness_reg,
                emissive_reg,
            });
        }
        ScriptNodeKind::PrintLog => {
            let msg_reg = resolve_in(node_id, 1);
            let val_reg = resolve_in(node_id, 2);
            ops.push(OpCode::PrintLog { msg_reg, val_reg });
        }
        ScriptNodeKind::UiSetText => {
            let name_reg = resolve_in(node_id, 1);
            let text_reg = resolve_in(node_id, 2);
            ops.push(OpCode::UiSetText { name_reg, text_reg });
        }
        ScriptNodeKind::UiSetSwitch => {
            let name_reg = resolve_in(node_id, 1);
            let val_reg = resolve_in(node_id, 2);
            ops.push(OpCode::UiSetSwitch { name_reg, val_reg });
        }
        ScriptNodeKind::UiSetSlider => {
            let name_reg = resolve_in(node_id, 1);
            let val_reg = resolve_in(node_id, 2);
            ops.push(OpCode::UiSetSlider { name_reg, val_reg });
        }
        ScriptNodeKind::UiSetVisible => {
            let name_reg = resolve_in(node_id, 1);
            let val_reg = resolve_in(node_id, 2);
            ops.push(OpCode::UiSetVisible { name_reg, val_reg });
        }
        ScriptNodeKind::UiSetPosition => {
            let name_reg = resolve_in(node_id, 1);
            let x_reg = resolve_in(node_id, 2);
            let y_reg = resolve_in(node_id, 3);
            let w_reg = resolve_in(node_id, 4);
            let h_reg = resolve_in(node_id, 5);
            ops.push(OpCode::UiSetPosition {
                name_reg,
                x_reg,
                y_reg,
                w_reg,
                h_reg,
            });
        }
        ScriptNodeKind::UiSetFont => {
            let name_reg = resolve_in(node_id, 1);
            let size_reg = resolve_in(node_id, 2);
            let color_reg = resolve_in(node_id, 3);
            ops.push(OpCode::UiSetFont {
                name_reg,
                size_reg,
                color_reg,
            });
        }
        ScriptNodeKind::UiSetColor => {
            let name_reg = resolve_in(node_id, 1);
            let bg_reg = resolve_in(node_id, 2);
            let border_reg = resolve_in(node_id, 3);
            ops.push(OpCode::UiSetColor {
                name_reg,
                bg_reg,
                border_reg,
            });
        }
        _ => {}
    }

    for next_id in graph.exec_targets(node_id, 0) {
        emit_exec_node(graph, next_id, resolve_in, reg_map, ops, visited);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_vm::{EngineScriptHost, ScriptVm};

    struct MockHost {
        sun_intensity: f32,
    }

    impl EngineScriptHost for MockHost {
        fn time_sec(&self) -> f32 {
            1.0
        }
        fn delta_time(&self) -> f32 {
            1.0 / 60.0
        }
        fn rotate_entity(&mut self, _slot: usize, _axis: Vec3, _angle_rad: f32) {}
        fn apply_impulse(&mut self, _slot: usize, _impulse: Vec3) {}
        fn set_sun_intensity(&mut self, intensity: f32) {
            self.sun_intensity = intensity;
        }
    }

    #[test]
    fn topological_sort_is_deterministic_and_detects_cycles() {
        let g = demo_visual_script();
        let first = g.topological_order().expect("acyclic demo script");
        for _ in 0..8 {
            assert_eq!(g.topological_order().expect("acyclic"), first);
        }

        let mut cyclic = NodeGraph::new();
        let a = add_script_node(&mut cyclic, ScriptNodeKind::Add, [0.0, 0.0]);
        let b = add_script_node(&mut cyclic, ScriptNodeKind::Mul, [100.0, 0.0]);
        cyclic.connect(a, 0, b, 0).unwrap();
        cyclic.connect(b, 0, a, 0).unwrap();
        assert!(cyclic.topological_order().is_err());
    }

    #[test]
    fn compile_and_execute_visual_script_program() {
        let mut g = NodeGraph::new();
        let tick = add_script_node(&mut g, ScriptNodeKind::Event(EventKind::OnTick), [0.0, 0.0]);
        let c = add_script_node(&mut g, ScriptNodeKind::ConstFloat, [0.0, 100.0]);
        if let Some(n) = g.node_mut(c) {
            n.inputs[0].default_value = PinDefault::Float(3.5);
        }
        let add = add_script_node(&mut g, ScriptNodeKind::Add, [120.0, 100.0]);
        if let Some(n) = g.node_mut(add) {
            n.inputs[1].default_value = PinDefault::Float(4.0);
        }
        let set_sun = add_script_node(&mut g, ScriptNodeKind::SetLightIntensity, [240.0, 0.0]);
        g.connect(tick, 0, set_sun, 0).unwrap();
        g.connect(c, 0, add, 0).unwrap();
        g.connect(add, 0, set_sun, 1).unwrap();

        let prog = compile_visual_script(&g).expect("compile graph");
        let mut vm = ScriptVm::new();
        let mut host = MockHost { sun_intensity: 0.0 };
        vm.execute(&prog, EventKind::OnTick, &mut host);
        assert!((host.sun_intensity - 7.5).abs() < 1e-5);
    }

    #[test]
    fn compile_and_execute_ui_script() {
        struct UiMockHost {
            last_text: String,
        }
        impl EngineScriptHost for UiMockHost {
            fn time_sec(&self) -> f32 { 0.0 }
            fn delta_time(&self) -> f32 { 1.0 / 60.0 }
            fn rotate_entity(&mut self, _slot: usize, _axis: Vec3, _angle_rad: f32) {}
            fn apply_impulse(&mut self, _slot: usize, _impulse: Vec3) {}
            fn set_sun_intensity(&mut self, _intensity: f32) {}
            fn get_last_ui_event(&self) -> (String, bool) {
                ("BtnStart".into(), true)
            }
            fn ui_set_text(&mut self, _name: &str, text: &str) {
                self.last_text = text.to_string();
            }
        }

        let mut g = NodeGraph::new();
        let on_ui = add_script_node(&mut g, ScriptNodeKind::Event(EventKind::OnUiClick), [0.0, 0.0]);
        let set_text = add_script_node(&mut g, ScriptNodeKind::UiSetText, [200.0, 0.0]);
        if let Some(n) = g.node_mut(set_text) {
            n.inputs[1].default_value = PinDefault::String("BtnStart".into());
            n.inputs[2].default_value = PinDefault::String("Game Started!".into());
        }
        g.connect(on_ui, 0, set_text, 0).unwrap();

        let prog = compile_visual_script(&g).expect("compile ui script");
        assert!(!prog.on_ui_click.is_empty());
        let mut vm = ScriptVm::new();
        let mut host = UiMockHost { last_text: String::new() };
        vm.execute(&prog, EventKind::OnUiClick, &mut host);
        assert_eq!(host.last_text, "Game Started!");
    }

    #[test]
    fn targeted_ui_event_nodes_filter_by_element_and_widget_kind() {
        struct TargetedUiMockHost {
            ev_name: String,
            ev_checked: bool,
            ev_value: f32,
            ev_kind: u8,
            button_fired: bool,
            other_button_fired: bool,
            switch_fired: bool,
            slider_val: f32,
        }
        impl EngineScriptHost for TargetedUiMockHost {
            fn time_sec(&self) -> f32 { 0.0 }
            fn delta_time(&self) -> f32 { 1.0 / 60.0 }
            fn rotate_entity(&mut self, _slot: usize, _axis: Vec3, _angle_rad: f32) {}
            fn apply_impulse(&mut self, _slot: usize, _impulse: Vec3) {}
            fn set_sun_intensity(&mut self, _intensity: f32) {}
            fn get_last_ui_event(&self) -> (String, bool) {
                (self.ev_name.clone(), self.ev_checked)
            }
            fn get_last_ui_event_ex(&self) -> (String, bool, f32, u8) {
                (self.ev_name.clone(), self.ev_checked, self.ev_value, self.ev_kind)
            }
            fn ui_set_text(&mut self, name: &str, _text: &str) {
                if name == "BtnA" {
                    self.button_fired = true;
                } else if name == "BtnB" {
                    self.other_button_fired = true;
                }
            }
            fn ui_set_switch(&mut self, _name: &str, val: bool) {
                self.switch_fired = val;
            }
            fn ui_set_slider(&mut self, _name: &str, val: f32) {
                self.slider_val = val;
            }
        }

        let mut g = NodeGraph::new();
        let on_btn_a = add_script_node(&mut g, ScriptNodeKind::UiOnClickElement, [0.0, 0.0]);
        if let Some(n) = g.node_mut(on_btn_a) {
            n.inputs[0].default_value = PinDefault::String("ActionButton".into());
        }
        let act_a = add_script_node(&mut g, ScriptNodeKind::UiSetText, [220.0, 0.0]);
        if let Some(n) = g.node_mut(act_a) {
            n.inputs[1].default_value = PinDefault::String("BtnA".into());
            n.inputs[2].default_value = PinDefault::String("Fired".into());
        }
        g.connect(on_btn_a, 0, act_a, 0).unwrap();

        let on_btn_b = add_script_node(&mut g, ScriptNodeKind::UiOnClickElement, [0.0, 100.0]);
        if let Some(n) = g.node_mut(on_btn_b) {
            n.inputs[0].default_value = PinDefault::String("OtherButton".into());
        }
        let act_b = add_script_node(&mut g, ScriptNodeKind::UiSetText, [220.0, 100.0]);
        if let Some(n) = g.node_mut(act_b) {
            n.inputs[1].default_value = PinDefault::String("BtnB".into());
            n.inputs[2].default_value = PinDefault::String("FiredB".into());
        }
        g.connect(on_btn_b, 0, act_b, 0).unwrap();

        let on_sw = add_script_node(&mut g, ScriptNodeKind::UiOnSwitchToggle, [0.0, 200.0]);
        if let Some(n) = g.node_mut(on_sw) {
            n.inputs[0].default_value = PinDefault::String("SoundSwitch".into());
        }
        let act_sw = add_script_node(&mut g, ScriptNodeKind::UiSetSwitch, [220.0, 200.0]);
        if let Some(n) = g.node_mut(act_sw) {
            n.inputs[1].default_value = PinDefault::String("Mirror".into());
        }
        g.connect(on_sw, 0, act_sw, 0).unwrap();
        g.connect(on_sw, 2, act_sw, 2).unwrap();

        let on_sl = add_script_node(&mut g, ScriptNodeKind::UiOnSliderChange, [0.0, 300.0]);
        if let Some(n) = g.node_mut(on_sl) {
            n.inputs[0].default_value = PinDefault::String("VolumeSlider".into());
        }
        let act_sl = add_script_node(&mut g, ScriptNodeKind::UiSetSlider, [220.0, 300.0]);
        if let Some(n) = g.node_mut(act_sl) {
            n.inputs[1].default_value = PinDefault::String("MirrorSlider".into());
        }
        g.connect(on_sl, 0, act_sl, 0).unwrap();
        g.connect(on_sl, 2, act_sl, 2).unwrap();

        let prog = compile_visual_script(&g).expect("compile targeted ui events");
        let mut vm = ScriptVm::new();
        let mut host = TargetedUiMockHost {
            ev_name: "actionbutton".into(),
            ev_checked: true,
            ev_value: 1.0,
            ev_kind: 1,
            button_fired: false,
            other_button_fired: false,
            switch_fired: false,
            slider_val: 0.0,
        };
        vm.execute(&prog, EventKind::OnUiClick, &mut host);
        assert!(host.button_fired);
        assert!(!host.other_button_fired);
        assert!(!host.switch_fired);

        host.ev_name = "SoundSwitch".into();
        host.ev_checked = true;
        host.ev_kind = 2;
        vm.execute(&prog, EventKind::OnUiClick, &mut host);
        assert!(host.switch_fired);

        host.ev_name = "VolumeSlider".into();
        host.ev_value = 0.42;
        host.ev_kind = 3;
        vm.execute(&prog, EventKind::OnUiClick, &mut host);
        assert!((host.slider_val - 0.42).abs() < 1e-5);
    }

    #[test]
    fn compile_and_execute_postfx_nodes() {
        struct PostFxMockHost {
            postfx: bool,
            bloom: bool,
            fxaa: bool,
            motion_blur: bool,
            mb_strength: f32,
        }
        impl EngineScriptHost for PostFxMockHost {
            fn time_sec(&self) -> f32 {
                0.0
            }
            fn delta_time(&self) -> f32 {
                1.0 / 60.0
            }
            fn rotate_entity(&mut self, _slot: usize, _axis: Vec3, _angle_rad: f32) {}
            fn apply_impulse(&mut self, _slot: usize, _impulse: Vec3) {}
            fn set_sun_intensity(&mut self, _intensity: f32) {}
            fn set_post_processing_enabled(&mut self, enabled: bool) {
                self.postfx = enabled;
            }
            fn set_fxaa_enabled(&mut self, enabled: bool) {
                self.fxaa = enabled;
            }
            fn set_motion_blur_enabled(&mut self, enabled: bool, strength: f32) {
                self.motion_blur = enabled;
                self.mb_strength = strength;
            }
            fn set_motion_blur_strength(&mut self, strength: f32) {
                self.mb_strength = strength;
            }
            fn configure_post_processing(
                &mut self,
                enabled: bool,
                bloom: bool,
                fxaa: bool,
                motion_blur: bool,
            ) {
                self.postfx = enabled;
                self.bloom = bloom;
                self.fxaa = fxaa;
                self.motion_blur = motion_blur;
            }
        }

        let mut g = NodeGraph::new();
        let start = add_script_node(&mut g, ScriptNodeKind::Event(EventKind::OnStart), [0.0, 0.0]);
        let cfg = add_script_node(&mut g, ScriptNodeKind::ConfigurePostProcessing, [200.0, 0.0]);
        if let Some(n) = g.node_mut(cfg) {
            n.inputs[1].default_value = PinDefault::Bool(false);
            n.inputs[2].default_value = PinDefault::Bool(true);
            n.inputs[3].default_value = PinDefault::Bool(false);
            n.inputs[4].default_value = PinDefault::Bool(true);
        }
        let fxaa = add_script_node(&mut g, ScriptNodeKind::AddFXAA, [420.0, 0.0]);
        if let Some(n) = g.node_mut(fxaa) {
            n.inputs[1].default_value = PinDefault::Bool(true);
        }
        let mb = add_script_node(&mut g, ScriptNodeKind::AddMotionBlur, [640.0, 0.0]);
        if let Some(n) = g.node_mut(mb) {
            n.inputs[1].default_value = PinDefault::Bool(true);
            n.inputs[2].default_value = PinDefault::Float(0.85);
        }
        let toggle_all = add_script_node(&mut g, ScriptNodeKind::SetPostProcessing, [860.0, 0.0]);
        if let Some(n) = g.node_mut(toggle_all) {
            n.inputs[1].default_value = PinDefault::Bool(true);
        }
        g.connect(start, 0, cfg, 0).unwrap();
        g.connect(cfg, 0, fxaa, 0).unwrap();
        g.connect(fxaa, 0, mb, 0).unwrap();
        g.connect(mb, 0, toggle_all, 0).unwrap();

        let prog = compile_visual_script(&g).expect("compile postfx script");
        let mut vm = ScriptVm::new();
        let mut host = PostFxMockHost {
            postfx: true,
            bloom: false,
            fxaa: false,
            motion_blur: false,
            mb_strength: 0.0,
        };
        vm.execute(&prog, EventKind::OnStart, &mut host);
        assert!(host.postfx);
        assert!(host.bloom);
        assert!(host.fxaa);
        assert!(host.motion_blur);
        assert!((host.mb_strength - 0.85).abs() < 1e-5);
    }
}
