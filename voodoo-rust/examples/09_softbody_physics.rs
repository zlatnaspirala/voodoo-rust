use glam::Vec3;
use voodoo_core::Transform;
use voodoo_editor::app::VoodooEditorApp;
use voodoo_editor::run_example;
use voodoo_gltf::{
    PbrMaterialAsset, create_pbr_sphere, create_plane, create_subdivided_box,
};
use voodoo_physics::{SoftBodyKind, SoftBodyMesh, SphereObstacle};

fn main() {
    run_example("09 — XPBD Softbody Physics (Gel Cube, Gel Sphere & Cloth)", |rhi| {
        let mut app = VoodooEditorApp::new_blank(rhi);
        app.node_canvas.script_running = false;
        app.show_panels = false;
        app.controllers.orbit.distance = 13.5;
        app.controllers.orbit.pitch = -0.24;
        app.controllers.orbit.yaw = 0.25;
        app.controllers.orbit.target = Vec3::new(0.0, 2.1, 0.0);

        let floor_b = create_plane(26.0, 10);
        let floor_m = app.renderer.geometry.push_geometry(&floor_b);

        // Subdivided meshes whose vertex positions & normals stream live to MegaGeometryPool
        let mut gel_cube_b = create_subdivided_box(Vec3::splat(1.0), 6);
        gel_cube_b.bounds.radius *= 2.5;
        let gel_cube_m = app.renderer.geometry.push_geometry(&gel_cube_b);

        let mut gel_sphere_b = create_pbr_sphere(1.1, 18, 26);
        gel_sphere_b.bounds.radius *= 2.5;
        let gel_sphere_m = app.renderer.geometry.push_geometry(&gel_sphere_b);

        // Cloth grid: orient upright around (0, 0, 0) in local vertices before XPBD init
        let mut cloth_b = create_plane(1.9, 14);
        for v in &mut cloth_b.vertices {
            let x = v.position[0];
            let z = v.position[2];
            v.position = [x, -z, 0.0];
            v.normal = [0.0, 0.0, 1.0];
        }
        cloth_b.bounds.radius *= 2.5;
        let cloth_m = app.renderer.geometry.push_geometry(&cloth_b);

        // Rigid pedestal under gel sphere so you see soft deformation over an obstacle
        let pedestal_b = create_pbr_sphere(0.75, 18, 24);
        let pedestal_m = app.renderer.geometry.push_geometry(&pedestal_b);

        let floor_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "SoftStageMat".into(),
                base_color: [0.14, 0.16, 0.21, 1.0],
                metallic: 0.12,
                roughness: 0.36,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let jelly_cyan = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "GelCyan".into(),
                base_color: [0.16, 0.88, 0.94, 1.0],
                metallic: 0.08,
                roughness: 0.16,
                emissive: [0.02, 0.08, 0.10],
                ior: 1.45,
                transmission: 0.25,
            },
        );
        let jelly_coral = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "GelCoral".into(),
                base_color: [0.98, 0.36, 0.48, 1.0],
                metallic: 0.1,
                roughness: 0.18,
                emissive: [0.06, 0.01, 0.02],
                ior: 1.45,
                transmission: 0.2,
            },
        );
        let cloth_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "VelvetBanner".into(),
                base_color: [0.92, 0.72, 0.24, 1.0],
                metallic: 0.25,
                roughness: 0.45,
                emissive: [0.02, 0.01, 0.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let chrome_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "PedestalChrome".into(),
                base_color: [0.88, 0.91, 0.96, 1.0],
                metallic: 0.96,
                roughness: 0.10,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let floor = app.scene.spawn_entity("Floor", Transform::IDENTITY, None);
        app.scene.attach_mesh(floor, floor_m, floor_mat, floor_b.bounds);

        let ped_pos = Vec3::new(0.0, 0.72, 0.0);
        let pedestal = app
            .scene
            .spawn_entity("ChromeObstacle", Transform::from_position(ped_pos), None);
        app.scene
            .attach_mesh(pedestal, pedestal_m, chrome_mat, pedestal_b.bounds);

        // Softbody entities stay at Transform::IDENTITY because XPBD simulates directly in world coordinates
        let cube_e = app
            .scene
            .spawn_entity("SoftGelCube", Transform::IDENTITY, None);
        app.scene
            .attach_mesh(cube_e, gel_cube_m, jelly_cyan, gel_cube_b.bounds);

        let sphere_e = app
            .scene
            .spawn_entity("SoftGelSphere", Transform::IDENTITY, None);
        app.scene
            .attach_mesh(sphere_e, gel_sphere_m, jelly_coral, gel_sphere_b.bounds);

        let cloth_e = app
            .scene
            .spawn_entity("ClothBanner", Transform::IDENTITY, None);
        app.scene
            .attach_mesh(cloth_e, cloth_m, cloth_mat, cloth_b.bounds);

        let cube_drop = Vec3::new(-3.2, 4.8, 0.0);
        let sphere_drop = Vec3::new(0.15, 6.2, 0.0);
        let cloth_origin = Vec3::new(3.6, 3.8, 0.0);

        let mut cube_verts = gel_cube_b.vertices.clone();
        let mut sphere_verts = gel_sphere_b.vertices.clone();
        let mut cloth_verts = cloth_b.vertices.clone();

        let cube_pos: Vec<[f32; 3]> = cube_verts.iter().map(|v| v.position).collect();
        let sphere_pos: Vec<[f32; 3]> = sphere_verts.iter().map(|v| v.position).collect();
        let cloth_pos: Vec<[f32; 3]> = cloth_verts.iter().map(|v| v.position).collect();

        let mut soft_cube = SoftBodyMesh::from_indexed_mesh(
            &cube_pos,
            &gel_cube_b.lod_indices[0],
            cube_drop,
            SoftBodyKind::VolumetricGel,
            0.0022,
        );
        soft_cube.volume_stiffness = 0.24;

        let mut soft_sphere = SoftBodyMesh::from_indexed_mesh(
            &sphere_pos,
            &gel_sphere_b.lod_indices[0],
            sphere_drop,
            SoftBodyKind::VolumetricGel,
            0.0028,
        );
        soft_sphere.volume_stiffness = 0.22;
        soft_sphere.obstacles.push(SphereObstacle {
            center: ped_pos,
            radius: 0.79,
        });

        let mut soft_cloth = SoftBodyMesh::from_indexed_mesh(
            &cloth_pos,
            &cloth_b.lod_indices[0],
            cloth_origin,
            SoftBodyKind::Cloth,
            0.0004,
        );
        soft_cloth.pin_top_corners(0.75);

        let shared_state = std::rc::Rc::new(std::cell::RefCell::new((
            soft_cube,
            soft_sphere,
            soft_cloth,
            0.0022_f32,
            true,
        )));

        let tick_state = shared_state.clone();
        app.gpu_tick_hook = Some(Box::new(move |ed, rhi, dt| {
            let t = ed.scene.time_sec;
            let gravity = Vec3::new(0.0, -9.81, 0.0);
            let mut st = tick_state.borrow_mut();
            let wind_enabled = st.4;

            if ed.keys.just_r {
                st.0.reset_drop(cube_drop);
                st.1.reset_drop(sphere_drop);
            }
            if ed.keys.just_space {
                st.0.apply_poke_impulse(cube_drop * 0.3, 6.0, Vec3::new(2.0, 9.5, -1.5));
                st.1.apply_poke_impulse(ped_pos, 6.0, Vec3::new(-1.5, 9.5, 1.5));
            }

            // Step Gel Cube
            st.0.step(dt, gravity);
            st.0.write_to_mesh(|i, p, n| {
                cube_verts[i].position = p;
                cube_verts[i].normal = n;
            });
            ed.renderer
                .geometry
                .update_mesh_vertices(rhi, gel_cube_m, &cube_verts);

            // Step Gel Sphere
            st.1.step(dt, gravity);
            st.1.write_to_mesh(|i, p, n| {
                sphere_verts[i].position = p;
                sphere_verts[i].normal = n;
            });
            ed.renderer
                .geometry
                .update_mesh_vertices(rhi, gel_sphere_m, &sphere_verts);

            // Step Cloth Banner with dynamic wind gusts
            st.2.wind = if wind_enabled {
                Vec3::new((t * 1.3).sin() * 4.5, 1.2, 6.5 + (t * 2.7).cos() * 4.0)
            } else {
                Vec3::ZERO
            };
            st.2.step(dt, gravity * 0.65);
            st.2.write_to_mesh(|i, p, n| {
                cloth_verts[i].position = p;
                cloth_verts[i].normal = n;
            });
            ed.renderer
                .geometry
                .update_mesh_vertices(rhi, cloth_m, &cloth_verts);
        }));

        let hud_state = shared_state;
        app.hud_hook = Some(Box::new(move |_ed, ctx| {
            let mut st = hud_state.borrow_mut();
            let particle_total =
                st.0.particles.len() + st.1.particles.len() + st.2.particles.len();
            let constraint_total =
                st.0.constraints.len() + st.1.constraints.len() + st.2.constraints.len();

            egui::Window::new("XPBD Softbody Solver")
                .anchor(egui::Align2::LEFT_TOP, [14.0, 42.0])
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Particles: {particle_total} | XPBD Constraints: {constraint_total} (6 substeps/frame)"
                    ));
                    let mut comp = st.3;
                    if ui
                        .add(
                            egui::Slider::new(&mut comp, 0.0002..=0.012)
                                .logarithmic(true)
                                .text("Squish Compliance"),
                        )
                        .changed()
                    {
                        st.3 = comp;
                        st.0.set_compliance(comp);
                        st.1.set_compliance(comp);
                    }
                    ui.checkbox(&mut st.4, "Enable Cloth Wind Gusts");
                    ui.horizontal(|ui| {
                        if ui.button("Drop Again (R)").clicked() {
                            st.0.reset_drop(cube_drop);
                            st.1.reset_drop(sphere_drop);
                        }
                        if ui.button("Poke / Bounce (Space)").clicked() {
                            st.0.apply_poke_impulse(Vec3::ZERO, 12.0, Vec3::new(2.2, 9.5, -1.2));
                            st.1.apply_poke_impulse(Vec3::ZERO, 12.0, Vec3::new(-1.8, 9.5, 1.4));
                            st.2.apply_poke_impulse(cloth_origin, 5.0, Vec3::new(0.0, 2.0, 8.0));
                        }
                    });
                });
        }));

        app
    });
}
