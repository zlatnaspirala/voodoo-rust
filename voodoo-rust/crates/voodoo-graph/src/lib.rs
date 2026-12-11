pub mod node;
pub mod script_bytecode;
pub mod script_compiler;
pub mod script_vm;

#[cfg(feature = "shader-authoring")]
pub mod shader_graph;
#[cfg(feature = "shader-authoring")]
pub mod wgsl_validate;

pub use node::{
    GraphEdge, GraphError, GraphNode, NodeGraph, NodeId, PinDef, PinDefault, PinDir, PinType,
};
pub use script_bytecode::{CompiledProgram, EventKind, OpCode, Value};
pub use script_compiler::{
    ScriptNodeCategory, ScriptNodeKind, add_script_node, compile_visual_script,
    create_subscript_graph, demo_visual_script, script_node_catalog, script_node_category,
    script_node_spec,
};
pub use script_vm::{EngineScriptHost, ScriptVm};

#[cfg(feature = "shader-authoring")]
pub use shader_graph::{
    ShaderNodeKind, add_shader_node, compile_shader_graph_wgsl, demo_shader_graph,
    shader_node_catalog, shader_node_spec,
};
#[cfg(feature = "shader-authoring")]
pub use wgsl_validate::{WgslValidationReport, validate_wgsl};
