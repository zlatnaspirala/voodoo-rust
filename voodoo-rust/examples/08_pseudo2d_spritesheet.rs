use glam::Vec3;
use voodoo_core::{LightData, LightKind, SpriteSheetAnim, Transform};
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::input::CameraControlMode;
use voodoo_editor::run_example;
use voodoo_gltf::{PbrMaterialAsset, create_box, create_plane, create_sprite_quad};

fn main() {
    run_example("08 — Orthographic Pseudo-2D Spritesheet Platformer", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.show_panels = false;
        app.controllers.active = CameraControlMode::Ortho2D;
        app.controllers.ortho_height = 10.5;
        app.controllers.orbit.distance = 24.0;
        app.controllers.orbit.target = Vec3::new(0.0, 2.2, 0.0);
        app.renderer.settings.enable_ssr = false;

        // Warm 2.5D key light so 3D platforms cast crisp shadows behind pseudo-2D sprites
        if let Some((_, sun)) = app.scene.lights.iter_mut().next() {
            sun.direction = Vec3::new(-0.35, -0.78, -0.52).normalize();
            sun.intensity = 4.2;
        }

        let quad_b = create_sprite_quad(1.5, 1.5);
        let tile_quad_b = create_sprite_quad(1.2, 1.2);
        let floor_b = create_plane(26.0, 8);

        let quad_m = app.renderer.geometry.push_geometry(&quad_b);
        let tile_quad_m = app.renderer.geometry.push_geometry(&tile_quad_b);
        let floor_m = app.renderer.geometry.push_geometry(&floor_b);

        let floor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "Pseudo2DFloor".into(),
                base_color: [0.14, 0.16, 0.22, 1.0],
                metallic: 0.06,
                roughness: 0.72,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let sprite_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "SpriteTintWhite".into(),
                base_color: [1.0, 1.0, 1.0, 1.0],
                metallic: 0.02,
                roughness: 0.78,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let platform_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "Pseudo2DPlatform".into(),
                base_color: [0.22, 0.36, 0.32, 1.0],
                metallic: 0.15,
                roughness: 0.55,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let floor = app
            .scene
            .spawn_entity("GroundStage", Transform::from_position(Vec3::new(0.0, 0.0, 0.0)), None);
        app.scene
            .attach_mesh(floor, floor_m, floor_mat, floor_b.bounds);

        // Background 2.5D parallax wall of stone brick sprites (frame 24) + animated torches (27..30)
        for i in -8..=8 {
            let x = i as f32 * 2.2;
            let brick = app.scene.spawn_entity(
                format!("BgBrick_{i}"),
                Transform::from_position(Vec3::new(x, 0.6, -2.6)),
                None,
            );
            app.scene.attach_sprite(
                brick,
                tile_quad_m,
                sprite_mat,
                tile_quad_b.bounds,
                SpriteSheetAnim {
                    enabled: true,
                    cols: 8,
                    rows: 4,
                    start_frame: if i % 2 == 0 { 24 } else { 25 },
                    frame_count: 1,
                    fps: 0.0,
                    flip_x: false,
                    billboard_y: false,
                },
            );

            if i % 4 == 0 {
                let torch = app.scene.spawn_entity(
                    format!("BgTorch_{i}"),
                    Transform::from_position(Vec3::new(x, 2.0, -2.2)),
                    None,
                );
                app.scene.attach_sprite(
                    torch,
                    tile_quad_m,
                    sprite_mat,
                    tile_quad_b.bounds,
                    SpriteSheetAnim {
                        enabled: true,
                        cols: 8,
                        rows: 4,
                        start_frame: 27,
                        frame_count: 4,
                        fps: 9.0,
                        flip_x: false,
                        billboard_y: false,
                    },
                );
                app.scene.lights.insert(LightData {
                    kind: LightKind::Point,
                    position: Vec3::new(x, 2.2, -1.2),
                    direction: Vec3::NEG_Y,
                    color: Vec3::new(1.0, 0.62, 0.22),
                    intensity: 14.0,
                    range: 9.0,
                    inner_cone_cos: 1.0,
                    outer_cone_cos: 0.5,
                    casts_shadows: false,
                    volumetric_scattering: 0.3,
                });
            }
        }

        // Walkable 3D pseudo-2D platforms (min_x, max_x, top_y)
        let plat_defs = [
            (-5.0_f32, -1.5_f32, 1.8_f32),
            (1.2, 5.2, 2.6),
            (-2.0, 2.0, 4.3),
            (7.0, 10.5, 2.0),
        ];
        for (idx, &(x0, x1, top_y)) in plat_defs.iter().enumerate() {
            let w = x1 - x0;
            let cx = 0.5 * (x0 + x1);
            let h = 0.28;
            let b = create_box(Vec3::new(w * 0.5, h, 0.8));
            let m = app.renderer.geometry.push_geometry(&b);
            let pe = app.scene.spawn_entity(
                format!("Platform2D_{idx}"),
                Transform::from_position(Vec3::new(cx, top_y - h, 0.0)),
                None,
            );
            app.scene.attach_mesh(pe, m, platform_mat, b.bounds);
        }

        // Portal banner sprite at goal right side (frame 31)
        let goal = app
            .scene
            .spawn_entity("GoalBanner", Transform::from_position(Vec3::new(9.2, 2.75, -0.3)), None);
        app.scene.attach_sprite(
            goal,
            quad_m,
            sprite_mat,
            quad_b.bounds,
            SpriteSheetAnim {
                enabled: true,
                cols: 8,
                rows: 4,
                start_frame: 31,
                frame_count: 1,
                fps: 0.0,
                flip_x: false,
                billboard_y: false,
            },
        );

        // Hero Knight Spritesheet (row 0 frames 0..7)
        let hero_start = Vec3::new(-7.0, 0.75, 0.2);
        let hero = app
            .scene
            .spawn_entity("HeroKnightSprite", Transform::from_position(hero_start), None);
        app.scene.attach_sprite(
            hero,
            quad_m,
            sprite_mat,
            quad_b.bounds,
            SpriteSheetAnim {
                enabled: true,
                cols: 8,
                rows: 4,
                start_frame: 0,
                frame_count: 8,
                fps: 11.0,
                flip_x: false,
                billboard_y: false,
            },
        );

        // Enemy Slime Spritesheets (row 2 frames 16..23)
        let slime_a = app
            .scene
            .spawn_entity("SlimeA", Transform::from_position(Vec3::new(3.2, 3.25, 0.2)), None);
        app.scene.attach_sprite(
            slime_a,
            quad_m,
            sprite_mat,
            quad_b.bounds,
            SpriteSheetAnim {
                enabled: true,
                cols: 8,
                rows: 4,
                start_frame: 16,
                frame_count: 8,
                fps: 9.0,
                flip_x: false,
                billboard_y: false,
            },
        );

        let slime_b = app
            .scene
            .spawn_entity("SlimeB", Transform::from_position(Vec3::new(0.0, 0.75, 0.2)), None);
        app.scene.attach_sprite(
            slime_b,
            quad_m,
            sprite_mat,
            quad_b.bounds,
            SpriteSheetAnim {
                enabled: true,
                cols: 8,
                rows: 4,
                start_frame: 16,
                frame_count: 8,
                fps: 8.0,
                flip_x: true,
                billboard_y: false,
            },
        );

        // Spinning Gold Coin Spritesheets (row 1 frames 8..15)
        let coin_positions = [
            Vec3::new(-3.2, 2.7, 0.15),
            Vec3::new(2.8, 3.5, 0.15),
            Vec3::new(0.0, 5.2, 0.15),
            Vec3::new(8.5, 2.9, 0.15),
        ];
        let mut coins = Vec::new();
        for (i, &pos) in coin_positions.iter().enumerate() {
            let c = app
                .scene
                .spawn_entity(format!("Coin_{i}"), Transform::from_position(pos), None);
            app.scene.attach_sprite(
                c,
                tile_quad_m,
                sprite_mat,
                tile_quad_b.bounds,
                SpriteSheetAnim {
                    enabled: true,
                    cols: 8,
                    rows: 4,
                    start_frame: 8,
                    frame_count: 8,
                    fps: 12.0,
                    flip_x: false,
                    billboard_y: false,
                },
            );
            coins.push((c, pos, true));
        }

        let mut hero_pos = hero_start;
        let mut hero_vy = 0.0_f32;
        let mut hero_grounded = true;
        let mut hero_facing_left = false;
        let mut collected_count = 0_u32;

        app.tick_hook = Some(Box::new(move |ed, dt| {
            let move_x = ed.keys.move_x();
            let jump_pressed = ed.keys.space || ed.keys.w || ed.keys.up;
            let speed = if ed.keys.shift { 8.4 } else { 5.8 };

            let prev_bottom = hero_pos.y - 0.72;
            hero_pos.x = (hero_pos.x + move_x * speed * dt).clamp(-12.0, 12.0);
            if move_x < -0.05 {
                hero_facing_left = true;
            } else if move_x > 0.05 {
                hero_facing_left = false;
            }

            if hero_grounded && jump_pressed {
                hero_vy = 10.6;
                hero_grounded = false;
            }
            hero_vy -= 24.0 * dt;
            hero_pos.y += hero_vy * dt;

            let mut support_y = 0.0_f32;
            for &(x0, x1, top_y) in &plat_defs {
                if hero_pos.x >= x0 - 0.35
                    && hero_pos.x <= x1 + 0.35
                    && prev_bottom >= top_y - 0.25
                    && hero_vy <= 0.0
                {
                    support_y = support_y.max(top_y);
                }
            }
            if hero_pos.y - 0.72 <= support_y {
                hero_pos.y = support_y + 0.72;
                hero_vy = 0.0;
                hero_grounded = true;
            } else {
                hero_grounded = false;
            }

            if let Some(mut tr) = ed.scene.transforms.local(hero) {
                tr.translation = hero_pos;
                ed.scene.transforms.set_local(hero, tr);
            }

            // Animate Slimes patrolling
            let t = ed.scene.time_sec;
            let sx_a = 3.2 + (t * 1.4).sin() * 1.5;
            if let Some(mut tr) = ed.scene.transforms.local(slime_a) {
                tr.translation.x = sx_a;
                ed.scene.transforms.set_local(slime_a, tr);
            }
            let sx_b = 0.0 + (t * 1.1).cos() * 4.5;
            if let Some(mut tr) = ed.scene.transforms.local(slime_b) {
                tr.translation.x = sx_b;
                ed.scene.transforms.set_local(slime_b, tr);
            }

            // Update Hero & Slime sprite animation parameters
            for inst in &mut ed.scene.instances {
                if inst.entity == hero {
                    inst.sprite.flip_x = hero_facing_left;
                    if move_x.abs() > 0.05 {
                        inst.sprite.frame_count = 8;
                        inst.sprite.fps = if ed.keys.shift { 15.0 } else { 11.0 };
                    } else {
                        inst.sprite.frame_count = 2;
                        inst.sprite.fps = 3.0;
                    }
                } else if inst.entity == slime_a {
                    inst.sprite.flip_x = (t * 1.4).cos() < 0.0;
                } else if inst.entity == slime_b {
                    inst.sprite.flip_x = -(t * 1.1).sin() < 0.0;
                }
            }

            // Bob coins & check collection
            for (coin_id, base_pos, active) in &mut coins {
                if !*active {
                    continue;
                }
                let dist = (hero_pos - *base_pos).truncate().length();
                if dist < 1.1 {
                    *active = false;
                    collected_count += 1;
                    for inst in &mut ed.scene.instances {
                        if inst.entity == *coin_id {
                            inst.visible = false;
                        }
                    }
                } else if let Some(mut tr) = ed.scene.transforms.local(*coin_id) {
                    tr.translation.y = base_pos.y + (t * 3.5 + base_pos.x).sin() * 0.18;
                    ed.scene.transforms.set_local(*coin_id, tr);
                }
            }

            // Smooth horizontal ortho camera follow
            let desired = Vec3::new(hero_pos.x * 0.65, (hero_pos.y * 0.35 + 1.8).max(1.8), 0.0);
            ed.controllers.orbit.target = ed.controllers.orbit.target.lerp(desired, (dt * 6.0).clamp(0.0, 1.0));

            let _ = collected_count;
        }));

        app.hud_hook = Some(Box::new(move |ed, ctx| {
            let remaining = ed
                .scene
                .instances
                .iter()
                .filter(|inst| {
                    ed.scene
                        .entities
                        .get(inst.entity)
                        .map(|m| m.name.starts_with("Coin_") && inst.visible)
                        .unwrap_or(false)
                })
                .count();
            egui::Window::new("Pseudo-2D Ortho Stage")
                .anchor(egui::Align2::LEFT_TOP, [14.0, 42.0])
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Projection: Orthographic (H={:.1}) | Coins: {}/4",
                        ed.controllers.ortho_height,
                        4 - remaining
                    ));
                    ui.label("Controls: A/D or Left/Right move | Space/W jump | Wheel zoom");
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut ed.controllers.ortho_height, 5.0..=22.0).text("Ortho Zoom"));
                    });
                    ui.horizontal(|ui| {
                        let left_btn = ui.button("< Left");
                        ed.keys.a = left_btn.is_pointer_button_down_on();
                        let right_btn = ui.button("Right >");
                        ed.keys.d = right_btn.is_pointer_button_down_on();
                        if ui.button("Jump ^").clicked() {
                            ed.keys.space = true;
                        }
                    });
                });
        }));

        app
    });
}
