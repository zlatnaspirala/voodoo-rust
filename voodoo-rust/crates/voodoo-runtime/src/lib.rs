//! Backend-independent runtime dependency boundary for Voodoo Rust.
//!
//! This crate intentionally does not depend on editor UI, windowing, packaging,
//! or graphics-backend implementation crates. Games can depend on this facade
//! to access the engine systems without pulling in the editor application.

pub mod animation;
pub mod cinematic;
pub mod networking;
pub mod orbit_camera;
pub mod project;
pub mod scripts;
pub mod softbody;
pub mod video;

#[cfg(feature = "fluid-simulation")]
pub use voodoo_fluid as fluid;

pub use voodoo_core as core;
pub use voodoo_gltf as gltf;
pub use voodoo_graph as graph;
pub use voodoo_net as net;
pub use voodoo_physics as physics;
pub use voodoo_render as render;
pub use voodoo_rhi as rhi;
pub use voodoo_ui as ui;

pub use networking::apply_replication_packets;
pub use scripts::{execute_main_script_frame, execute_sub_script_event, execute_sub_script_frame, reset_sub_script_runtime};
