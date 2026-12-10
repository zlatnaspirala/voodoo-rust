use glam::Vec3;
use voodoo_core::Transform;
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::run_example;
use voodoo_gltf::{PbrMaterialAsset, create_box, create_capsule, create_pbr_sphere, create_plane};
use voodoo_physics::{BodyDesc, BodyShape, MotionType};

fn main() {
    run_example("05 — Jolt Multi-Body Ragdoll Physics", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.controllers.orbit.distance = 14.0;

        let floor_b = create_plane(26.0, 8);
        let limb_b = create_capsule(0.22, 0.55, 8, 16);
        let torso_b = create_box(Vec3::new(0.45, 0.65, 0.25));
        let head_b = create_pbr_sphere(0.36, 18, 24);

        let floor_m = app.renderer.geometry.push_geometry(&floor_b);
        let limb_m = app.renderer.geometry.push_geometry(&limb_b);
        let torso_m = app.renderer.geometry.push_geometry(&torso_b);
        let head_m = app.renderer.geometry.push_geometry(&head_b);

        let floor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "GymMat".into(),
                base_color: [0.16, 0.18, 0.22, 1.0],
                metallic: 0.05,
                roughness: 0.45,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let suit_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "DummyOrange".into(),
                base_color: [0.96, 0.45, 0.14, 1.0],
                metallic: 0.25,
                roughness: 0.28,
                emissive: [0.02, 0.0, 0.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let visor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "ChromeHelmet".into(),
                base_color: [0.85, 0.90, 0.95, 1.0],
                metallic: 0.94,
                roughness: 0.12,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let floor = app
            .scene
            .spawn_entity("ArenaFloor", Transform::from_position(Vec3::ZERO), None);
        app.scene
            .attach_mesh(floor, floor_m, floor_mat, floor_b.bounds);

        // Multi-body ragdoll rig (8 dynamic rigid bodies + soft distance spring constraints)
        let part_specs = [
            ("Pelvis", Vec3::new(0.0, 5.5, 0.0), torso_m, torso_b.bounds, Vec3::new(0.38, 0.3, 0.25), 4.0, suit_mat),
            ("Chest", Vec3::new(0.0, 6.7, 0.0), torso_m, torso_b.bounds, Vec3::new(0.45, 0.5, 0.25), 5.0, suit_mat),
            ("Head", Vec3::new(0.0, 7.8, 0.0), head_m, head_b.bounds, Vec3::splat(0.36), 2.5, visor_mat),
            ("UpperArmL", Vec3::new(-0.9, 6.7, 0.0), limb_m, limb_b.bounds, Vec3::new(0.22, 0.65, 0.22), 2.0, suit_mat),
            ("UpperArmR", Vec3::new(0.9, 6.7, 0.0), limb_m, limb_b.bounds, Vec3::new(0.22, 0.65, 0.22), 2.0, suit_mat),
            ("ThighL", Vec3::new(-0.35, 4.3, 0.0), limb_m, limb_b.bounds, Vec3::new(0.22, 0.65, 0.22), 2.5, suit_mat),
            ("ThighR", Vec3::new(0.35, 4.3, 0.0), limb_m, limb_b.bounds, Vec3::new(0.22, 0.65, 0.22), 2.5, suit_mat),
        ];

        let mut bodies = Vec::new();
        for (name, pos, mesh, bounds, ext, mass, mat) in part_specs {
            let tr = Transform::from_position(pos);
            let e = app.scene.spawn_entity(name, tr, None);
            app.scene.attach_mesh(e, mesh, mat, bounds);
            app.physics.add_body(
                e,
                tr,
                BodyDesc {
                    shape: BodyShape::Box { half_extents: ext },
                    motion: MotionType::Dynamic,
                    mass,
                    restitution: 0.42,
                },
            );
            bodies.push((e, pos));
        }

        let links = [
            (0usize, 1usize, 1.15_f32),
            (1, 2, 1.05),
            (1, 3, 0.95),
            (1, 4, 0.95),
            (0, 5, 1.2),
            (0, 6, 1.2),
        ];

        app.hierarchy.selected_entity = Some(bodies[1].0);
        let mut launch_timer = 0.0_f32;
        app.tick_hook = Some(Box::new(move |ed, dt| {
            // Apply soft distance-preserving constraint impulses between ragdoll limbs
            for &(ia, ib, rest_len) in &links {
                let ea = bodies[ia].0;
                let eb = bodies[ib].0;
                if let (Some(ta), Some(tb)) =
                    (ed.scene.transforms.local(ea), ed.scene.transforms.local(eb))
                {
                    let delta = tb.translation - ta.translation;
                    let dist = delta.length().max(1e-4);
                    let err = dist - rest_len;
                    if err.abs() > 0.02 {
                        let corr = (delta / dist) * err * 18.0 * dt;
                        ed.physics.apply_impulse(ea, corr);
                        ed.physics.apply_impulse(eb, -corr);
                    }
                }
            }

            // Launch ragdoll every 4.5s for continuous showcase action
            launch_timer += dt;
            if launch_timer > 4.5 {
                launch_timer = 0.0;
                let side = ((ed.scene.time_sec * 1.7).sin()) * 8.0;
                ed.physics
                    .apply_impulse(bodies[1].0, Vec3::new(side, 32.0, -4.0));
            }
        }));

        app
    });
}
