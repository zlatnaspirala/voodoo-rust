use glam::Vec3;
use voodoo_core::{LightData, LightKind, Transform};
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::input::{CameraControlMode, FpsPlatformBox};
use voodoo_editor::run_example;
use voodoo_gltf::{PbrMaterialAsset, create_box, create_pbr_sphere, create_plane, create_torus};
use voodoo_physics::{BodyDesc, BodyShape, MotionType};

fn main() {
    run_example("07 — First-Person Controller (WASD + Jump + Flashlight)", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.show_panels = false;
        app.controllers.active = CameraControlMode::FirstPerson;
        app.controllers.orbit.yaw = std::f32::consts::PI;
        app.controllers.orbit.pitch = -0.05;
        app.controllers.fps.feet_pos = Vec3::new(0.0, 0.0, 12.5);
        app.controllers.fps.arena_half_extent = 24.0;

        // Reduce ambient sun slightly so player's dynamic flashlight stands out clearly
        if let Some((_, sun)) = app.scene.lights.iter_mut().next() {
            sun.intensity = 2.4;
        }

        let torch_id = app.scene.lights.insert(LightData {
            kind: LightKind::Spot,
            position: app.controllers.fps.eye_position(),
            direction: Vec3::NEG_Z,
            color: Vec3::new(1.0, 0.94, 0.80),
            intensity: 26.0,
            range: 28.0,
            inner_cone_cos: 0.94,
            outer_cone_cos: 0.78,
            casts_shadows: false,
            volumetric_scattering: 0.45,
        });

        let floor_b = create_plane(26.0, 14);
        let crate_b = create_box(Vec3::splat(0.6));
        let torus_b = create_torus(1.4, 0.28, 28, 16);

        let floor_m = app.renderer.geometry.push_geometry(&floor_b);
        let crate_m = app.renderer.geometry.push_geometry(&crate_b);
        let torus_m = app.renderer.geometry.push_geometry(&torus_b);

        let floor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "FpsFloorMat".into(),
                base_color: [0.16, 0.19, 0.24, 1.0],
                metallic: 0.14,
                roughness: 0.48,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let plat_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "FpsPlatformMat".into(),
                base_color: [0.24, 0.44, 0.76, 1.0],
                metallic: 0.35,
                roughness: 0.32,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let pillar_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "FpsPillarMat".into(),
                base_color: [0.85, 0.88, 0.94, 1.0],
                metallic: 0.85,
                roughness: 0.18,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let crate_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "FpsCrateMat".into(),
                base_color: [0.96, 0.56, 0.18, 1.0],
                metallic: 0.22,
                roughness: 0.38,
                emissive: [0.04, 0.01, 0.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let neon_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "FpsNeonMat".into(),
                base_color: [0.15, 0.95, 0.88, 1.0],
                metallic: 0.2,
                roughness: 0.15,
                emissive: [0.2, 1.4, 1.3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let floor = app.scene.spawn_entity("ArenaFloor", Transform::IDENTITY, None);
        app.scene.attach_mesh(floor, floor_m, floor_mat, floor_b.bounds);

        // Walkable stairs & elevated parkour platforms
        let platform_specs = [
            ("Step_1", Vec3::new(-4.0, 0.35, 3.0), Vec3::new(1.8, 0.35, 1.6), plat_mat),
            ("Step_2", Vec3::new(-4.0, 0.85, -0.5), Vec3::new(1.8, 0.85, 1.6), plat_mat),
            ("HighDeck", Vec3::new(0.0, 1.45, -5.0), Vec3::new(4.2, 1.45, 2.4), pillar_mat),
            ("BridgeSide", Vec3::new(5.5, 1.1, -1.0), Vec3::new(1.8, 1.1, 3.2), plat_mat),
        ];
        for (name, center, half, mat) in platform_specs {
            let b = create_box(half);
            let m = app.renderer.geometry.push_geometry(&b);
            let e = app.scene.spawn_entity(name, Transform::from_position(center), None);
            app.scene.attach_mesh(e, m, mat, b.bounds);
            app.controllers.fps.platforms.push(FpsPlatformBox {
                min: center - half,
                max: center + half,
            });
        }

        // Dynamic physics crates the player can blast with 'E' / HUD button
        let mut crate_entities = Vec::new();
        for i in 0..6 {
            let pos = Vec3::new((i as f32 - 2.5) * 1.9, 1.2 + (i % 2) as f32 * 1.4, 2.0);
            let tr = Transform::from_position(pos);
            let e = app.scene.spawn_entity(format!("PhysicsCrate_{i}"), tr, None);
            app.scene.attach_mesh(e, crate_m, crate_mat, crate_b.bounds);
            app.physics.add_body(
                e,
                tr,
                BodyDesc {
                    shape: BodyShape::Box {
                        half_extents: Vec3::splat(0.6),
                    },
                    motion: MotionType::Dynamic,
                    mass: 1.5,
                    restitution: 0.55,
                },
            );
            crate_entities.push(e);
        }

        // Floating glowing beacon torus above HighDeck
        let beacon_b = create_pbr_sphere(0.45, 16, 24);
        let beacon_m = app.renderer.geometry.push_geometry(&beacon_b);
        let portal = app
            .scene
            .spawn_entity("GoalPortalRing", Transform::from_position(Vec3::new(0.0, 4.7, -5.0)), None);
        app.scene.attach_mesh(portal, torus_m, neon_mat, torus_b.bounds);
        let beacon_core = app
            .scene
            .spawn_entity("GoalCore", Transform::from_position(Vec3::new(0.0, 4.7, -5.0)), None);
        app.scene.attach_mesh(beacon_core, beacon_m, neon_mat, beacon_b.bounds);

        let mut torch_on = true;
        let mut fire_requested = false;
        let fire_impulses = move |ed: &mut VoodooEditorApp| {
            let eye = ed.controllers.fps.eye_position();
            let dir = ed.scene.camera.forward.normalize_or_zero();
            for &ce in &crate_entities {
                if let Some(tr) = ed.scene.transforms.local(ce) {
                    let to_box = tr.translation - eye;
                    let dist = to_box.length().max(0.2);
                    if dist < 16.0 && to_box.normalize_or_zero().dot(dir) > 0.72 {
                        ed.physics
                            .apply_impulse(ce, dir * (28.0 / dist.sqrt()) + Vec3::new(0.0, 7.5, 0.0));
                    }
                }
            }
        };

        // Keep copies for tick_hook vs hud_hook via shared scene updates
        let crate_entities_hud = {
            let mut list = Vec::new();
            for (eid, meta) in &app.scene.entities {
                if meta.name.starts_with("PhysicsCrate_") {
                    list.push(eid);
                }
            }
            list
        };

        app.tick_hook = Some(Box::new(move |ed, dt| {
            if let Some(mut tr) = ed.scene.transforms.local(portal) {
                tr.rotation *= glam::Quat::from_rotation_y(dt * 1.4);
                ed.scene.transforms.set_local(portal, tr);
            }
            if ed.keys.just_f {
                torch_on = !torch_on;
            }
            if ed.keys.just_e || fire_requested {
                fire_requested = false;
                fire_impulses(ed);
            }
            if let Some(spot) = ed.scene.lights.get_mut(torch_id) {
                spot.position = ed.controllers.fps.eye_position() + ed.scene.camera.forward * 0.35;
                spot.direction = ed.scene.camera.forward;
                spot.intensity = if torch_on { 26.0 } else { 0.0 };
            }
        }));

        app.hud_hook = Some(Box::new(move |ed, ctx| {
            // Center crosshair
            let screen = ctx.screen_rect();
            let c = screen.center();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("fps_crosshair"),
            ));
            let col = egui::Color32::from_rgba_unmultiplied(120, 245, 255, 210);
            painter.line_segment([c - egui::vec2(8.0, 0.0), c - egui::vec2(3.0, 0.0)], (1.5, col));
            painter.line_segment([c + egui::vec2(3.0, 0.0), c + egui::vec2(8.0, 0.0)], (1.5, col));
            painter.line_segment([c - egui::vec2(0.0, 8.0), c - egui::vec2(0.0, 3.0)], (1.5, col));
            painter.line_segment([c + egui::vec2(0.0, 3.0), c + egui::vec2(0.0, 8.0)], (1.5, col));

            egui::Window::new("FPS Controller")
                .anchor(egui::Align2::LEFT_TOP, [14.0, 42.0])
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Pos: ({:.1}, {:.1}, {:.1})  |  {}",
                        ed.controllers.fps.feet_pos.x,
                        ed.controllers.fps.feet_pos.y,
                        ed.controllers.fps.feet_pos.z,
                        if ed.controllers.fps.grounded { "GROUNDED" } else { "AIRBORNE" }
                    ));
                    ui.label("Controls: WASD/Arrows move | Shift sprint | Space jump");
                    ui.label("Look: Left/Right Mouse Drag | E push crate | F toggle torch");
                    ui.horizontal(|ui| {
                        if ui.button("Jump (Space)").clicked() && ed.controllers.fps.grounded {
                            ed.controllers.fps.vel.y = ed.controllers.fps.jump_speed;
                            ed.controllers.fps.grounded = false;
                        }
                        if ui.button("Push Crates (E)").clicked() {
                            let eye = ed.controllers.fps.eye_position();
                            let dir = ed.scene.camera.forward.normalize_or_zero();
                            for &ce in &crate_entities_hud {
                                if let Some(tr) = ed.scene.transforms.local(ce) {
                                    let to_box = tr.translation - eye;
                                    let dist = to_box.length().max(0.2);
                                    if dist < 18.0 && to_box.normalize_or_zero().dot(dir) > 0.65 {
                                        ed.physics.apply_impulse(
                                            ce,
                                            dir * (28.0 / dist.sqrt()) + Vec3::new(0.0, 7.5, 0.0),
                                        );
                                    }
                                }
                            }
                        }
                        if ui.button("Toggle Torch (F)").clicked() {
                            if let Some(spot) = ed.scene.lights.get_mut(torch_id) {
                                spot.intensity = if spot.intensity > 1.0 { 0.0 } else { 26.0 };
                            }
                        }
                        if ui.button("Reset Spawn").clicked() {
                            ed.controllers.fps.feet_pos = Vec3::new(0.0, 0.0, 12.5);
                            ed.controllers.fps.vel = Vec3::ZERO;
                            ed.controllers.orbit.yaw = std::f32::consts::PI;
                            ed.controllers.orbit.pitch = -0.05;
                        }
                    });
                });
        }));

        app
    });
}
