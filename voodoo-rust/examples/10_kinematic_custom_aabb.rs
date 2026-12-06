use glam::Vec3;
use voodoo_core::{KinematicRole, Transform};
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::run_example;
use voodoo_gltf::{PbrMaterialAsset, create_box, create_plane, create_torus};

/// Non-physics custom AABB collision demo powered solely by `voodoo_core::KinematicCustomSystem`.
/// Zero Jolt / Ammo / Bullet dependencies: demonstrates `move_and_slide`, cheap step-up
/// stairs, non-blocking `TriggerZone` pickups, and slab `raycast_aabb` queries.
fn main() {
    run_example("10 — KinematicCustomSystem (Non-Physics Cheap AABB)", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.show_panels = false;

        let floor_b = create_plane(18.0, 10);
        let floor_m = app.renderer.geometry.push_geometry(&floor_b);
        let floor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "KinematicFloorMat".into(),
                base_color: [0.15, 0.18, 0.23, 1.0],
                metallic: 0.12,
                roughness: 0.52,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let floor_e = app.scene.spawn_entity("KinematicFloor", Transform::IDENTITY, None);
        app.scene.attach_mesh(floor_e, floor_m, floor_mat, floor_b.bounds);

        let wall_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "KinematicWallMat".into(),
                base_color: [0.24, 0.45, 0.78, 1.0],
                metallic: 0.3,
                roughness: 0.34,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let step_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "KinematicStepMat".into(),
                base_color: [0.35, 0.78, 0.52, 1.0],
                metallic: 0.25,
                roughness: 0.38,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let player_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "KinematicPlayerMat".into(),
                base_color: [0.98, 0.62, 0.16, 1.0],
                metallic: 0.45,
                roughness: 0.24,
                emissive: [0.06, 0.02, 0.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let trigger_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "KinematicTriggerMat".into(),
                base_color: [0.15, 0.96, 0.88, 1.0],
                metallic: 0.2,
                roughness: 0.18,
                emissive: [0.18, 1.15, 1.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        // Static AABB blockers (walls & cheap arcade step-up stairs)
        let blocker_specs = [
            ("Wall_North", Vec3::new(0.0, 1.1, -6.0), Vec3::new(6.5, 1.1, 0.5), wall_mat),
            ("Wall_East", Vec3::new(6.0, 1.1, 0.0), Vec3::new(0.5, 1.1, 6.0), wall_mat),
            ("Wall_West", Vec3::new(-6.0, 1.1, 0.0), Vec3::new(0.5, 1.1, 6.0), wall_mat),
            ("CenterPillar", Vec3::new(0.0, 1.2, -1.5), Vec3::new(1.1, 1.2, 1.1), wall_mat),
            ("Step_Low", Vec3::new(-3.2, 0.16, 2.2), Vec3::new(1.5, 0.16, 1.1), step_mat),
            ("Step_Mid", Vec3::new(-3.2, 0.34, 0.2), Vec3::new(1.5, 0.34, 1.1), step_mat),
            ("Step_Top", Vec3::new(-3.2, 0.52, -1.8), Vec3::new(1.5, 0.52, 1.1), step_mat),
        ];

        for (tag, center, half, mat) in blocker_specs {
            let b = create_box(half);
            let m = app.renderer.geometry.push_geometry(&b);
            let e = app.scene.spawn_entity(tag, Transform::from_position(center), None);
            app.scene.attach_mesh(e, m, mat, b.bounds);
            app.scene
                .kinematic
                .register_static_box(tag, center - half, center + half, Some(e));
        }

        // Non-blocking TriggerZone rings (overlap detection without collision response)
        let ring_b = create_torus(0.55, 0.14, 24, 14);
        let ring_m = app.renderer.geometry.push_geometry(&ring_b);
        let trigger_positions = [
            ("Trigger_East", Vec3::new(3.4, 0.85, -3.2)),
            ("Trigger_WestStairs", Vec3::new(-3.2, 1.65, -1.8)),
            ("Trigger_Center", Vec3::new(2.8, 0.85, 2.8)),
        ];
        let mut trigger_ids = Vec::new();
        for (tag, pos) in trigger_positions {
            let e = app.scene.spawn_entity(tag, Transform::from_position(pos), None);
            app.scene.attach_mesh(e, ring_m, trigger_mat, ring_b.bounds);
            let tid = app
                .scene
                .kinematic
                .register_trigger(tag, pos, Vec3::splat(0.7), Some(e));
            trigger_ids.push((tid, e));
        }

        // Kinematic Mover actor driven purely by AABB move_and_slide (NO rigid-body solver)
        let player_half = Vec3::new(0.55, 0.75, 0.55);
        let player_b = create_box(player_half);
        let player_m = app.renderer.geometry.push_geometry(&player_b);
        let player_start = Vec3::new(0.0, player_half.y, 3.6);
        let player_e = app
            .scene
            .spawn_entity("ArcadeMover", Transform::from_position(player_start), None);
        app.scene
            .attach_mesh(player_e, player_m, player_mat, player_b.bounds);
        let player_kid = app
            .scene
            .kinematic
            .register_mover("ArcadeMover", player_start, player_half, Some(player_e));
        if let Some(m) = app.scene.kinematic.get_mut(player_kid) {
            m.step_height = 0.42;
        }

        let mut auto_patrol = true;
        let mut vel_y = 0.0_f32;
        let mut score = 0_u32;
        let mut last_ray_text = String::from("Raycast ready");

        app.tick_hook = Some(Box::new(move |ed, dt| {
            // Spin trigger rings visually
            for &(_, te) in &trigger_ids {
                if let Some(mut tr) = ed.scene.transforms.local(te) {
                    tr.rotation *= glam::Quat::from_rotation_y(dt * 2.2);
                    ed.scene.transforms.set_local(te, tr);
                }
            }

            let manual_x = ed.keys.move_x();
            let manual_z = -ed.keys.move_z();
            if manual_x.abs() > 0.01 || manual_z.abs() > 0.01 {
                auto_patrol = false;
            }

            let move_dir = if auto_patrol {
                let t = ed.scene.time_sec * 0.9;
                Vec3::new(t.cos(), 0.0, t.sin()).normalize_or_zero()
            } else {
                Vec3::new(manual_x, 0.0, manual_z).normalize_or_zero()
            };

            let speed = if ed.keys.shift { 8.5 } else { 5.4 };
            let was_grounded = ed
                .scene
                .kinematic
                .get(player_kid)
                .map(|c| c.grounded)
                .unwrap_or(true);
            if was_grounded && ed.keys.just_space {
                vel_y = 7.8;
            } else if was_grounded && vel_y < 0.0 {
                vel_y = -0.5;
            }
            vel_y -= 20.0 * dt;

            let delta = Vec3::new(move_dir.x * speed * dt, vel_y * dt, move_dir.z * speed * dt);
            let res = ed.scene.kinematic.move_and_slide(player_kid, delta);
            if res.grounded && vel_y < 0.0 {
                vel_y = 0.0;
            }

            // Collect non-blocking trigger overlaps
            for tid in &res.trigger_overlaps {
                if let Some(trig) = ed.scene.kinematic.get_mut(*tid) {
                    if trig.role == KinematicRole::TriggerZone && trig.enabled {
                        trig.enabled = false;
                        score += 1;
                    }
                }
            }

            // Cheap AABB slab raycast forward from the mover
            let ray_dir = if move_dir.length_squared() > 0.01 {
                move_dir
            } else {
                Vec3::NEG_Z
            };
            last_ray_text = if let Some(hit) = ed.scene.kinematic.raycast_aabb(
                res.new_center,
                ray_dir,
                14.0,
                0x1, // StaticBlocker layer only
                Some(player_kid),
            ) {
                format!(
                    "Ray Hit: dist {:.2}m | normal ({:.0}, {:.0}, {:.0})",
                    hit.distance, hit.normal.x, hit.normal.y, hit.normal.z
                )
            } else {
                "Ray Hit: clear ahead (>14m)".to_string()
            };

            // Sync KinematicCustomSystem -> TransformPool
            ed.scene.kinematic.sync_to_transforms(&mut ed.scene.transforms);
            let _ = (&last_ray_text, score);
        }));

        app.hud_hook = Some(Box::new(|ed, ctx| {
            let mover = ed
                .scene
                .kinematic
                .find_by_tag("ArcadeMover")
                .and_then(|id| ed.scene.kinematic.get(id))
                .cloned();
            let active_triggers = ed
                .scene
                .kinematic
                .bodies
                .values()
                .filter(|b| b.role == KinematicRole::TriggerZone && b.enabled)
                .count();
            let total_triggers = ed
                .scene
                .kinematic
                .bodies
                .values()
                .filter(|b| b.role == KinematicRole::TriggerZone)
                .count();

            egui::Window::new("KinematicCustomSystem (Non-Physics)")
                .anchor(egui::Align2::LEFT_TOP, [14.0, 42.0])
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Core AABB Collision Solver (NOT real physics like Jolt/Ammo)");
                    if let Some(m) = mover {
                        ui.label(format!(
                            "Center: ({:.2}, {:.2}, {:.2}) | Grounded: {} | Colliders: {}",
                            m.center.x,
                            m.center.y,
                            m.center.z,
                            m.grounded,
                            ed.scene.kinematic.len()
                        ));
                    }
                    ui.label(format!(
                        "Triggers collected: {} / {} (use WASD/Arrows + Space)",
                        total_triggers.saturating_sub(active_triggers),
                        total_triggers
                    ));
                    if ui.button("Reset Mover & Triggers").clicked() {
                        for b in ed.scene.kinematic.bodies.values_mut() {
                            b.enabled = true;
                            if b.tag == "ArcadeMover" {
                                b.center = Vec3::new(0.0, b.half_extents.y, 3.6);
                            }
                        }
                        ed.scene
                            .kinematic
                            .sync_to_transforms(&mut ed.scene.transforms);
                    }
                });
        }));

        app
    });
}
