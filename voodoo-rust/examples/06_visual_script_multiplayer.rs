use glam::Vec3;
use voodoo_core::Transform;
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::run_example;
use voodoo_gltf::{PbrMaterialAsset, create_plane};
use voodoo_graph::{
    EventKind, NodeGraph, PinDefault, ScriptNodeKind, add_script_node,
};

fn build_showcase_script() -> NodeGraph<ScriptNodeKind> {
    let mut g = NodeGraph::new();

    // OnStart: Spawn procedural TorusKnot + load pyramid.glb + activate WebRTC channel sync
    let start = add_script_node(&mut g, ScriptNodeKind::Event(EventKind::OnStart), [20.0, 20.0]);
    let net_conn = add_script_node(&mut g, ScriptNodeKind::NetConnect, [230.0, 20.0]);
    let add_knot = add_script_node(&mut g, ScriptNodeKind::AddMesh, [520.0, 15.0]);
    if let Some(n) = g.node_mut(add_knot) {
        n.inputs[1].default_value = PinDefault::String("ScriptKnot".into());
        n.inputs[2].default_value = PinDefault::String("torus_knot".into());
        n.inputs[3].default_value = PinDefault::Vec3([0.0, 2.4, 0.0]);
        n.inputs[6].default_value = PinDefault::Vec3([0.35, 0.85, 0.98]);
    }
    let sync_knot = add_script_node(&mut g, ScriptNodeKind::NetSetEntitySync, [820.0, 15.0]);
    if let Some(n) = g.node_mut(sync_knot) {
        n.inputs[2].default_value = PinDefault::Bool(true); // emit_pos
        n.inputs[3].default_value = PinDefault::Bool(false); // emit_rot
        n.inputs[4].default_value = PinDefault::Bool(false); // emit_scale
        n.inputs[5].default_value = PinDefault::Bool(true); // emit_anim
        n.inputs[6].default_value = PinDefault::Bool(false); // emit_sprite
        n.inputs[7].default_value = PinDefault::Bool(true); // emit_material
        n.inputs[8].default_value = PinDefault::Float(20.0);
    }
    let add_glb = add_script_node(&mut g, ScriptNodeKind::AddGlb, [1130.0, 15.0]);
    if let Some(n) = g.node_mut(add_glb) {
        n.inputs[1].default_value = PinDefault::String("models/obj/pyramid.glb".into());
        n.inputs[2].default_value = PinDefault::String("AssetPyramid".into());
        n.inputs[3].default_value = PinDefault::Vec3([3.5, 0.2, 0.0]);
    }
    let sync_pyramid = add_script_node(&mut g, ScriptNodeKind::NetActivateFullPosRot, [1430.0, 15.0]);

    // OnTick: GetSceneObject("ScriptKnot") -> RotateEuler + Branch VertexAnim + SetMaterial + WebRTC RPC
    let tick = add_script_node(&mut g, ScriptNodeKind::Event(EventKind::OnTick), [20.0, 320.0]);
    let get_knot = add_script_node(&mut g, ScriptNodeKind::GetSceneObject, [20.0, 395.0]);
    if let Some(n) = g.node_mut(get_knot) {
        n.inputs[0].default_value = PinDefault::String("ScriptKnot".into());
    }
    let get_pyramid = add_script_node(&mut g, ScriptNodeKind::GetSceneObject, [20.0, 495.0]);
    if let Some(n) = g.node_mut(get_pyramid) {
        n.inputs[0].default_value = PinDefault::String("AssetPyramid".into());
    }

    let rot_pyramid = add_script_node(&mut g, ScriptNodeKind::RotateEuler, [320.0, 320.0]);
    if let Some(n) = g.node_mut(rot_pyramid) {
        n.inputs[2].default_value = PinDefault::Vec3([0.0, 1.4, 0.0]);
    }

    let time = add_script_node(&mut g, ScriptNodeKind::Time, [320.0, 470.0]);
    let wave_sin = add_script_node(&mut g, ScriptNodeKind::Sin, [490.0, 470.0]);
    let is_pos = add_script_node(&mut g, ScriptNodeKind::CmpGt, [660.0, 470.0]);
    let branch = add_script_node(&mut g, ScriptNodeKind::Branch, [640.0, 320.0]);

    let anim_wave = add_script_node(&mut g, ScriptNodeKind::SetVertexAnim, [940.0, 260.0]);
    if let Some(n) = g.node_mut(anim_wave) {
        n.inputs[2].default_value = PinDefault::Float(1.0); // Wave mode
        n.inputs[3].default_value = PinDefault::Float(3.5);
        n.inputs[4].default_value = PinDefault::Float(0.28);
        n.inputs[5].default_value = PinDefault::Float(3.0);
    }

    let anim_tornado = add_script_node(&mut g, ScriptNodeKind::SetVertexAnim, [940.0, 435.0]);
    if let Some(n) = g.node_mut(anim_tornado) {
        n.inputs[2].default_value = PinDefault::Float(2.0); // Tornado mode
        n.inputs[3].default_value = PinDefault::Float(2.8);
        n.inputs[4].default_value = PinDefault::Float(0.45);
        n.inputs[5].default_value = PinDefault::Float(1.8);
    }

    let mat_wave = add_script_node(&mut g, ScriptNodeKind::SetMaterial, [1250.0, 260.0]);
    if let Some(n) = g.node_mut(mat_wave) {
        n.inputs[2].default_value = PinDefault::Vec3([0.22, 0.88, 0.98]);
        n.inputs[4].default_value = PinDefault::Float(0.85);
        n.inputs[5].default_value = PinDefault::Float(0.18);
    }

    let rpc_pulse = add_script_node(&mut g, ScriptNodeKind::SendImpulseRpc, [1560.0, 290.0]);

    let _ = g.connect(start, 0, net_conn, 0);
    let _ = g.connect(net_conn, 0, add_knot, 0);
    let _ = g.connect(add_knot, 0, sync_knot, 0);
    let _ = g.connect(add_knot, 1, sync_knot, 1);
    let _ = g.connect(sync_knot, 0, add_glb, 0);
    let _ = g.connect(add_glb, 0, sync_pyramid, 0);
    let _ = g.connect(add_glb, 1, sync_pyramid, 1);

    let _ = g.connect(tick, 0, rot_pyramid, 0);
    let _ = g.connect(get_pyramid, 0, rot_pyramid, 1);
    let _ = g.connect(rot_pyramid, 0, branch, 0);

    let _ = g.connect(time, 0, wave_sin, 0);
    let _ = g.connect(wave_sin, 0, is_pos, 0);
    let _ = g.connect(is_pos, 0, branch, 1);

    let _ = g.connect(branch, 0, anim_wave, 0);
    let _ = g.connect(get_knot, 0, anim_wave, 1);
    let _ = g.connect(branch, 1, anim_tornado, 0);
    let _ = g.connect(get_knot, 0, anim_tornado, 1);
    let _ = g.connect(anim_wave, 0, mat_wave, 0);
    let _ = g.connect(get_knot, 0, mat_wave, 1);
    let _ = g.connect(mat_wave, 0, rpc_pulse, 0);
    let _ = g.connect(get_knot, 0, rpc_pulse, 1);
    g
}

fn main() {
    run_example("06 — Visual Script Assets, AddMesh & WebRTC Sync", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.controllers.orbit.distance = 12.0;

        let floor_b = create_plane(20.0, 10);
        let floor_m = app.renderer.geometry.push_geometry(&floor_b);

        let floor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "DarkFloor".into(),
                base_color: [0.14, 0.16, 0.21, 1.0],
                metallic: 0.15,
                roughness: 0.28,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let floor = app
            .scene
            .spawn_entity("Floor", Transform::from_position(Vec3::ZERO), None);
        app.scene
            .attach_mesh(floor, floor_m, floor_mat, floor_b.bounds);

        app.hierarchy.selected_entity = Some(floor);
        app.node_canvas.set_script_graph(build_showcase_script());
        app
    });
}
