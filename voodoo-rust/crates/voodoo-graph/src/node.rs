use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use thiserror::Error;

pub type NodeId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinDir {
    Input,
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinType {
    Exec,
    Float,
    Vec2,
    Vec3,
    Vec4,
    Bool,
    String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PinDefault {
    None,
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Bool(bool),
    String(String),
}

impl Default for PinDefault {
    fn default() -> Self {
        Self::None
    }
}

impl PinDefault {
    pub fn default_for(ty: PinType) -> Self {
        match ty {
            PinType::Exec => Self::None,
            PinType::Float => Self::Float(0.0),
            PinType::Vec2 => Self::Vec2([0.0, 0.0]),
            PinType::Vec3 => Self::Vec3([0.0, 0.0, 0.0]),
            PinType::Vec4 => Self::Vec4([0.0, 0.0, 0.0, 1.0]),
            PinType::Bool => Self::Bool(false),
            PinType::String => Self::String(String::new()),
        }
    }

    pub fn to_wgsl_literal(&self, ty: PinType) -> String {
        match (self, ty) {
            (PinDefault::Float(v), _) => format!("{v:.6}"),
            (PinDefault::Vec2(v), _) => format!("vec2<f32>({:.6}, {:.6})", v[0], v[1]),
            (PinDefault::Vec3(v), _) => {
                format!("vec3<f32>({:.6}, {:.6}, {:.6})", v[0], v[1], v[2])
            }
            (PinDefault::Vec4(v), _) => format!(
                "vec4<f32>({:.6}, {:.6}, {:.6}, {:.6})",
                v[0], v[1], v[2], v[3]
            ),
            (PinDefault::Bool(b), _) => if *b { "true" } else { "false" }.to_string(),
            (_, PinType::Float) => "0.0".to_string(),
            (_, PinType::Vec2) => "vec2<f32>(0.0)".to_string(),
            (_, PinType::Vec3) => "vec3<f32>(0.0)".to_string(),
            (_, PinType::Vec4) => "vec4<f32>(0.0, 0.0, 0.0, 1.0)".to_string(),
            (_, PinType::Bool) => "false".to_string(),
            _ => "0.0".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinDef {
    pub name: String,
    pub dir: PinDir,
    pub ty: PinType,
    pub default_value: PinDefault,
}

impl PinDef {
    pub fn input(name: impl Into<String>, ty: PinType, default_value: PinDefault) -> Self {
        Self {
            name: name.into(),
            dir: PinDir::Input,
            ty,
            default_value,
        }
    }

    pub fn input_exec(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            dir: PinDir::Input,
            ty: PinType::Exec,
            default_value: PinDefault::None,
        }
    }

    pub fn output(name: impl Into<String>, ty: PinType) -> Self {
        Self {
            name: name.into(),
            dir: PinDir::Output,
            ty,
            default_value: PinDefault::None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode<K> {
    pub id: NodeId,
    pub title: String,
    pub kind: K,
    pub pos: [f32; 2],
    pub inputs: Vec<PinDef>,
    pub outputs: Vec<PinDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from_node: NodeId,
    pub from_pin: usize,
    pub to_node: NodeId,
    pub to_pin: usize,
}

#[derive(Debug, Error)]
pub enum GraphError {
    #[error("Cycle detected in node graph")]
    CycleDetected,
    #[error("Missing node {0}")]
    MissingNode(NodeId),
    #[error("Pin type mismatch between {0:?} and {1:?}")]
    TypeMismatch(PinType, PinType),
    #[error("Missing required output node")]
    MissingOutputNode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeGraph<K> {
    next_id: NodeId,
    pub nodes: Vec<GraphNode<K>>,
    pub edges: Vec<GraphEdge>,
}

impl<K> Default for NodeGraph<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K> NodeGraph<K> {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }

    pub fn add_node(
        &mut self,
        title: impl Into<String>,
        kind: K,
        pos: [f32; 2],
        inputs: Vec<PinDef>,
        outputs: Vec<PinDef>,
    ) -> NodeId {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(GraphNode {
            id,
            title: title.into(),
            kind,
            pos,
            inputs,
            outputs,
        });
        id
    }

    pub fn node(&self, id: NodeId) -> Option<&GraphNode<K>> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut GraphNode<K>> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn connect(
        &mut self,
        from_node: NodeId,
        from_pin: usize,
        to_node: NodeId,
        to_pin: usize,
    ) -> Result<(), GraphError> {
        let out_ty = self
            .node(from_node)
            .and_then(|n| n.outputs.get(from_pin))
            .map(|p| p.ty)
            .ok_or(GraphError::MissingNode(from_node))?;
        let in_ty = self
            .node(to_node)
            .and_then(|n| n.inputs.get(to_pin))
            .map(|p| p.ty)
            .ok_or(GraphError::MissingNode(to_node))?;

        if out_ty != in_ty {
            return Err(GraphError::TypeMismatch(out_ty, in_ty));
        }
        if in_ty != PinType::Exec {
            self.edges
                .retain(|e| !(e.to_node == to_node && e.to_pin == to_pin));
        }
        self.edges.push(GraphEdge {
            from_node,
            from_pin,
            to_node,
            to_pin,
        });
        Ok(())
    }

    pub fn disconnect_input(&mut self, to_node: NodeId, to_pin: usize) {
        self.edges
            .retain(|e| !(e.to_node == to_node && e.to_pin == to_pin));
    }

    pub fn input_source(&self, to_node: NodeId, to_pin: usize) -> Option<GraphEdge> {
        self.edges
            .iter()
            .copied()
            .find(|e| e.to_node == to_node && e.to_pin == to_pin)
    }

    pub fn exec_targets(&self, from_node: NodeId, from_pin: usize) -> Vec<NodeId> {
        self.edges
            .iter()
            .filter(|e| e.from_node == from_node && e.from_pin == from_pin)
            .map(|e| e.to_node)
            .collect()
    }

    pub fn topological_order(&self) -> Result<Vec<NodeId>, GraphError> {
        let mut indegree: HashMap<NodeId, usize> =
            self.nodes.iter().map(|n| (n.id, 0)).collect();
        let mut adj: HashMap<NodeId, Vec<NodeId>> =
            self.nodes.iter().map(|n| (n.id, Vec::new())).collect();

        for e in &self.edges {
            if let (Some(deg), Some(list)) = (indegree.get_mut(&e.to_node), adj.get_mut(&e.from_node)) {
                *deg += 1;
                list.push(e.to_node);
            }
        }

        let mut initial: Vec<NodeId> = indegree
            .iter()
            .filter_map(|(&id, &deg)| (deg == 0).then_some(id))
            .collect();
        initial.sort_unstable();
        let mut queue: VecDeque<NodeId> = initial.into();

        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(id) = queue.pop_front() {
            order.push(id);
            if let Some(children) = adj.get(&id) {
                for &c in children {
                    let deg = indegree.get_mut(&c).expect("valid node");
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(c);
                    }
                }
            }
        }

        if order.len() != self.nodes.len() {
            return Err(GraphError::CycleDetected);
        }
        Ok(order)
    }
}
