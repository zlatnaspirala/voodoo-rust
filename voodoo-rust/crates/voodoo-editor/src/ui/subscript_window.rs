use crate::assets::AssetRegistry;
use crate::project::SubScriptData;
use crate::ui::hierarchy::PendingSpawnKind;
use crate::ui::node_canvas::NodeCanvasState;
use egui::{Color32, FontId, Pos2, Rect, RichText, Shape, Stroke, Vec2};
use glam::{EulerRot, Mat4, Quat, Vec3};
use std::collections::HashMap;
use voodoo_core::{EntityId, MeshId, Scene};
use voodoo_gltf::GeometryBucket;
use voodoo_physics::{BodyDesc, BodyShape, MotionType, PhysicsWorld};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubScriptViewMode {
    SplitBoth,
    VisualScriptOnly,
    PreviewOnly,
}

pub fn cylinder_convex_points(radius: f32, half_height: f32) -> Vec<[f32; 3]> {
    let segments = 16;
    let mut points = Vec::with_capacity(segments * 2);
    for i in 0..segments {
        let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
        let x = radius * angle.cos();
        let z = radius * angle.sin();
        points.push([x, half_height, z]);
        points.push([x, -half_height, z]);
    }
    points
}

pub struct SubScriptWindowState {
    pub is_open: bool,
    pub is_maximized: bool,
    pub active_root_entity: Option<EntityId>,
    pub selected_child: Option<EntityId>,
    pub node_canvas: NodeCanvasState,
    pub view_mode: SubScriptViewMode,
    pub preview_yaw: f32,
    pub preview_pitch: f32,
    pub preview_zoom: f32,
    pub preview_pan: Vec2,
    pub preview_wireframe: bool,
    pub preview_show_grid: bool,
    pub preview_lighting: bool,
    pub preview_show_colliders: bool,
    pub save_status: String,
    pub is_saved: bool,
    pub pending_add_child: Option<PendingSpawnKind>,
    pub pending_add_child_light: bool,
    pub pending_close: bool,
    pub pending_delete_child: Option<EntityId>,
    pub controller_notice: Option<String>,
}

impl Default for SubScriptWindowState {
    fn default() -> Self {
        let mut node_canvas = NodeCanvasState::default();
        node_canvas.active_tab = crate::ui::node_canvas::GraphEditorTab::VisualScript;
        Self {
            is_open: false,
            is_maximized: false,
            active_root_entity: None,
            selected_child: None,
            node_canvas,
            view_mode: SubScriptViewMode::SplitBoth,
            preview_yaw: 0.75,
            preview_pitch: 0.45,
            preview_zoom: 1.0,
            preview_pan: Vec2::ZERO,
            preview_wireframe: true,
            preview_show_grid: true,
            preview_lighting: true,
            preview_show_colliders: true,
            save_status: "Saved".into(),
            is_saved: true,
            pending_add_child: None,
            pending_add_child_light: false,
            pending_close: false,
            pending_delete_child: None,
            controller_notice: None,
        }
    }
}

impl SubScriptWindowState {
    pub fn open_for_entity(&mut self, root_eid: EntityId, sub_script: &SubScriptData) {
        self.is_open = true;
        self.active_root_entity = Some(root_eid);
        self.selected_child = Some(root_eid);
        self.node_canvas.set_script_graph(sub_script.graph.clone());
        self.node_canvas.modified = false;
        self.is_saved = true;
        self.save_status = "Saved".into();
        self.controller_notice = None;
        self.preview_pan = Vec2::ZERO;
    }

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        scene: &mut Scene,
        sub_scripts: &mut HashMap<EntityId, SubScriptData>,
        assets: &AssetRegistry,
        physics: &mut PhysicsWorld,
        entity_physics_desc: &mut HashMap<EntityId, BodyDesc>,
        mesh_buckets: &HashMap<MeshId, GeometryBucket>,
    ) {
        if !self.is_open {
            return;
        }

        let Some(root_eid) = self.active_root_entity else {
            self.is_open = false;
            return;
        };

        if !scene.entities.contains_key(root_eid) {
            self.is_open = false;
            self.active_root_entity = None;
            return;
        }

        let root_name = scene
            .entities
            .get(root_eid)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| "RootObject".into());

        if !sub_scripts.contains_key(&root_eid) {
            sub_scripts.insert(root_eid, SubScriptData::new(&root_name, false));
        }

        if self.node_canvas.modified {
            self.is_saved = false;
            self.save_status = "Unsaved Changes".into();
        }

        // Dim the editor behind the isolated sub-scene workspace.
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("subscript_backdrop_dimmer"),
        ))
        .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(6, 8, 12, 225));

        let mut is_window_open = true;
        if self.is_maximized {
            // An Area fills the actual screen rect. Window's fixed_size constrained its
            // outer frame, but its auto-sized content kept collapsing vertically.
            egui::Area::new(egui::Id::new("subscript_studio_fullscreen"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .default_size(screen.size())
                .show(ctx, |ui| {
                    ui.set_max_size(screen.size());
                    ui.set_min_size(screen.size());
                    egui::Frame::window(&ctx.style())
                        .fill(Color32::from_rgb(16, 20, 28))
                        .stroke(Stroke::new(1.5_f32, Color32::from_rgb(55, 72, 100)))
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            let content_size = screen.size() - Vec2::splat(24.0);
                            ui.set_max_size(content_size);
                            ui.set_min_size(content_size);
                            self.draw_studio_contents(
                                ui, root_eid, &root_name, scene, sub_scripts, assets,
                                physics, entity_physics_desc, mesh_buckets,
                            );
                        });
                });
        } else {
            let window_title = format!("💎 Standalone Sub-Scene & Script Studio — [{root_name}]");
            egui::Window::new(window_title)
                .open(&mut is_window_open)
                .collapsible(false)
                .resizable(true)
                .default_size(egui::Vec2::new(1180.0, 740.0))
                .min_size(egui::Vec2::new(840.0, 520.0))
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(Color32::from_rgb(16, 20, 28))
                        .stroke(Stroke::new(1.5_f32, Color32::from_rgb(55, 72, 100)))
                        .inner_margin(8.0),
                )
                .show(ctx, |ui| {
                    self.draw_studio_contents(
                        ui, root_eid, &root_name, scene, sub_scripts, assets,
                        physics, entity_physics_desc, mesh_buckets,
                    );
                });
        }

        if !is_window_open {
            self.pending_close = true;
        }
    }

    fn draw_studio_contents(
        &mut self,
        ui: &mut egui::Ui,
        root_eid: EntityId,
        root_name: &str,
        scene: &mut Scene,
        sub_scripts: &mut HashMap<EntityId, SubScriptData>,
        assets: &AssetRegistry,
        physics: &mut PhysicsWorld,
        entity_physics_desc: &mut HashMap<EntityId, BodyDesc>,
        mesh_buckets: &HashMap<MeshId, GeometryBucket>,
    ) {
        self.draw_header(ui, root_eid, root_name, sub_scripts);
        ui.separator();

        ui.horizontal(|ui| {
            let panel_height = ui.available_height();
            ui.allocate_ui_with_layout(
                Vec2::new(280.0, panel_height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    self.draw_left_hierarchy(
                        ui, root_eid, root_name, scene, physics, entity_physics_desc,
                    );
                },
            );
            ui.separator();
            let right_size = ui.available_size();
            ui.allocate_ui_with_layout(
                right_size,
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    self.draw_main_area(
                        ui, root_eid, root_name, scene, assets, entity_physics_desc, mesh_buckets,
                    );
                },
            );
        });
    }

    fn draw_header(
        &mut self,
        ui: &mut egui::Ui,
        root_eid: EntityId,
        root_name: &str,
        sub_scripts: &mut HashMap<EntityId, SubScriptData>,
    ) {
        ui.horizontal(|ui| {
            // Parent Badge & Name
            ui.label(RichText::new("👑 Parent Root:").color(Color32::from_rgb(250, 204, 21)).strong());
            ui.heading(root_name);

            ui.separator();

            // Controller Status Checkbox and Badge
            let mut is_controller = sub_scripts
                .get(&root_eid)
                .map(|ss| ss.is_controller)
                .unwrap_or(false);

            if ui.checkbox(&mut is_controller, "Mark as Controller").changed() {
                if let Some(ss) = sub_scripts.get_mut(&root_eid) {
                    ss.is_controller = is_controller;
                }
                if is_controller {
                    let cur_id = sub_scripts
                        .get(&root_eid)
                        .map(|ss| ss.id.clone())
                        .unwrap_or_default();
                    let mut unassigned_from = Vec::new();
                    for (other_eid, other_ss) in sub_scripts.iter_mut() {
                        if *other_eid != root_eid && (other_ss.is_controller || other_ss.id == cur_id) {
                            other_ss.is_controller = false;
                            unassigned_from.push(*other_eid);
                        }
                    }
                    if !unassigned_from.is_empty() {
                        self.controller_notice = Some(format!(
                            "Controller assigned uniquely to {root_name}. Unassigned from previous controller object(s)."
                        ));
                    } else {
                        self.controller_notice = Some(format!("{root_name} is now the scene Controller."));
                    }
                } else {
                    self.controller_notice = Some(format!("{root_name} controller status cleared."));
                }
                self.is_saved = false;
                self.save_status = "Unsaved Changes".into();
            }

            if is_controller {
                ui.colored_label(Color32::from_rgb(34, 197, 94), "[🎮 Active Controller]");
            } else {
                ui.colored_label(Color32::from_rgb(125, 211, 252), "[📜 Standard Sub-Script]");
            }

            ui.separator();

            // Save status & action
            if self.is_saved {
                ui.colored_label(Color32::from_rgb(74, 222, 128), "● Saved");
            } else {
                ui.colored_label(Color32::from_rgb(251, 146, 60), "● Unsaved Changes");
            }

            if ui.button("💾 Save Sub-Script").clicked() {
                if let Some(ss) = sub_scripts.get_mut(&root_eid) {
                    ss.graph = self.node_canvas.script_graph.clone();
                    self.node_canvas.recompile_script();
                    self.node_canvas.modified = false;
                    self.is_saved = true;
                    self.save_status = "Saved".into();
                }
            }

            ui.separator();

            // View modes
            ui.label("Layout:");
            ui.selectable_value(&mut self.view_mode, SubScriptViewMode::SplitBoth, "◫ Split Both");
            ui.selectable_value(&mut self.view_mode, SubScriptViewMode::PreviewOnly, "🌐 3D Sub-Scene");
            ui.selectable_value(&mut self.view_mode, SubScriptViewMode::VisualScriptOnly, "📜 Script Graph");

            // Right-aligned Window Management Buttons
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new("✕ Close Sub-Scene").fill(Color32::from_rgb(180, 45, 55)))
                    .clicked()
                {
                    self.pending_close = true;
                }

                let max_btn_label = if self.is_maximized { "❐" } else { "⛶" };
                if ui.small_button(max_btn_label)
                    .on_hover_text(if self.is_maximized { "Restore sub-scene window" } else { "Maximize sub-scene window" })
                    .clicked()
                {
                    self.is_maximized = !self.is_maximized;
                }
            });
        });

        if let Some(ref notice) = self.controller_notice {
            ui.small(notice);
        }
    }

    fn draw_left_hierarchy(
        &mut self,
        ui: &mut egui::Ui,
        root_eid: EntityId,
        root_name: &str,
        scene: &mut Scene,
        physics: &mut PhysicsWorld,
        entity_physics_desc: &mut HashMap<EntityId, BodyDesc>,
    ) {
        ui.heading("Hierarchy & Children");
        ui.small("Objects created here belong to this parent root.");

        ui.horizontal_wrapped(|ui| {
            if ui.small_button("+ Child Cube").clicked() {
                self.pending_add_child = Some(PendingSpawnKind::Cube);
            }
            if ui.small_button("+ Child Sphere").clicked() {
                self.pending_add_child = Some(PendingSpawnKind::Sphere);
            }
            if ui.small_button("+ Child Light").clicked() {
                self.pending_add_child_light = true;
            }
            if ui.small_button("+ Child Water").clicked() {
                self.pending_add_child = Some(PendingSpawnKind::PlanarWater);
            }
        });

        ui.separator();

        let children = scene.children_of(root_eid);

        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
            // Parent Root Item
            let is_root_sel = self.selected_child == Some(root_eid);
            let phys_tag = if physics.has_body(root_eid) { " ⚡" } else { "" };
            let root_label = format!("👑 [Parent Root] {root_name}{phys_tag}");
            if ui.selectable_label(is_root_sel, root_label).clicked() {
                self.selected_child = Some(root_eid);
            }

            // Children Items
            for child_eid in &children {
                let is_sel = self.selected_child == Some(*child_eid);
                let c_name = scene
                    .entities
                    .get(*child_eid)
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "Child".into());

                let light_tag = if scene.light_of_entity(*child_eid).is_some() {
                    " 💡"
                } else {
                    ""
                };

                let water_tag = if scene.water_entity == Some(*child_eid) {
                    " 🌊"
                } else {
                    ""
                };

                let c_phys_tag = if physics.has_body(*child_eid) {
                    " ⚡"
                } else {
                    ""
                };

                if ui
                    .selectable_label(is_sel, format!("   ↳ {c_name}{light_tag}{water_tag}{c_phys_tag}"))
                    .clicked()
                {
                    self.selected_child = Some(*child_eid);
                }
            }
        });

        ui.separator();

        // Selected Entity Inspector (Transform & Physics)
        if let Some(target_eid) = self.selected_child {
            let is_root = target_eid == root_eid;
            if let Some(meta) = scene.entities.get_mut(target_eid) {
                ui.horizontal(|ui| {
                    ui.label(if is_root { "Parent Name:" } else { "Child Name:" });
                    ui.add(egui::TextEdit::singleline(&mut meta.name).desired_width(120.0));
                    if !is_root && ui.small_button("Delete").clicked() {
                        self.pending_delete_child = Some(target_eid);
                    }
                });
            }

            if let Some(mut tr) = scene.transforms.local(target_eid) {
                ui.label(if is_root {
                    "Parent Root Transform:"
                } else {
                    "Child Local Transform (rel. to Parent):"
                });

                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label("Pos:");
                    changed |= ui.add(egui::DragValue::new(&mut tr.translation.x).speed(0.05)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut tr.translation.y).speed(0.05)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut tr.translation.z).speed(0.05)).changed();
                });

                let (rx, ry, rz) = tr.rotation.to_euler(EulerRot::XYZ);
                let mut deg = [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()];
                let mut rot_changed = false;
                ui.horizontal(|ui| {
                    ui.label("Rot:");
                    rot_changed |= ui.add(egui::DragValue::new(&mut deg[0]).speed(1.0).suffix("°")).changed();
                    rot_changed |= ui.add(egui::DragValue::new(&mut deg[1]).speed(1.0).suffix("°")).changed();
                    rot_changed |= ui.add(egui::DragValue::new(&mut deg[2]).speed(1.0).suffix("°")).changed();
                });
                if rot_changed {
                    tr.rotation = Quat::from_euler(
                        EulerRot::XYZ,
                        deg[0].to_radians(),
                        deg[1].to_radians(),
                        deg[2].to_radians(),
                    );
                    changed = true;
                }

                ui.horizontal(|ui| {
                    ui.label("Scale:");
                    changed |= ui.add(egui::DragValue::new(&mut tr.scale.x).speed(0.05).range(0.05..=50.0)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut tr.scale.y).speed(0.05).range(0.05..=50.0)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut tr.scale.z).speed(0.05).range(0.05..=50.0)).changed();
                });

                if changed {
                    scene.transforms.set_local(target_eid, tr);
                    if physics.has_body(target_eid) {
                        physics.set_body_transform(target_eid, tr.translation, tr.rotation);
                    }
                    self.is_saved = false;
                    self.save_status = "Unsaved Changes".into();
                }
            }

            ui.separator();

            // -------------------------------------------------------------
            // Physics & Collision Section (Parent Root & Children!)
            // -------------------------------------------------------------
            ui.heading(RichText::new("⚡ Physics & Collision").color(Color32::from_rgb(74, 222, 128)));

            let mut has_physics = physics.has_body(target_eid);
            let prev_has_physics = has_physics;

            if ui
                .checkbox(
                    &mut has_physics,
                    RichText::new("Enable Physics Collision").strong(),
                )
                .changed()
            {
                if has_physics && !prev_has_physics {
                    let tr = scene.transforms.local(target_eid).unwrap_or_default();
                    let scale = tr.scale;
                    let desc = BodyDesc {
                        shape: BodyShape::Box {
                            half_extents: Vec3::new(
                                (scale.x * 0.75).max(0.2),
                                (scale.y * 0.75).max(0.2),
                                (scale.z * 0.75).max(0.2),
                            ),
                        },
                        motion: if is_root {
                            MotionType::Dynamic
                        } else {
                            MotionType::Kinematic
                        },
                        mass: 1.0,
                        restitution: 0.3,
                    };
                    physics.add_body(target_eid, tr, desc.clone());
                    entity_physics_desc.insert(target_eid, desc);
                } else if !has_physics && prev_has_physics {
                    physics.remove_entity(target_eid);
                    entity_physics_desc.remove(&target_eid);
                }
                self.is_saved = false;
                self.save_status = "Unsaved Changes".into();
            }

            if has_physics {
                if let Some(desc) = entity_physics_desc.get_mut(&target_eid) {
                    // Shape choice: Box/Cube, Cylinder, Sphere
                    let mut shape_choice = match &desc.shape {
                        BodyShape::Box { .. } => 0,
                        BodyShape::ConvexHull { .. } => 1, // Cylinder
                        BodyShape::Sphere { .. } => 2,
                        _ => 0,
                    };

                    let shape_labels = ["Cube / Box", "Cylinder", "Sphere"];
                    let mut shape_changed = false;
                    ui.horizontal(|ui| {
                        ui.label("Shape:");
                        egui::ComboBox::from_id_salt(format!("phys_shape_{:?}", target_eid))
                            .selected_text(shape_labels[shape_choice])
                            .show_ui(ui, |ui| {
                                for (idx, label) in shape_labels.iter().enumerate() {
                                    if ui.selectable_value(&mut shape_choice, idx, *label).clicked() {
                                        shape_changed = true;
                                    }
                                }
                            });
                    });

                    if shape_changed {
                        let scale = scene
                            .transforms
                            .local(target_eid)
                            .map(|t| t.scale)
                            .unwrap_or(Vec3::ONE);

                        desc.shape = match shape_choice {
                            0 => BodyShape::Box {
                                half_extents: Vec3::new(
                                    (scale.x * 0.75).max(0.2),
                                    (scale.y * 0.75).max(0.2),
                                    (scale.z * 0.75).max(0.2),
                                ),
                            },
                            1 => {
                                let radius = (scale.x.max(scale.z) * 0.75).max(0.2);
                                let half_height = (scale.y * 0.9).max(0.2);
                                BodyShape::ConvexHull {
                                    points: cylinder_convex_points(radius, half_height),
                                    max_convex_radius: 0.05,
                                }
                            }
                            2 => BodyShape::Sphere {
                                radius: (scale.x.max(scale.y).max(scale.z) * 0.85).max(0.2),
                            },
                            _ => desc.shape.clone(),
                        };

                        let tr = scene.transforms.local(target_eid).unwrap_or_default();
                        physics.remove_entity(target_eid);
                        physics.add_body(target_eid, tr, desc.clone());
                        self.is_saved = false;
                        self.save_status = "Unsaved Changes".into();
                    }

                    // Motion Type choice
                    let mut motion_choice = match desc.motion {
                        MotionType::Static => 0,
                        MotionType::Kinematic => 1,
                        MotionType::Dynamic => 2,
                    };
                    let motion_labels = ["Static (Wall/Floor)", "Kinematic (Script/Anim)", "Dynamic (RigidBody)"];
                    ui.horizontal(|ui| {
                        ui.label("Motion:");
                        egui::ComboBox::from_id_salt(format!("phys_motion_{:?}", target_eid))
                            .selected_text(motion_labels[motion_choice])
                            .show_ui(ui, |ui| {
                                for (idx, label) in motion_labels.iter().enumerate() {
                                    if ui.selectable_value(&mut motion_choice, idx, *label).clicked() {
                                        desc.motion = match idx {
                                            0 => MotionType::Static,
                                            1 => MotionType::Kinematic,
                                            2 => MotionType::Dynamic,
                                            _ => desc.motion,
                                        };
                                        match desc.motion {
                                            MotionType::Static => physics.switch_to_static(target_eid),
                                            MotionType::Kinematic => physics.switch_to_kinematic(target_eid),
                                            MotionType::Dynamic => {
                                                if let Some(tr) = scene.transforms.local(target_eid) {
                                                    physics.set_body_transform(target_eid, tr.translation, tr.rotation);
                                                }
                                                physics.switch_to_rigidbody(target_eid);
                                            }
                                        }
                                        self.is_saved = false;
                                        self.save_status = "Unsaved Changes".into();
                                    }
                                }
                            });
                    });

                    // Mass & Restitution
                    ui.horizontal(|ui| {
                        ui.label("Mass:");
                        if ui.add(egui::DragValue::new(&mut desc.mass).speed(0.1).range(0.1..=100.0)).changed() {
                            self.is_saved = false;
                            self.save_status = "Unsaved Changes".into();
                        }
                        ui.label("Bounce:");
                        if ui.add(egui::DragValue::new(&mut desc.restitution).speed(0.05).range(0.0..=1.0)).changed() {
                            self.is_saved = false;
                            self.save_status = "Unsaved Changes".into();
                        }
                    });

                    ui.horizontal(|ui| {
                        if ui.small_button("⚡ Test Impulse (+Y)").clicked() {
                            physics.apply_impulse(target_eid, Vec3::new(0.0, 9.0, 0.0));
                        }
                        ui.small(RichText::new("Triggers scene collisions").color(Color32::from_rgb(140, 200, 255)));
                    });
                }
            }
        }
    }

    fn draw_main_area(
        &mut self,
        ui: &mut egui::Ui,
        root_eid: EntityId,
        root_name: &str,
        scene: &mut Scene,
        assets: &AssetRegistry,
        entity_physics_desc: &HashMap<EntityId, BodyDesc>,
        mesh_buckets: &HashMap<MeshId, GeometryBucket>,
    ) {
        match self.view_mode {
            SubScriptViewMode::VisualScriptOnly => {
                self.draw_script_editor(ui, root_name, assets);
            }
            SubScriptViewMode::PreviewOnly => {
                self.draw_3d_preview(
                    ui, root_eid, root_name, scene, entity_physics_desc, mesh_buckets,
                );
            }
            SubScriptViewMode::SplitBoth => {
                let avail_width = ui.available_width();
                let half_width = (avail_width * 0.46).max(320.0);

                ui.horizontal(|ui| {
                    // Left: 3D Sub-Scene Viewport with 3D Physics Colliders
                    ui.allocate_ui_with_layout(
                        egui::Vec2::new(half_width, ui.available_height()),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            self.draw_3d_preview(ui, root_eid, root_name, scene, entity_physics_desc, mesh_buckets);
                        },
                    );

                    ui.separator();

                    // Right: Visual Script Graph
                    ui.allocate_ui_with_layout(
                        egui::Vec2::new(ui.available_width(), ui.available_height()),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            self.draw_script_editor(ui, root_name, assets);
                        },
                    );
                });
            }
        }
    }

    fn draw_script_editor(&mut self, ui: &mut egui::Ui, root_name: &str, assets: &AssetRegistry) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Visual Script: {root_name}")).strong().color(Color32::WHITE));
            ui.colored_label(
                Color32::from_rgb(140, 200, 255),
                "[Default Event: Loaded In Scene]",
            );

            ui.separator();

            // Quick template buttons
            if ui.small_button("+ Loaded In Scene").clicked() {
                let offset = self.node_canvas.script_graph.nodes.len() as f32 * 26.0;
                voodoo_graph::add_script_node(
                    &mut self.node_canvas.script_graph,
                    voodoo_graph::ScriptNodeKind::Event(voodoo_graph::EventKind::LoadedInScene),
                    [60.0 + (offset % 200.0), 60.0 + (offset % 140.0)],
                );
                self.node_canvas.recompile_script();
                self.node_canvas.modified = true;
            }

            if ui.small_button("+ On Tick").clicked() {
                let offset = self.node_canvas.script_graph.nodes.len() as f32 * 26.0;
                voodoo_graph::add_script_node(
                    &mut self.node_canvas.script_graph,
                    voodoo_graph::ScriptNodeKind::Event(voodoo_graph::EventKind::OnTick),
                    [60.0 + (offset % 200.0), 160.0 + (offset % 140.0)],
                );
                self.node_canvas.recompile_script();
                self.node_canvas.modified = true;
            }

            if ui.small_button("+ On Collision").clicked() {
                let offset = self.node_canvas.script_graph.nodes.len() as f32 * 26.0;
                voodoo_graph::add_script_node(
                    &mut self.node_canvas.script_graph,
                    voodoo_graph::ScriptNodeKind::Event(voodoo_graph::EventKind::OnCollision),
                    [60.0 + (offset % 200.0), 260.0 + (offset % 140.0)],
                );
                self.node_canvas.recompile_script();
                self.node_canvas.modified = true;
            }

            ui.separator();

            if ui.small_button("Reset to Default (On Load)").clicked() {
                self.node_canvas.script_graph = voodoo_graph::create_subscript_graph(root_name, false);
                self.node_canvas.recompile_script();
                self.node_canvas.modified = true;
            }
        });

        self.node_canvas.active_tab = crate::ui::node_canvas::GraphEditorTab::VisualScript;
        self.node_canvas.draw_visual_script(ui, assets);
    }

    fn draw_3d_preview(
        &mut self,
        ui: &mut egui::Ui,
        root_eid: EntityId,
        root_name: &str,
        scene: &mut Scene,
        entity_physics_desc: &HashMap<EntityId, BodyDesc>,
        mesh_buckets: &HashMap<MeshId, GeometryBucket>,
    ) {
        scene.transforms.propagate();
        // Viewport Toolbar
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("3D Sub-Scene Viewport").strong().color(Color32::WHITE));

            ui.separator();

            // Preset camera views
            if ui.small_button("Persp").clicked() {
                self.preview_pitch = 0.45;
                self.preview_yaw = 0.75;
                self.preview_zoom = 1.0;
                self.preview_pan = Vec2::ZERO;
            }
            if ui.small_button("Top").clicked() {
                self.preview_pitch = 1.45;
                self.preview_yaw = 0.0;
            }
            if ui.small_button("Front").clicked() {
                self.preview_pitch = 0.0;
                self.preview_yaw = 0.0;
            }
            if ui.small_button("Side").clicked() {
                self.preview_pitch = 0.0;
                self.preview_yaw = std::f32::consts::FRAC_PI_2;
            }

            ui.separator();

            if ui.small_button("Focus Root").clicked() {
                self.preview_pan = Vec2::ZERO;
            }

            ui.checkbox(&mut self.preview_wireframe, "Wireframe");
            ui.checkbox(&mut self.preview_show_grid, "Grid");
            ui.checkbox(&mut self.preview_lighting, "Lighting");
            ui.checkbox(&mut self.preview_show_colliders, "⚡ Colliders");
        });

        let (rect, response) = ui.allocate_exact_size(
            egui::Vec2::new(ui.available_width(), ui.available_height().max(0.0)),
            egui::Sense::drag(),
        );

        // Orbit & Pan controls
        if response.dragged() {
            let delta = response.drag_delta();
            let is_shift = ui.input(|i| i.modifiers.shift);
            let is_middle = ui.input(|i| i.pointer.middle_down());

            if is_shift || is_middle {
                self.preview_pan += delta * (0.04 / self.preview_zoom);
            } else {
                self.preview_yaw += delta.x * 0.01;
                self.preview_pitch = (self.preview_pitch - delta.y * 0.01).clamp(-1.45, 1.45);
            }
        }

        let scroll_delta = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_delta != 0.0 && response.hovered() {
            self.preview_zoom = (self.preview_zoom * (1.0 + scroll_delta * 0.002)).clamp(0.2, 8.0);
        }

        let painter = ui.painter_at(rect);

        // 1. Solid Opaque Studio Viewport Background
        painter.rect_filled(rect, 4.0, Color32::from_rgb(14, 18, 25));
        painter.rect_stroke(rect, 4.0, Stroke::new(1.5_f32, Color32::from_rgb(45, 60, 85)));

        // Collect the complete sub-scene, not only the direct children. GLB mesh
        // primitives are commonly attached to deeper nodes beneath the armature root.
        let mut subtree_entities = vec![root_eid];
        let mut cursor = 0;
        while cursor < subtree_entities.len() {
            let parent = subtree_entities[cursor];
            subtree_entities.extend(scene.children_of(parent));
            cursor += 1;
        }
        let root_world = scene.transforms.world(root_eid).unwrap_or(Mat4::IDENTITY);
        let root_inverse = root_world.inverse();
        let preview_meshes: Vec<(Mat4, &GeometryBucket, Color32)> = scene
            .instances
            .iter()
            .filter(|instance| instance.visible && subtree_entities.contains(&instance.entity))
            .filter_map(|instance| {
                let geometry = mesh_buckets.get(&instance.mesh)?;
                let world = scene.transforms.world(instance.entity).unwrap_or(Mat4::IDENTITY);
                let color = if self.selected_child == Some(instance.entity) {
                    Color32::from_rgb(75, 190, 245)
                } else {
                    Color32::from_rgb(105, 155, 205)
                };
                Some((root_inverse * world, geometry, color))
            })
            .collect();

        let mut bounds_min = Vec3::splat(f32::MAX);
        let mut bounds_max = Vec3::splat(f32::MIN);
        for (transform, geometry, _) in &preview_meshes {
            for vertex in &geometry.vertices {
                let position = transform.transform_point3(Vec3::from_array(vertex.position));
                bounds_min = bounds_min.min(position);
                bounds_max = bounds_max.max(position);
            }
        }
        let preview_center = if preview_meshes.is_empty() {
            Vec3::ZERO
        } else {
            (bounds_min + bounds_max) * 0.5
        };
        let preview_radius = if preview_meshes.is_empty() {
            4.0
        } else {
            ((bounds_max - bounds_min) * 0.5).length().max(0.25)
        };

        // Camera projection auto-fits imported geometry to the available viewport.
        let center_2d = rect.center() + self.preview_pan;
        let scale_factor = (rect.width().min(rect.height()).max(80.0) * 0.40
            / preview_radius)
            * self.preview_zoom;

        let cy = self.preview_yaw.cos();
        let sy = self.preview_yaw.sin();
        let cp = self.preview_pitch.cos();
        let sp = self.preview_pitch.sin();

        // 3D to 2D projection closure: returns (screen_pos, depth_z)
        let project = |v: Vec3| -> (Pos2, f32) {
            let v = v - preview_center;
            let x1 = cy * v.x + sy * v.z;
            let z1 = -sy * v.x + cy * v.z;
            let y1 = cp * v.y - sp * z1;
            let z2 = sp * v.y + cp * z1;

            let camera_distance = preview_radius * 3.5;
            let pers_factor = camera_distance / (camera_distance + z2).max(camera_distance * 0.15);
            let screen_pos = Pos2::new(
                center_2d.x + x1 * scale_factor * pers_factor,
                center_2d.y - y1 * scale_factor * pers_factor,
            );
            (screen_pos, z2)
        };

        // 2. Perspective Ground Grid
        if self.preview_show_grid {
            let grid_size = 6;
            let grid_step = 1.0_f32;
            let minor_stroke = Stroke::new(0.8_f32, Color32::from_rgb(26, 34, 48));
            let major_stroke = Stroke::new(1.2_f32, Color32::from_rgb(40, 52, 74));

            for i in -grid_size..=grid_size {
                let fi = i as f32 * grid_step;
                let stroke = if i == 0 {
                    Stroke::new(1.8_f32, Color32::from_rgb(220, 60, 60)) // X-axis (Red)
                } else if i % 5 == 0 {
                    major_stroke
                } else {
                    minor_stroke
                };
                let (p1, _) = project(Vec3::new(fi, 0.0, -grid_size as f32 * grid_step));
                let (p2, _) = project(Vec3::new(fi, 0.0, grid_size as f32 * grid_step));
                painter.line_segment([p1, p2], stroke);

                let z_stroke = if i == 0 {
                    Stroke::new(1.8_f32, Color32::from_rgb(60, 130, 240)) // Z-axis (Blue)
                } else if i % 5 == 0 {
                    major_stroke
                } else {
                    minor_stroke
                };
                let (p3, _) = project(Vec3::new(-grid_size as f32 * grid_step, 0.0, fi));
                let (p4, _) = project(Vec3::new(grid_size as f32 * grid_step, 0.0, fi));
                painter.line_segment([p3, p4], z_stroke);
            }
        }

        // 3. Ground Drop Shadows
        let parent_scale = scene
            .transforms
            .local(root_eid)
            .map(|t| t.scale)
            .unwrap_or(Vec3::ONE);

        let shadow_rad = (parent_scale.x.max(parent_scale.z) * 1.1).clamp(0.6, 4.0);
        let (root_ground_pos, _) = project(Vec3::ZERO);
        painter.circle_filled(
            root_ground_pos,
            shadow_rad * scale_factor * 0.45,
            Color32::from_rgba_unmultiplied(6, 8, 12, 160),
        );

        let children = scene.children_of(root_eid);
        for child_eid in &children {
            if let Some(tr) = scene.transforms.local(*child_eid) {
                let (cg_pos, _) = project(Vec3::new(tr.translation.x, 0.0, tr.translation.z));
                let c_rad = (tr.scale.x.max(tr.scale.z) * 0.9).clamp(0.4, 3.0);
                painter.circle_filled(
                    cg_pos,
                    c_rad * scale_factor * 0.35,
                    Color32::from_rgba_unmultiplied(6, 8, 12, 140),
                );
            }
        }

        // Structure for depth-sorting 3D faces
        struct RenderFace {
            depth: f32,
            points: Vec<Pos2>,
            fill: Color32,
            stroke: Stroke,
        }
        let mut faces: Vec<RenderFace> = Vec::new();

        let light_dir = Vec3::new(0.45, 0.85, 0.35).normalize();

        // Draw the actual imported triangle meshes. Animation is already sampled into
        // scene transforms by the editor tick, so this preview follows animated GLBs.
        for (transform, geometry, base_color) in &preview_meshes {
            for triangle in geometry.lod_indices[0].chunks_exact(3) {
                let i0 = triangle[0] as usize;
                let i1 = triangle[1] as usize;
                let i2 = triangle[2] as usize;
                let Some(v0) = geometry.vertices.get(i0) else { continue };
                let Some(v1) = geometry.vertices.get(i1) else { continue };
                let Some(v2) = geometry.vertices.get(i2) else { continue };

                let p0 = transform.transform_point3(Vec3::from_array(v0.position));
                let p1 = transform.transform_point3(Vec3::from_array(v1.position));
                let p2 = transform.transform_point3(Vec3::from_array(v2.position));
                let normal = (p1 - p0).cross(p2 - p0).normalize_or_zero();
                let shade = if self.preview_lighting {
                    0.28 + normal.dot(light_dir).max(0.0) * 0.72
                } else {
                    1.0
                };
                let color = Color32::from_rgb(
                    (base_color.r() as f32 * shade) as u8,
                    (base_color.g() as f32 * shade) as u8,
                    (base_color.b() as f32 * shade) as u8,
                );
                let (screen0, depth0) = project(p0);
                let (screen1, depth1) = project(p1);
                let (screen2, depth2) = project(p2);
                faces.push(RenderFace {
                    depth: (depth0 + depth1 + depth2) / 3.0,
                    points: vec![screen0, screen1, screen2],
                    fill: color,
                    stroke: if self.preview_wireframe {
                        Stroke::new(0.45_f32, Color32::from_rgb(24, 34, 48))
                    } else {
                        Stroke::NONE
                    },
                });
            }
        }

        // Helper to generate a 3D solid shaded box
        let mut add_solid_box = |center: Vec3,
                                 size: Vec3,
                                 rot: Quat,
                                 base_col: Color32,
                                 wire_col: Color32,
                                 use_lighting: bool| {
            let half = size * 0.5;
            let corners = [
                center + rot * Vec3::new(-half.x, -half.y, -half.z), // 0
                center + rot * Vec3::new(half.x, -half.y, -half.z),  // 1
                center + rot * Vec3::new(half.x, half.y, -half.z),   // 2
                center + rot * Vec3::new(-half.x, half.y, -half.z),  // 3
                center + rot * Vec3::new(-half.x, -half.y, half.z),  // 4
                center + rot * Vec3::new(half.x, -half.y, half.z),   // 5
                center + rot * Vec3::new(half.x, half.y, half.z),    // 6
                center + rot * Vec3::new(-half.x, half.y, half.z),   // 7
            ];

            let face_defs: [(usize, usize, usize, usize, Vec3); 6] = [
                (3, 2, 6, 7, Vec3::Y),        // Top
                (0, 4, 5, 1, Vec3::NEG_Y),    // Bottom
                (4, 5, 6, 7, Vec3::Z),        // Front
                (1, 0, 3, 2, Vec3::NEG_Z),    // Back
                (5, 1, 2, 6, Vec3::X),        // Right
                (0, 4, 7, 3, Vec3::NEG_X),    // Left
            ];

            for (i0, i1, i2, i3, local_n) in face_defs {
                let normal = rot * local_n;
                let c0 = corners[i0];
                let c1 = corners[i1];
                let c2 = corners[i2];
                let c3 = corners[i3];

                let (p0, d0) = project(c0);
                let (p1, d1) = project(c1);
                let (p2, d2) = project(c2);
                let (p3, d3) = project(c3);

                let avg_depth = (d0 + d1 + d2 + d3) * 0.25;

                let shade = if use_lighting {
                    let diff = normal.dot(light_dir).max(0.0);
                    0.35 + diff * 0.65
                } else {
                    1.0
                };

                let col = Color32::from_rgb(
                    ((base_col.r() as f32 * shade).clamp(0.0, 255.0)) as u8,
                    ((base_col.g() as f32 * shade).clamp(0.0, 255.0)) as u8,
                    ((base_col.b() as f32 * shade).clamp(0.0, 255.0)) as u8,
                );

                faces.push(RenderFace {
                    depth: avg_depth,
                    points: vec![p0, p1, p2, p3],
                    fill: col,
                    stroke: Stroke::new(1.2_f32, wire_col),
                });
            }
        };

        // 4. Generate Solid 3D Parent Root Geometry
        let parent_tr = scene.transforms.local(root_eid).unwrap_or_default();
        let parent_box_size = Vec3::new(
            (parent_scale.x * 1.5).clamp(0.8, 5.0),
            (parent_scale.y * 1.5).clamp(0.8, 5.0),
            (parent_scale.z * 1.5).clamp(0.8, 5.0),
        );
        let parent_center = if preview_meshes.is_empty() {
            Vec3::new(0.0, parent_box_size.y * 0.5, 0.0)
        } else {
            Vec3::ZERO
        };
        let is_root_selected = self.selected_child == Some(root_eid);

        let parent_base_col = if is_root_selected {
            Color32::from_rgb(245, 195, 35) // Gold
        } else {
            Color32::from_rgb(215, 160, 25) // Amber
        };
        let parent_wire_col = if is_root_selected {
            Color32::from_rgb(255, 245, 140)
        } else {
            Color32::from_rgb(250, 215, 80)
        };

        if preview_meshes.is_empty() {
            add_solid_box(
                parent_center,
                parent_box_size,
                parent_tr.rotation,
                parent_base_col,
                parent_wire_col,
                self.preview_lighting,
            );

            // Primitive-only sub-scenes retain the simple transform preview.
            for child_eid in &children {
                let is_child_sel = self.selected_child == Some(*child_eid);
                let child_tr = scene.transforms.local(*child_eid).unwrap_or_default();
                let c_pos = child_tr.translation;
                let c_scale = child_tr.scale;

                let (base_col, wire_col) = if scene.light_of_entity(*child_eid).is_some() {
                    (Color32::from_rgb(255, 230, 80), Color32::from_rgb(255, 255, 180))
                } else if scene.water_entity == Some(*child_eid) {
                    (Color32::from_rgb(30, 160, 230), Color32::from_rgb(120, 220, 255))
                } else if is_child_sel {
                    (Color32::from_rgb(56, 189, 248), Color32::from_rgb(224, 242, 254))
                } else {
                    (Color32::from_rgb(45, 150, 210), Color32::from_rgb(125, 211, 252))
                };

                let c_size = Vec3::new(
                    (c_scale.x * 1.2).clamp(0.4, 4.0),
                    (c_scale.y * 1.2).clamp(0.4, 4.0),
                    (c_scale.z * 1.2).clamp(0.4, 4.0),
                );

                add_solid_box(
                    c_pos,
                    c_size,
                    child_tr.rotation,
                    base_col,
                    wire_col,
                    self.preview_lighting,
                );
            }
        }

        // Sort all 3D faces from back to front for proper 3D depth
        faces.sort_by(|a, b| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal));

        for face in faces {
            painter.add(Shape::convex_polygon(
                face.points.clone(),
                face.fill,
                if self.preview_wireframe {
                    face.stroke
                } else {
                    Stroke::NONE
                },
            ));
        }

        // 6. Draw 3D Hierarchy Connecting Beams from Parent Root to Children
        let (root_mid_2d, _) = project(parent_center);
        for child_eid in &children {
            let is_child_sel = self.selected_child == Some(*child_eid);
            let child_tr = scene.transforms.local(*child_eid).unwrap_or_default();
            let (child_2d, _) = project(child_tr.translation);

            let beam_stroke = if is_child_sel {
                Stroke::new(2.5_f32, Color32::from_rgb(100, 230, 255))
            } else {
                Stroke::new(1.5_f32, Color32::from_rgb(60, 130, 190))
            };
            painter.line_segment([root_mid_2d, child_2d], beam_stroke);

            painter.circle_filled(
                child_2d,
                if is_child_sel { 4.5 } else { 3.0 },
                if is_child_sel { Color32::WHITE } else { Color32::from_rgb(100, 200, 255) },
            );
        }

        // 7. 3D Real-Time Physics Collider Wireframes (Cube, Cylinder, Sphere)
        if self.preview_show_colliders {
            let coll_stroke = Stroke::new(2.0_f32, Color32::from_rgb(34, 197, 94));
            let all_entities = std::iter::once(&root_eid).chain(children.iter());

            for &eid in all_entities {
                if let Some(desc) = entity_physics_desc.get(&eid) {
                    let is_root_ent = eid == root_eid;
                    let tr = scene.transforms.local(eid).unwrap_or_default();
                    let pos = if is_root_ent { parent_center } else { tr.translation };
                    let rot = tr.rotation;

                    match &desc.shape {
                        BodyShape::Box { half_extents } => {
                            // 3D Box / Cube Collision Cage
                            let h = *half_extents;
                            let corners = [
                                pos + rot * Vec3::new(-h.x, -h.y, -h.z),
                                pos + rot * Vec3::new(h.x, -h.y, -h.z),
                                pos + rot * Vec3::new(h.x, h.y, -h.z),
                                pos + rot * Vec3::new(-h.x, h.y, -h.z),
                                pos + rot * Vec3::new(-h.x, -h.y, h.z),
                                pos + rot * Vec3::new(h.x, -h.y, h.z),
                                pos + rot * Vec3::new(h.x, h.y, h.z),
                                pos + rot * Vec3::new(-h.x, h.y, h.z),
                            ];
                            let edges = [
                                (0, 1), (1, 2), (2, 3), (3, 0),
                                (4, 5), (5, 6), (6, 7), (7, 4),
                                (0, 4), (1, 5), (2, 6), (3, 7),
                            ];
                            for (a, b) in edges {
                                let (p0, _) = project(corners[a]);
                                let (p1, _) = project(corners[b]);
                                painter.line_segment([p0, p1], coll_stroke);
                            }
                        }
                        BodyShape::ConvexHull { points, .. } => {
                            // 3D Cylinder Collision Cage
                            let max_y = points.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max).max(0.2);
                            let max_r = points.iter().map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt()).fold(0.0_f32, f32::max).max(0.2);
                            let segs = 16;
                            for i in 0..segs {
                                let a1 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                                let a2 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                                let t1 = pos + rot * Vec3::new(max_r * a1.cos(), max_y, max_r * a1.sin());
                                let t2 = pos + rot * Vec3::new(max_r * a2.cos(), max_y, max_r * a2.sin());
                                let b1 = pos + rot * Vec3::new(max_r * a1.cos(), -max_y, max_r * a1.sin());
                                let b2 = pos + rot * Vec3::new(max_r * a2.cos(), -max_y, max_r * a2.sin());
                                painter.line_segment([project(t1).0, project(t2).0], coll_stroke);
                                painter.line_segment([project(b1).0, project(b2).0], coll_stroke);
                                if i % 4 == 0 {
                                    painter.line_segment([project(t1).0, project(b1).0], coll_stroke);
                                }
                            }
                        }
                        BodyShape::Sphere { radius } => {
                            // 3D Sphere Collision Cage (3 orthogonal equatorial circles)
                            let r = *radius;
                            let segs = 16;
                            for i in 0..segs {
                                let a1 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                                let a2 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;

                                // XZ Ring
                                let p1 = pos + rot * Vec3::new(r * a1.cos(), 0.0, r * a1.sin());
                                let p2 = pos + rot * Vec3::new(r * a2.cos(), 0.0, r * a2.sin());
                                painter.line_segment([project(p1).0, project(p2).0], coll_stroke);

                                // XY Ring
                                let p3 = pos + rot * Vec3::new(r * a1.cos(), r * a1.sin(), 0.0);
                                let p4 = pos + rot * Vec3::new(r * a2.cos(), r * a2.sin(), 0.0);
                                painter.line_segment([project(p3).0, project(p4).0], coll_stroke);

                                // YZ Ring
                                let p5 = pos + rot * Vec3::new(0.0, r * a1.cos(), r * a1.sin());
                                let p6 = pos + rot * Vec3::new(0.0, r * a2.cos(), r * a2.sin());
                                painter.line_segment([project(p5).0, project(p6).0], coll_stroke);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        // 8. Coordinate Triad Axes at Parent Root Origin
        if self.preview_wireframe {
            let (origin_2d, _) = project(Vec3::ZERO);
            let (ax_x, _) = project(Vec3::X * 1.8);
            let (ax_y, _) = project(Vec3::Y * 1.8);
            let (ax_z, _) = project(Vec3::Z * 1.8);

            painter.line_segment([origin_2d, ax_x], Stroke::new(2.5_f32, Color32::from_rgb(239, 68, 68)));
            painter.line_segment([origin_2d, ax_y], Stroke::new(2.5_f32, Color32::from_rgb(34, 197, 94)));
            painter.line_segment([origin_2d, ax_z], Stroke::new(2.5_f32, Color32::from_rgb(59, 130, 246)));

            painter.text(ax_x + Vec2::new(4.0, -4.0), egui::Align2::LEFT_CENTER, "X", FontId::monospace(10.0), Color32::from_rgb(239, 68, 68));
            painter.text(ax_y + Vec2::new(0.0, -8.0), egui::Align2::CENTER_BOTTOM, "Y", FontId::monospace(10.0), Color32::from_rgb(34, 197, 94));
            painter.text(ax_z + Vec2::new(4.0, 4.0), egui::Align2::LEFT_CENTER, "Z", FontId::monospace(10.0), Color32::from_rgb(59, 130, 246));
        }

        // 9. Overhead Floating Labels & Badges
        let parent_top = parent_center + Vec3::new(0.0, parent_box_size.y * 0.5 + 0.3, 0.0);
        let (parent_top_2d, _) = project(parent_top);
        let phys_badge = if entity_physics_desc.contains_key(&root_eid) { " [⚡ Collider]" } else { "" };
        let parent_badge_text = format!("👑 PARENT ROOT: {root_name}{phys_badge}");
        let text_size = ui.painter().layout_no_wrap(
            parent_badge_text.clone(),
            FontId::proportional(12.5),
            Color32::from_rgb(255, 230, 110),
        ).size();

        let badge_rect = Rect::from_center_size(
            parent_top_2d + Vec2::new(0.0, -14.0),
            text_size + Vec2::new(14.0, 6.0),
        );
        painter.rect_filled(badge_rect, 3.0, Color32::from_rgba_unmultiplied(22, 26, 36, 230));
        painter.rect_stroke(badge_rect, 3.0, Stroke::new(1.0_f32, Color32::from_rgb(240, 190, 40)));
        painter.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            parent_badge_text,
            FontId::proportional(12.0),
            Color32::from_rgb(255, 235, 120),
        );

        // Child labels
        for child_eid in &children {
            let is_child_sel = self.selected_child == Some(*child_eid);
            let child_tr = scene.transforms.local(*child_eid).unwrap_or_default();
            let c_pos = child_tr.translation;
            let (c_2d, _) = project(c_pos + Vec3::new(0.0, child_tr.scale.y * 0.65 + 0.2, 0.0));

            let c_name = scene
                .entities
                .get(*child_eid)
                .map(|m| m.name.clone())
                .unwrap_or_else(|| "Child".into());

            let c_phys = if entity_physics_desc.contains_key(child_eid) { " [⚡]" } else { "" };
            let c_text = format!("↳ {c_name} ({:.1}, {:.1}, {:.1}){c_phys}", c_pos.x, c_pos.y, c_pos.z);
            let col = if is_child_sel {
                Color32::WHITE
            } else {
                Color32::from_rgb(180, 210, 235)
            };
            painter.text(
                c_2d + Vec2::new(8.0, -4.0),
                egui::Align2::LEFT_CENTER,
                c_text,
                FontId::proportional(11.0),
                col,
            );
        }

        // 10. On-Screen 3D Orientation Compass (Top-Right)
        let compass_center = Pos2::new(rect.max.x - 42.0, rect.min.y + 42.0);
        painter.circle_filled(
            compass_center,
            24.0,
            Color32::from_rgba_unmultiplied(20, 26, 38, 220),
        );
        painter.circle_stroke(
            compass_center,
            24.0,
            Stroke::new(1.0_f32, Color32::from_rgb(50, 65, 90)),
        );

        let compass_len = 16.0_f32;
        let c_proj = |dir: Vec3| -> Pos2 {
            let x1 = cy * dir.x + sy * dir.z;
            let z1 = -sy * dir.x + cy * dir.z;
            let y1 = cp * dir.y - sp * z1;
            Pos2::new(compass_center.x + x1 * compass_len, compass_center.y - y1 * compass_len)
        };

        let cx = c_proj(Vec3::X);
        let cy_pos = c_proj(Vec3::Y);
        let cz = c_proj(Vec3::Z);

        painter.line_segment([compass_center, cx], Stroke::new(2.0_f32, Color32::from_rgb(239, 68, 68)));
        painter.line_segment([compass_center, cy_pos], Stroke::new(2.0_f32, Color32::from_rgb(34, 197, 94)));
        painter.line_segment([compass_center, cz], Stroke::new(2.0_f32, Color32::from_rgb(59, 130, 246)));

        painter.text(cx, egui::Align2::CENTER_CENTER, "X", FontId::monospace(9.0), Color32::from_rgb(239, 68, 68));
        painter.text(cy_pos, egui::Align2::CENTER_CENTER, "Y", FontId::monospace(9.0), Color32::from_rgb(34, 197, 94));
        painter.text(cz, egui::Align2::CENTER_CENTER, "Z", FontId::monospace(9.0), Color32::from_rgb(59, 130, 246));

        // 11. Viewport Help & Status Overlay
        let info = format!(
            "Drag: Orbit | Shift/Middle-Drag: Pan | Scroll: Zoom | Zoom: {:.1}x | Children: {}",
            self.preview_zoom,
            children.len()
        );
        painter.text(
            rect.left_bottom() + Vec2::new(10.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            info,
            FontId::monospace(10.5),
            Color32::from_rgb(130, 150, 180),
        );
    }
}
