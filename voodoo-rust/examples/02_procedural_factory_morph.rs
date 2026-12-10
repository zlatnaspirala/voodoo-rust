use glam::{Quat, Vec3};
use voodoo_core::{Transform, VertexAnimMode, VertexAnimParams};
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::run_example;
use voodoo_gltf::{
    PbrMaterialAsset, build_morph_to_target, create_box, create_capsule, create_cone,
    create_cylinder, create_icosphere, create_pbr_sphere, create_terrain_grid, create_torus,
    create_torus_knot,
};

fn main() {
    run_example("02 — Procedural Mesh Factory & MorphTo", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.controllers.orbit.distance = 18.0;
        app.controllers.orbit.target = Vec3::new(0.0, 1.5, 0.0);

        let terrain_bucket = create_terrain_grid(26.0, 48, 0.85, 1.7);
        let terrain_mesh = app.renderer.geometry.push_geometry(&terrain_bucket);
        let terrain_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "BasaltTerrain".into(),
                base_color: [0.14, 0.17, 0.21, 1.0],
                metallic: 0.1,
                roughness: 0.45,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let ground = app
            .scene
            .spawn_entity("ProceduralTerrain", Transform::from_position(Vec3::new(0.0, -1.2, 0.0)), None);
        app.scene
            .attach_mesh(ground, terrain_mesh, terrain_mat, terrain_bucket.bounds);

        // MorphTo Pair 1: High-res Sphere morphing smoothly into a TorusKnot
        let sphere_bucket = create_pbr_sphere(1.25, 36, 56);
        let knot_target = create_torus_knot(2, 3, 0.55, 0.35, 56, 16);
        let sphere_to_knot = build_morph_to_target(&sphere_bucket, &knot_target);
        let morph1_mesh = app.renderer.geometry.push_geometry(&sphere_bucket);
        let morph1_base = app.renderer.geometry.push_morph_target(&sphere_to_knot);

        // MorphTo Pair 2: Icosphere morphing into a chamfered Cube
        let ico_bucket = create_icosphere(1.25, 3);
        let box_target = create_box(Vec3::splat(1.15));
        let ico_to_box = build_morph_to_target(&ico_bucket, &box_target);
        let morph2_mesh = app.renderer.geometry.push_geometry(&ico_bucket);
        let morph2_base = app.renderer.geometry.push_morph_target(&ico_to_box);

        let chrome_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "LiquidChrome".into(),
                base_color: [0.85, 0.94, 1.0, 1.0],
                metallic: 0.97,
                roughness: 0.10,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let gold_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "AnodizedGold".into(),
                base_color: [0.98, 0.78, 0.30, 1.0],
                metallic: 0.92,
                roughness: 0.22,
                emissive: [0.02, 0.01, 0.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let m1 = app.scene.spawn_entity(
            "MorphSphereToKnot",
            Transform::from_position(Vec3::new(-2.4, 2.2, 0.0)),
            None,
        );
        app.scene
            .attach_mesh(m1, morph1_mesh, chrome_mat, sphere_bucket.bounds);
        if let Some(inst) = app.scene.instances.last_mut() {
            inst.vertex_anim = VertexAnimParams {
                mode: VertexAnimMode::MorphTarget,
                morph_weight: 0.5,
                morph_base_vertex: morph1_base,
                ..Default::default()
            };
        }

        let m2 = app.scene.spawn_entity(
            "MorphIcoToBox",
            Transform::from_position(Vec3::new(2.4, 2.2, 0.0)),
            None,
        );
        app.scene
            .attach_mesh(m2, morph2_mesh, gold_mat, ico_bucket.bounds);
        if let Some(inst) = app.scene.instances.last_mut() {
            inst.vertex_anim = VertexAnimParams {
                mode: VertexAnimMode::MorphTarget,
                morph_weight: 0.5,
                morph_base_vertex: morph2_base,
                ..Default::default()
            };
        }

        // Gallery of other procedural primitives along the back arc
        let showcase = [
            ("TorusKnot", create_torus_knot(3, 5, 0.42, 0.25, 64, 16), Vec3::new(-7.0, 2.2, -4.0)),
            ("Torus", create_torus(1.1, 0.36, 36, 20), Vec3::new(-3.5, 2.2, -5.5)),
            ("Capsule", create_capsule(0.65, 0.9, 12, 24), Vec3::new(0.0, 2.2, -6.0)),
            ("Cylinder", create_cylinder(0.75, 0.75, 2.0, 28), Vec3::new(3.5, 2.2, -5.5)),
            ("Cone", create_cone(0.95, 2.1, 28), Vec3::new(7.0, 2.2, -4.0)),
        ];
        for (name, bucket, pos) in showcase {
            let mesh = app.renderer.geometry.push_geometry(&bucket);
            let e = app.scene.spawn_entity(name, Transform::from_position(pos), None);
            app.scene.attach_mesh(e, mesh, chrome_mat, bucket.bounds);
        }

        app.hierarchy.selected_entity = Some(m1);
        app.tick_hook = Some(Box::new(move |ed, dt| {
            let t = ed.scene.time_sec;
            let w1 = 0.5 + 0.5 * (t * 1.1).sin();
            let w2 = 0.5 + 0.5 * (t * 1.1 + 1.57).cos();
            for inst in &mut ed.scene.instances {
                if inst.entity == m1 {
                    inst.vertex_anim.morph_weight = w1;
                } else if inst.entity == m2 {
                    inst.vertex_anim.morph_weight = w2;
                }
            }
            if let Some(mut tr) = ed.scene.transforms.local(m1) {
                tr.rotation = (Quat::from_rotation_y(dt * 0.6) * tr.rotation).normalize();
                ed.scene.transforms.set_local(m1, tr);
            }
        }));

        app
    });
}
