use crate::node::{GraphError, NodeGraph, NodeId, PinDef, PinDefault, PinType};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShaderNodeKind {
    ConstFloat,
    ConstVec3,
    Time,
    WorldPos,
    WorldNormal,
    ViewDir,
    Fresnel,
    Sin,
    Cos,
    Add,
    Sub,
    Mul,
    Mix,
    Clamp,
    Smoothstep,
    TriplanarWave,
    VoronoiNoise,
    PbrOutput,
}

pub fn shader_node_catalog() -> &'static [ShaderNodeKind] {
    &[
        ShaderNodeKind::ConstFloat,
        ShaderNodeKind::ConstVec3,
        ShaderNodeKind::Time,
        ShaderNodeKind::WorldPos,
        ShaderNodeKind::WorldNormal,
        ShaderNodeKind::ViewDir,
        ShaderNodeKind::Fresnel,
        ShaderNodeKind::Sin,
        ShaderNodeKind::Cos,
        ShaderNodeKind::Add,
        ShaderNodeKind::Sub,
        ShaderNodeKind::Mul,
        ShaderNodeKind::Mix,
        ShaderNodeKind::Clamp,
        ShaderNodeKind::Smoothstep,
        ShaderNodeKind::TriplanarWave,
        ShaderNodeKind::VoronoiNoise,
        ShaderNodeKind::PbrOutput,
    ]
}

pub fn shader_node_spec(kind: ShaderNodeKind) -> (&'static str, Vec<PinDef>, Vec<PinDef>) {
    match kind {
        ShaderNodeKind::ConstFloat => (
            "Float",
            vec![PinDef::input("val", PinType::Float, PinDefault::Float(1.0))],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ShaderNodeKind::ConstVec3 => (
            "Color / Vec3",
            vec![PinDef::input(
                "xyz",
                PinType::Vec3,
                PinDefault::Vec3([0.8, 0.85, 0.95]),
            )],
            vec![PinDef::output("out", PinType::Vec3)],
        ),
        ShaderNodeKind::Time => ("Time", vec![], vec![PinDef::output("t", PinType::Float)]),
        ShaderNodeKind::WorldPos => (
            "WorldPos",
            vec![],
            vec![PinDef::output("pos", PinType::Vec3)],
        ),
        ShaderNodeKind::WorldNormal => (
            "WorldNormal",
            vec![],
            vec![PinDef::output("normal", PinType::Vec3)],
        ),
        ShaderNodeKind::ViewDir => (
            "ViewDir",
            vec![],
            vec![PinDef::output("view", PinType::Vec3)],
        ),
        ShaderNodeKind::Fresnel => (
            "Fresnel Rim",
            vec![PinDef::input("power", PinType::Float, PinDefault::Float(4.0))],
            vec![PinDef::output("rim", PinType::Float)],
        ),
        ShaderNodeKind::Sin => (
            "Sin",
            vec![PinDef::input("x", PinType::Float, PinDefault::Float(0.0))],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ShaderNodeKind::Cos => (
            "Cos",
            vec![PinDef::input("x", PinType::Float, PinDefault::Float(0.0))],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ShaderNodeKind::Add => (
            "Add Vec3",
            vec![
                PinDef::input("a", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
                PinDef::input("b", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
            ],
            vec![PinDef::output("out", PinType::Vec3)],
        ),
        ShaderNodeKind::Sub => (
            "Sub Vec3",
            vec![
                PinDef::input("a", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
                PinDef::input("b", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
            ],
            vec![PinDef::output("out", PinType::Vec3)],
        ),
        ShaderNodeKind::Mul => (
            "Mul Vec3",
            vec![
                PinDef::input("a", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
                PinDef::input("b", PinType::Vec3, PinDefault::Vec3([1.0, 1.0, 1.0])),
            ],
            vec![PinDef::output("out", PinType::Vec3)],
        ),
        ShaderNodeKind::Mix => (
            "Mix Color",
            vec![
                PinDef::input("a", PinType::Vec3, PinDefault::Vec3([0.08, 0.22, 0.42])),
                PinDef::input("b", PinType::Vec3, PinDefault::Vec3([0.12, 0.85, 0.95])),
                PinDef::input("t", PinType::Float, PinDefault::Float(0.5)),
            ],
            vec![PinDef::output("out", PinType::Vec3)],
        ),
        ShaderNodeKind::Clamp => (
            "Clamp",
            vec![
                PinDef::input("x", PinType::Float, PinDefault::Float(0.5)),
                PinDef::input("min", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("max", PinType::Float, PinDefault::Float(1.0)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ShaderNodeKind::Smoothstep => (
            "Smoothstep",
            vec![
                PinDef::input("edge0", PinType::Float, PinDefault::Float(0.2)),
                PinDef::input("edge1", PinType::Float, PinDefault::Float(0.8)),
                PinDef::input("x", PinType::Float, PinDefault::Float(0.5)),
            ],
            vec![PinDef::output("out", PinType::Float)],
        ),
        ShaderNodeKind::TriplanarWave => (
            "Triplanar Wave",
            vec![
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
                PinDef::input("time", PinType::Float, PinDefault::Float(0.0)),
                PinDef::input("scale", PinType::Float, PinDefault::Float(2.2)),
            ],
            vec![PinDef::output("factor", PinType::Float)],
        ),
        ShaderNodeKind::VoronoiNoise => (
            "Procedural Cellular",
            vec![
                PinDef::input("pos", PinType::Vec3, PinDefault::Vec3([0.0, 0.0, 0.0])),
                PinDef::input("scale", PinType::Float, PinDefault::Float(4.0)),
            ],
            vec![PinDef::output("cell", PinType::Float)],
        ),
        ShaderNodeKind::PbrOutput => (
            "PBR Surface Output",
            vec![
                PinDef::input("albedo", PinType::Vec3, PinDefault::Vec3([0.8, 0.8, 0.8])),
                PinDef::input("roughness", PinType::Float, PinDefault::Float(0.22)),
                PinDef::input("emissive", PinType::Float, PinDefault::Float(0.15)),
            ],
            vec![],
        ),
    }
}

pub fn add_shader_node(
    graph: &mut NodeGraph<ShaderNodeKind>,
    kind: ShaderNodeKind,
    pos: [f32; 2],
) -> NodeId {
    let (title, inputs, outputs) = shader_node_spec(kind);
    graph.add_node(title, kind, pos, inputs, outputs)
}

pub fn demo_shader_graph() -> NodeGraph<ShaderNodeKind> {
    let mut g = NodeGraph::new();
    let time = add_shader_node(&mut g, ShaderNodeKind::Time, [30.0, 30.0]);
    let wpos = add_shader_node(&mut g, ShaderNodeKind::WorldPos, [30.0, 120.0]);
    let wave = add_shader_node(&mut g, ShaderNodeKind::TriplanarWave, [240.0, 70.0]);
    let mix = add_shader_node(&mut g, ShaderNodeKind::Mix, [470.0, 120.0]);
    let fresnel = add_shader_node(&mut g, ShaderNodeKind::Fresnel, [470.0, 20.0]);
    let out = add_shader_node(&mut g, ShaderNodeKind::PbrOutput, [710.0, 90.0]);

    let _ = g.connect(wpos, 0, wave, 0);
    let _ = g.connect(time, 0, wave, 1);
    let _ = g.connect(wave, 0, mix, 2);
    let _ = g.connect(mix, 0, out, 0);
    let _ = g.connect(fresnel, 0, out, 2);
    // Note: mix.a, mix.b, wave.scale, fresnel.power, and out.roughness intentionally stay
    // unconnected to demonstrate editable per-pin default values in the canvas!
    g
}

pub fn compile_shader_graph_wgsl(graph: &NodeGraph<ShaderNodeKind>) -> Result<String, GraphError> {
    let order = graph.topological_order()?;
    let has_output = graph
        .nodes
        .iter()
        .any(|n| matches!(n.kind, ShaderNodeKind::PbrOutput));
    if !has_output {
        return Err(GraphError::MissingOutputNode);
    }

    let mut exprs: HashMap<NodeId, String> = HashMap::new();
    let mut body = String::new();

    for id in order {
        let node = graph.node(id).ok_or(GraphError::MissingNode(id))?;
        let var = format!("v_{id}");

        let resolve = |pin_idx: usize| -> String {
            if let Some(edge) = graph.input_source(id, pin_idx) {
                if let Some(upstream) = exprs.get(&edge.from_node) {
                    return upstream.clone();
                }
            }
            node.inputs
                .get(pin_idx)
                .map(|p| p.default_value.to_wgsl_literal(p.ty))
                .unwrap_or_else(|| "0.0".to_string())
        };

        match node.kind {
            ShaderNodeKind::ConstFloat => {
                let v = resolve(0);
                let _ = writeln!(body, "    let {var}: f32 = {v};");
                exprs.insert(id, var);
            }
            ShaderNodeKind::ConstVec3 => {
                let v = resolve(0);
                let _ = writeln!(body, "    let {var}: vec3<f32> = {v};");
                exprs.insert(id, var);
            }
            ShaderNodeKind::Time => {
                let _ = writeln!(body, "    let {var}: f32 = in_time;");
                exprs.insert(id, var);
            }
            ShaderNodeKind::WorldPos => {
                let _ = writeln!(body, "    let {var}: vec3<f32> = in_world_pos;");
                exprs.insert(id, var);
            }
            ShaderNodeKind::WorldNormal => {
                let _ = writeln!(body, "    let {var}: vec3<f32> = normalize(in_world_normal);");
                exprs.insert(id, var);
            }
            ShaderNodeKind::ViewDir => {
                let _ = writeln!(body, "    let {var}: vec3<f32> = normalize(in_view_dir);");
                exprs.insert(id, var);
            }
            ShaderNodeKind::Fresnel => {
                let p = resolve(0);
                let _ = writeln!(
                    body,
                    "    let {var}: f32 = pow(clamp(1.0 - max(dot(normalize(in_world_normal), normalize(in_view_dir)), 0.0), 0.0, 1.0), max({p}, 0.05));"
                );
                exprs.insert(id, var);
            }
            ShaderNodeKind::Sin => {
                let x = resolve(0);
                let _ = writeln!(body, "    let {var}: f32 = sin({x});");
                exprs.insert(id, var);
            }
            ShaderNodeKind::Cos => {
                let x = resolve(0);
                let _ = writeln!(body, "    let {var}: f32 = cos({x});");
                exprs.insert(id, var);
            }
            ShaderNodeKind::Add => {
                let a = resolve(0);
                let b = resolve(1);
                let _ = writeln!(body, "    let {var}: vec3<f32> = ({a} + {b});");
                exprs.insert(id, var);
            }
            ShaderNodeKind::Sub => {
                let a = resolve(0);
                let b = resolve(1);
                let _ = writeln!(body, "    let {var}: vec3<f32> = ({a} - {b});");
                exprs.insert(id, var);
            }
            ShaderNodeKind::Mul => {
                let a = resolve(0);
                let b = resolve(1);
                let _ = writeln!(body, "    let {var}: vec3<f32> = ({a} * {b});");
                exprs.insert(id, var);
            }
            ShaderNodeKind::Mix => {
                let a = resolve(0);
                let b = resolve(1);
                let t = resolve(2);
                let _ = writeln!(
                    body,
                    "    let {var}: vec3<f32> = mix({a}, {b}, clamp({t}, 0.0, 1.0));"
                );
                exprs.insert(id, var);
            }
            ShaderNodeKind::Clamp => {
                let x = resolve(0);
                let lo = resolve(1);
                let hi = resolve(2);
                let _ = writeln!(body, "    let {var}: f32 = clamp({x}, {lo}, {hi});");
                exprs.insert(id, var);
            }
            ShaderNodeKind::Smoothstep => {
                let e0 = resolve(0);
                let e1 = resolve(1);
                let x = resolve(2);
                let _ = writeln!(body, "    let {var}: f32 = smoothstep({e0}, {e1}, {x});");
                exprs.insert(id, var);
            }
            ShaderNodeKind::TriplanarWave => {
                let p = resolve(0);
                let t = resolve(1);
                let s = resolve(2);
                let _ = writeln!(
                    body,
                    "    let {var}: f32 = 0.5 + 0.5 * sin({p}.x * {s} + {t} * 2.0) * cos({p}.z * {s} - {t} * 1.5);"
                );
                exprs.insert(id, var);
            }
            ShaderNodeKind::VoronoiNoise => {
                let p = resolve(0);
                let s = resolve(1);
                let _ = writeln!(
                    body,
                    "    let {var}: f32 = 0.5 + 0.5 * sin(length(fract({p} * {s}) - vec3<f32>(0.5)) * 6.28318);"
                );
                exprs.insert(id, var);
            }
            ShaderNodeKind::PbrOutput => {
                let albedo = resolve(0);
                let rough = resolve(1);
                let emissive = resolve(2);
                let _ = writeln!(
                    body,
                    "    return CustomSurface({albedo}, clamp({rough}, 0.04, 1.0), vec3<f32>({emissive}) * {albedo});"
                );
            }
        }
    }

    Ok(format!(
        r#"struct CustomSurface {{
    albedo: vec3<f32>,
    roughness: f32,
    emissive: vec3<f32>,
}};

struct GraphUniforms {{
    cam_pos_time: vec4<f32>,
}};

@group(0) @binding(0) var<uniform> graph_u: GraphUniforms;

fn eval_custom_material(in_world_pos: vec3<f32>, in_world_normal: vec3<f32>, in_view_dir: vec3<f32>, in_time: f32) -> CustomSurface {{
{body}}}

@fragment
fn fs_preview(@location(0) world_pos: vec3<f32>, @location(1) world_normal: vec3<f32>) -> @location(0) vec4<f32> {{
    let v = normalize(graph_u.cam_pos_time.xyz - world_pos);
    let surf = eval_custom_material(world_pos, world_normal, v, graph_u.cam_pos_time.w);
    return vec4<f32>(surf.albedo + surf.emissive, 1.0);
}}
"#
    ))
}
