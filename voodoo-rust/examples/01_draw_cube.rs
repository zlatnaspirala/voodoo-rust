use glam::{Quat, Vec3};
use voodoo_core::Transform;
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::run_example;
use voodoo_gltf::{PbrMaterialAsset, create_box, create_plane};

fn main() {
    run_example("01 — Draw Spinning PBR Cube", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.controllers.orbit.distance = 8.0;

        let cube_bucket = create_box(Vec3::splat(1.0));
        let floor_bucket = create_plane(18.0, 8);
        let cube_mesh = app.renderer.geometry.push_geometry(&cube_bucket);
        let floor_mesh = app.renderer.geometry.push_geometry(&floor_bucket);

        let copper_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "HammeredCopper".into(),
                base_color: [0.92, 0.48, 0.30, 1.0],
                metallic: 0.92,
                roughness: 0.18,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let floor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "SlateStage".into(),
                base_color: [0.16, 0.19, 0.24, 1.0],
                metallic: 0.12,
                roughness: 0.32,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let cube = app
            .scene
            .spawn_entity("SpinningCube", Transform::from_position(Vec3::new(0.0, 2.0, 0.0)), None);
        app.scene
            .attach_mesh(cube, cube_mesh, copper_mat, cube_bucket.bounds);

        let floor = app
            .scene
            .spawn_entity("Floor", Transform::from_position(Vec3::ZERO), None);
        app.scene
            .attach_mesh(floor, floor_mesh, floor_mat, floor_bucket.bounds);

        app.hierarchy.selected_entity = Some(cube);
        app.tick_hook = Some(Box::new(move |ed, dt| {
            if let Some(mut tr) = ed.scene.transforms.local(cube) {
                tr.rotation = (Quat::from_rotation_y(dt * 0.9)
                    * Quat::from_rotation_x(dt * 0.4)
                    * tr.rotation)
                    .normalize();
                ed.scene.transforms.set_local(cube, tr);
            }
        }));

        app
    });
}
