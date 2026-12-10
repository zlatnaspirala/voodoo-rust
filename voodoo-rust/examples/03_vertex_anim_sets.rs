use glam::Vec3;
use voodoo_core::{Transform, VertexAnimMode, VertexAnimParams};
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::run_example;
use voodoo_gltf::{PbrMaterialAsset, create_box, create_cylinder, create_pbr_sphere, create_plane};

fn main() {
    run_example("03 — GPU Vertex Animation Sets & Planar Reflections", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.controllers.orbit.distance = 16.5;

        let sphere_b = create_pbr_sphere(1.25, 32, 48);
        let cyl_b = create_cylinder(0.85, 0.85, 3.2, 32);
        let box_b = create_box(Vec3::new(1.1, 1.1, 1.1));
        let flag_b = create_plane(1.6, 28);
        let stage_b = create_plane(22.0, 12);

        let sphere_m = app.renderer.geometry.push_geometry(&sphere_b);
        let cyl_m = app.renderer.geometry.push_geometry(&cyl_b);
        let box_m = app.renderer.geometry.push_geometry(&box_b);
        let flag_m = app.renderer.geometry.push_geometry(&flag_b);
        let stage_m = app.renderer.geometry.push_geometry(&stage_b);

        let neon_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "CyberTeal".into(),
                base_color: [0.16, 0.86, 0.94, 1.0],
                metallic: 0.78,
                roughness: 0.16,
                emissive: [0.02, 0.14, 0.18],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let gold_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "SolarGold".into(),
                base_color: [0.98, 0.74, 0.25, 1.0],
                metallic: 0.9,
                roughness: 0.18,
                emissive: [0.04, 0.02, 0.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let mirror_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "WetObsidian".into(),
                base_color: [0.10, 0.12, 0.16, 1.0],
                metallic: 0.65,
                roughness: 0.10,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let specs = [
            (
                "WaveSphere",
                sphere_m,
                sphere_b.bounds,
                Vec3::new(-5.2, 2.2, 0.0),
                VertexAnimParams {
                    mode: VertexAnimMode::Wave,
                    speed: 3.2,
                    amplitude: 0.28,
                    frequency: 3.4,
                    ..Default::default()
                },
            ),
            (
                "TornadoPillar",
                cyl_m,
                cyl_b.bounds,
                Vec3::new(-1.8, 2.2, 0.0),
                VertexAnimParams {
                    mode: VertexAnimMode::Tornado,
                    speed: 2.8,
                    amplitude: 0.85,
                    frequency: 1.6,
                    ..Default::default()
                },
            ),
            (
                "PulseCube",
                box_m,
                box_b.bounds,
                Vec3::new(1.8, 2.2, 0.0),
                VertexAnimParams {
                    mode: VertexAnimMode::Pulse,
                    speed: 4.0,
                    amplitude: 0.22,
                    frequency: 2.5,
                    ..Default::default()
                },
            ),
            (
                "FlagBanner",
                flag_m,
                flag_b.bounds,
                Vec3::new(5.4, 2.2, 0.0),
                VertexAnimParams {
                    mode: VertexAnimMode::FlagFlutter,
                    speed: 5.5,
                    amplitude: 0.35,
                    frequency: 3.0,
                    ..Default::default()
                },
            ),
        ];

        let mut first_entity = None;
        for (idx, (name, mesh, bounds, pos, anim)) in specs.into_iter().enumerate() {
            let mat = if idx % 2 == 0 { neon_mat } else { gold_mat };
            let e = app
                .scene
                .spawn_entity(name, Transform::from_position(pos), None);
            app.scene.attach_mesh(e, mesh, mat, bounds);
            if let Some(inst) = app.scene.instances.last_mut() {
                inst.vertex_anim = anim;
            }
            if first_entity.is_none() {
                first_entity = Some(e);
            }
        }

        let stage = app
            .scene
            .spawn_entity("MirrorStage", Transform::from_position(Vec3::new(0.0, -0.35, 0.0)), None);
        app.scene
            .attach_mesh(stage, stage_m, mirror_mat, stage_b.bounds);

        app.hierarchy.selected_entity = first_entity;
        app
    });
}
