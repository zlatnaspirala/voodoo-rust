use glam::{Quat, Vec3};
use voodoo_core::Transform;
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::run_example;
use voodoo_gltf::{PbrMaterialAsset, create_box, create_capsule, create_pbr_sphere, create_plane};

fn main() {
    run_example("04 — glTF/GLB Import & Hierarchical Animations", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.controllers.orbit.distance = 11.5;

        // If a .glb path is supplied on the CLI or via VOODOO_GLB_PATH, load & animate it directly!
        let glb_path = std::env::args()
            .nth(1)
            .or_else(|| std::env::var("VOODOO_GLB_PATH").ok());
        if let Some(path) = glb_path {
            if let Ok(bytes) = std::fs::read(&path) {
                app.import_glb(rhi, &bytes);
                return app;
            }
        }

        // Default self-contained articulated hierarchical rig demonstrating parent-child
        // depth-bucketed TransformPool keyframe animation playback.
        let floor_b = create_plane(18.0, 8);
        let torso_b = create_box(Vec3::new(0.65, 0.9, 0.35));
        let head_b = create_pbr_sphere(0.45, 20, 28);
        let limb_b = create_capsule(0.22, 0.55, 8, 16);

        let floor_m = app.renderer.geometry.push_geometry(&floor_b);
        let torso_m = app.renderer.geometry.push_geometry(&torso_b);
        let head_m = app.renderer.geometry.push_geometry(&head_b);
        let limb_m = app.renderer.geometry.push_geometry(&limb_b);

        let alloy_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "TitaniumAlloy".into(),
                base_color: [0.74, 0.80, 0.88, 1.0],
                metallic: 0.9,
                roughness: 0.22,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let visor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "EmissiveVisor".into(),
                base_color: [0.1, 0.9, 1.0, 1.0],
                metallic: 0.2,
                roughness: 0.1,
                emissive: [0.2, 0.85, 1.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let floor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "DeckGrid".into(),
                base_color: [0.15, 0.17, 0.20, 1.0],
                metallic: 0.15,
                roughness: 0.35,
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

        let root = app.scene.spawn_entity(
            "BotPelvis",
            Transform::from_position(Vec3::new(0.0, 2.2, 0.0)),
            None,
        );
        let torso = app.scene.spawn_entity(
            "BotTorso",
            Transform::from_position(Vec3::new(0.0, 0.9, 0.0)),
            Some(root),
        );
        app.scene
            .attach_mesh(torso, torso_m, alloy_mat, torso_b.bounds);

        let head = app.scene.spawn_entity(
            "BotHead",
            Transform::from_position(Vec3::new(0.0, 1.35, 0.0)),
            Some(torso),
        );
        app.scene.attach_mesh(head, head_m, visor_mat, head_b.bounds);

        let arm_l = app.scene.spawn_entity(
            "LeftArm",
            Transform::from_position(Vec3::new(-0.98, 0.4, 0.0)),
            Some(torso),
        );
        app.scene.attach_mesh(arm_l, limb_m, alloy_mat, limb_b.bounds);

        let arm_r = app.scene.spawn_entity(
            "RightArm",
            Transform::from_position(Vec3::new(0.98, 0.4, 0.0)),
            Some(torso),
        );
        app.scene.attach_mesh(arm_r, limb_m, alloy_mat, limb_b.bounds);

        let leg_l = app.scene.spawn_entity(
            "LeftLeg",
            Transform::from_position(Vec3::new(-0.38, -0.85, 0.0)),
            Some(root),
        );
        app.scene.attach_mesh(leg_l, limb_m, alloy_mat, limb_b.bounds);

        let leg_r = app.scene.spawn_entity(
            "RightLeg",
            Transform::from_position(Vec3::new(0.38, -0.85, 0.0)),
            Some(root),
        );
        app.scene.attach_mesh(leg_r, limb_m, alloy_mat, limb_b.bounds);

        app.hierarchy.selected_entity = Some(root);
        app.tick_hook = Some(Box::new(move |ed, _dt| {
            let t = ed.scene.time_sec;
            let stride = (t * 4.2).sin() * 0.65;
            if let Some(mut tr) = ed.scene.transforms.local(root) {
                tr.translation.y = 2.15 + (t * 8.4).sin().abs() * 0.14;
                tr.rotation = Quat::from_rotation_y(t * 0.45);
                ed.scene.transforms.set_local(root, tr);
            }
            if let Some(mut tr) = ed.scene.transforms.local(arm_l) {
                tr.rotation = Quat::from_rotation_x(stride);
                ed.scene.transforms.set_local(arm_l, tr);
            }
            if let Some(mut tr) = ed.scene.transforms.local(arm_r) {
                tr.rotation = Quat::from_rotation_x(-stride);
                ed.scene.transforms.set_local(arm_r, tr);
            }
            if let Some(mut tr) = ed.scene.transforms.local(leg_l) {
                tr.rotation = Quat::from_rotation_x(-stride * 0.85);
                ed.scene.transforms.set_local(leg_l, tr);
            }
            if let Some(mut tr) = ed.scene.transforms.local(leg_r) {
                tr.rotation = Quat::from_rotation_x(stride * 0.85);
                ed.scene.transforms.set_local(leg_r, tr);
            }
            if let Some(mut tr) = ed.scene.transforms.local(head) {
                tr.rotation = Quat::from_rotation_y((t * 2.1).sin() * 0.35);
                ed.scene.transforms.set_local(head, tr);
            }
        }));

        app
    });
}
