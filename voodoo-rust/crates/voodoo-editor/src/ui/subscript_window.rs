use crate::assets::AssetRegistry;
use crate::project::SubScriptData;
use crate::ui::hierarchy::PendingSpawnKind;
use crate::ui::node_canvas::NodeCanvasState;
use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use glam::{EulerRot, Mat4, Quat, Vec3};
use std::collections::HashMap;
use voodoo_core::{EntityId, LightData, LightKind, Scene, Transform, WaterPlaneData};
use voodoo_graph::{EventKind, ScriptNodeKind, compile_visual_script};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubScriptViewMode {
    SplitBoth,
    VisualScriptOnly,
    PreviewOnly,
}

pub struct SubScriptWindowState {
    pub is_open: bool,
    pub active_root_entity: Option<EntityId>,
    pub selected_child: Option<EntityId>,
    pub node_canvas: NodeCanvasState,
    pub view_mode: SubScriptViewMode,
    pub preview_yaw: f32,
    pub preview_pitch: f32,
    pub preview_zoom: f32,
    pub preview_wireframe: bool,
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
            active_root_entity: None,
            selected_child: None,
            node_canvas,
            view_mode: SubScriptViewMode::SplitBoth,
            preview_yaw: 0.75,
            preview_pitch: 0.45,
            preview_zoom: 1.0,
            preview_wireframe: true,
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
    pub fn open_for_entity(
        &mut self,
        root_eid: EntityId,
        sub_script: &SubScriptData,
    ) {
        self.is_open = true;
        self.active_root_entity = Some(root_eid);
        self.selected_child = Some(root_eid);
        self.node_canvas.set_script_graph(sub_script.graph.clone());
        self.node_canvas.modified = false;
        self.is_saved = true;
        self.save_status = "Saved".into();
        self.controller_notice = None;
    }

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        scene: &mut Scene,
        sub_scripts: &mut HashMap<EntityId, SubScriptData>,
        assets: &AssetRegistry,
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

        // Ensure sub_script exists in map
        if !sub_scripts.contains_key(&root_eid) {
            sub_scripts.insert(root_eid, SubScriptData::new(&root_name, false));
        }

        // Track graph modifications
        if self.node_canvas.modified {
            self.is_saved = false;
            self.save_status = "Unsaved Changes".into();
        }

        let window_title = format!("Isolated Sub-Scene & Sub-Script Editor — [{root_name}]");

        let mut is_window_open = self.is_open;
        egui::Window::new(window_title)
            .open(&mut is_window_open)
            .default_size(egui::Vec2::new(1040.0, 680.0))
            .min_size(egui::Vec2::new(720.0, 480.0))
            .resizable(true)
            .show(ctx, |ui| {
                // 1. HEADER
                self.draw_header(ui, root_eid, &root_name, sub_scripts);

                ui.separator();

                // 2. MAIN LAYOUT: Left child hierarchy + Right main area
                ui.horizontal(|ui| {
                    // LEFT COLUMN: Child Objects Hierarchy
                    ui.allocate_ui_with_layout(
                        egui::Vec2::new(260.0, ui.available_height()),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            self.draw_left_hierarchy(ui, root_eid, &root_name, scene);
                        },
                    );

                    ui.separator();

                    // RIGHT MAIN AREA: Visual Script Graph and/or 3D Preview
                    ui.allocate_ui_with_layout(
                        egui::Vec2::new(ui.available_width(), ui.available_height()),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            self.draw_main_area(ui, root_eid, &root_name, scene, assets);
                        },
                    );
                });
            });

        if !is_window_open {
            self.pending_close = true;
        }
    }

    fn draw_header(
        &mut self,
        ui: &mut egui::Ui,
        root_eid: EntityId,
        root_name: &str,
        sub_scripts: &mut HashMap<EntityId, SubScriptData>,
    ) {
        ui.horizontal(|ui| {
            ui.heading(format!("Owner: {root_name}"));

            ui.separator();

            // Controller Status Checkbox and Badge
            let mut is_controller = sub_scripts
                .get(&root_eid)
                .map(|ss| ss.is_controller)
                .unwrap_or(false);

            let old_is_controller = is_controller;
            if ui.checkbox(&mut is_controller, "Mark as Controller").changed() {
                if let Some(ss) = sub_scripts.get_mut(&root_eid) {
                    ss.is_controller = is_controller;
                }
                if is_controller {
                    // Enforce rule:
                    // "An object can have at most one attached controller, and a controller asset can be assigned to only one object."
                    let cur_id = sub_scripts.get(&root_eid).map(|ss| ss.id.clone()).unwrap_or_default();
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
                ui.colored_label(
                    Color32::from_rgb(50, 220, 120),
                    "[🎮 Active Controller]",
                );
            } else {
                ui.colored_label(
                    Color32::from_rgb(120, 180, 240),
                    "[📜 Standard Sub-Script]",
                );
            }

            ui.separator();

            // Save status & action
            if self.is_saved {
                ui.colored_label(Color32::from_rgb(100, 220, 100), "● Saved");
            } else {
                ui.colored_label(Color32::from_rgb(255, 170, 40), "● Unsaved Edits");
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

            // View mode selector
            ui.label("View:");
            ui.selectable_value(
                &mut self.view_mode,
                SubScriptViewMode::SplitBoth,
                "◫ Split Both",
            );
            ui.selectable_value(
                &mut self.view_mode,
                SubScriptViewMode::VisualScriptOnly,
                "📜 Script Graph",
            );
            ui.selectable_value(
                &mut self.view_mode,
                SubScriptViewMode::PreviewOnly,
                "🌐 3D Preview",
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("✕ Close Sub-Scene").clicked() {
                    self.pending_close = true;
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
    ) {
        ui.heading("Child Objects");
        ui.label("Objects created here belong to root.");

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

        // Hierarchy list: Root + Children
        let children = scene.children_of(root_eid);

        egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
            // Root Object
            let is_root_sel = self.selected_child == Some(root_eid);
            if ui
                .selectable_label(is_root_sel, format!("👑 [Root] {root_name}"))
                .clicked()
            {
                self.selected_child = Some(root_eid);
            }

            // Children Objects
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

                if ui
                    .selectable_label(is_sel, format!("  ↳ {c_name}{light_tag}{water_tag}"))
                    .clicked()
                {
                    self.selected_child = Some(*child_eid);
                }
            }
        });

        ui.separator();

        // Selected child or root inspector
        if let Some(target_eid) = self.selected_child {
            let is_root = target_eid == root_eid;
            if let Some(meta) = scene.entities.get_mut(target_eid) {
                ui.horizontal(|ui| {
                    ui.label(if is_root { "Root:" } else { "Child:" });
                    ui.add(egui::TextEdit::singleline(&mut meta.name).desired_width(120.0));
                    if !is_root && ui.small_button("Delete").clicked() {
                        self.pending_delete_child = Some(target_eid);
                    }
                });
            }

            if let Some(mut tr) = scene.transforms.local(target_eid) {
                ui.label(if is_root { "Root Transform" } else { "Local Transform (Rel. to Root)" });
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
                    ui.label("Scl:");
                    changed |= ui.add(egui::DragValue::new(&mut tr.scale.x).speed(0.05).range(0.05..=50.0)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut tr.scale.y).speed(0.05).range(0.05..=50.0)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut tr.scale.z).speed(0.05).range(0.05..=50.0)).changed();
                });

                if changed {
                    scene.transforms.set_local(target_eid, tr);
                    self.is_saved = false;
                    self.save_status = "Unsaved Changes".into();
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
    ) {
        match self.view_mode {
            SubScriptViewMode::VisualScriptOnly => {
                self.draw_script_editor(ui, root_name, assets);
            }
            SubScriptViewMode::PreviewOnly => {
                self.draw_3d_preview(ui, root_eid, root_name, scene);
            }
            SubScriptViewMode::SplitBoth => {
                let avail_width = ui.available_width();
                let half_width = (avail_width * 0.44).max(300.0);

                ui.horizontal(|ui| {
                    // Left: 3D Preview
                    ui.allocate_ui_with_layout(
                        egui::Vec2::new(half_width, ui.available_height()),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            self.draw_3d_preview(ui, root_eid, root_name, scene);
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
        ui.horizontal(|ui| {
            ui.label(format!("Visual Script Graph for {root_name}"));
            ui.colored_label(
                Color32::from_rgb(140, 200, 255),
                "Includes 'Event: Loaded In Scene'",
            );
        });

        // Use the dedicated visual script canvas
        self.node_canvas.active_tab = crate::ui::node_canvas::GraphEditorTab::VisualScript;
        self.node_canvas.draw_visual_script(ui, assets);
    }

    fn draw_3d_preview(
        &mut self,
        ui: &mut egui::Ui,
        root_eid: EntityId,
        root_name: &str,
        scene: &mut Scene,
    ) {
        ui.horizontal(|ui| {
            ui.label("3D Sub-Scene Hierarchy Preview");
            ui.label("Orbit: Drag | Zoom: Scroll");
            ui.checkbox(&mut self.preview_wireframe, "Axes & Wireframe");
        });

        let (rect, response) = ui.allocate_exact_size(
            egui::Vec2::new(ui.available_width(), ui.available_height() - 20.0),
            egui::Sense::drag(),
        );

        // Orbit camera controls
        if response.dragged() {
            let delta = response.drag_delta();
            self.preview_yaw += delta.x * 0.01;
            self.preview_pitch = (self.preview_pitch - delta.y * 0.01).clamp(-1.4, 1.4);
        }

        let scroll_delta = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_delta != 0.0 && response.hovered() {
            self.preview_zoom = (self.preview_zoom * (1.0 + scroll_delta * 0.002)).clamp(0.2, 5.0);
        }

        let painter = ui.painter_at(rect);

        // Background
        painter.rect_filled(rect, 4.0, Color32::from_rgb(18, 22, 28));
        painter.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::from_rgb(45, 55, 70)));

        // Camera projection
        let center_2d = rect.center();
        let scale_factor = 28.0 * self.preview_zoom;

        let cy = self.preview_yaw.cos();
        let sy = self.preview_yaw.sin();
        let cp = self.preview_pitch.cos();
        let sp = self.preview_pitch.sin();

        // 3D to 2D projection function
        let project = |v: Vec3| -> Pos2 {
            // Camera rotation (Yaw then Pitch)
            let x1 = cy * v.x + sy * v.z;
            let z1 = -sy * v.x + cy * v.z;
            let y1 = cp * v.y - sp * z1;
            let z2 = sp * v.y + cp * z1;

            let pers_factor = 1.0 / (1.0 + z2 * 0.035).max(0.15);
            Pos2::new(
                center_2d.x + x1 * scale_factor * pers_factor,
                center_2d.y - y1 * scale_factor * pers_factor,
            )
        };

        // Draw 3D Ground Grid around root
        let grid_size = 5;
        let grid_step = 1.0;
        let grid_col = Color32::from_rgb(32, 40, 52);
        for i in -grid_size..=grid_size {
            let fi = i as f32 * grid_step;
            let p1 = project(Vec3::new(fi, 0.0, -grid_size as f32 * grid_step));
            let p2 = project(Vec3::new(fi, 0.0, grid_size as f32 * grid_step));
            painter.line_segment([p1, p2], Stroke::new(1.0, grid_col));

            let p3 = project(Vec3::new(-grid_size as f32 * grid_step, 0.0, fi));
            let p4 = project(Vec3::new(grid_size as f32 * grid_step, 0.0, fi));
            painter.line_segment([p3, p4], Stroke::new(1.0, grid_col));
        }

        // Draw Root Entity
        let root_world_pos = scene.transforms.world(root_eid)
            .map(|m| m.col(3).truncate())
            .unwrap_or(Vec3::ZERO);

        let root_local_tr = scene.transforms.local(root_eid).unwrap_or_default();
        let root_2d = project(Vec3::ZERO);

        // Root axes
        if self.preview_wireframe {
            let ax_x = project(Vec3::X * 1.5);
            let ax_y = project(Vec3::Y * 1.5);
            let ax_z = project(Vec3::Z * 1.5);
            painter.line_segment([root_2d, ax_x], Stroke::new(2.0, Color32::from_rgb(220, 70, 70)));
            painter.line_segment([root_2d, ax_y], Stroke::new(2.0, Color32::from_rgb(70, 220, 70)));
            painter.line_segment([root_2d, ax_z], Stroke::new(2.0, Color32::from_rgb(70, 120, 240)));
        }

        // Draw Root marker box / circle
        painter.circle_filled(root_2d, 9.0, Color32::from_rgb(240, 180, 50));
        painter.circle_stroke(root_2d, 11.0, Stroke::new(2.0, Color32::WHITE));
        painter.text(
            root_2d + Vec2::new(14.0, -4.0),
            egui::Align2::LEFT_CENTER,
            format!("👑 {root_name} (Root)"),
            egui::FontId::proportional(13.0),
            Color32::from_rgb(255, 220, 120),
        );

        // Draw Children Entities
        let children = scene.children_of(root_eid);
        for child_eid in &children {
            let child_local_tr = scene.transforms.local(*child_eid).unwrap_or_default();
            let c_pos_local = child_local_tr.translation;
            let child_2d = project(c_pos_local);

            let is_child_sel = self.selected_child == Some(*child_eid);

            // Hierarchy line from Root to Child
            painter.line_segment(
                [root_2d, child_2d],
                Stroke::new(
                    if is_child_sel { 2.5 } else { 1.5 },
                    if is_child_sel {
                        Color32::from_rgb(100, 220, 255)
                    } else {
                        Color32::from_rgb(80, 140, 180)
                    },
                ),
            );

            // Child shape marker
            let c_name = scene
                .entities
                .get(*child_eid)
                .map(|m| m.name.clone())
                .unwrap_or_else(|| "Child".into());

            let child_color = if scene.light_of_entity(*child_eid).is_some() {
                Color32::from_rgb(255, 230, 80)
            } else if scene.water_entity == Some(*child_eid) {
                Color32::from_rgb(50, 180, 240)
            } else {
                Color32::from_rgb(130, 210, 150)
            };

            painter.circle_filled(child_2d, 7.0, child_color);
            if is_child_sel {
                painter.circle_stroke(child_2d, 10.0, Stroke::new(2.0, Color32::WHITE));
            }

            // Label
            painter.text(
                child_2d + Vec2::new(10.0, -2.0),
                egui::Align2::LEFT_CENTER,
                format!("{c_name} ({:.1}, {:.1}, {:.1})", c_pos_local.x, c_pos_local.y, c_pos_local.z),
                egui::FontId::proportional(11.0),
                if is_child_sel { Color32::WHITE } else { Color32::from_rgb(190, 205, 220) },
            );
        }

        // Overlay status info
        let info = format!(
            "Root Pos: ({:.2}, {:.2}, {:.2}) | Children: {} | Zoom: {:.1}x",
            root_world_pos.x, root_world_pos.y, root_world_pos.z, children.len(), self.preview_zoom
        );
        painter.text(
            rect.left_top() + Vec2::new(10.0, 10.0),
            egui::Align2::LEFT_TOP,
            info,
            egui::FontId::monospace(11.0),
            Color32::from_rgb(140, 160, 180),
        );
    }
}
