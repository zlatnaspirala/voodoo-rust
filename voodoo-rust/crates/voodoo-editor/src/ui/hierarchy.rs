use glam::{EulerRot, Quat, Vec3};
use voodoo_core::{EntityId, LightKind, MaterialId, Scene, VertexAnimMode};
use voodoo_render::VoodooRenderer;
use voodoo_render::texture_atlas::{AtlasImage, build_texture_atlas};
use voodoo_rhi::RhiDevice;
use voodoo_gltf::{
    BlockingVolumesDocument, TerrainPreset,
};
use voodoo_net::{NetEmitMask, NetTransport, NetworkSession, ReplicationPacket};
use voodoo_physics::{MotionType, PhysicsWorld};
use crate::ui::game_ui::{UiCanvas, UiElementKind, UiTextAlign};
use crate::assets::{AssetKind, AssetRegistry};
use voodoo_gltf::{NormalMapType, PbrMaterialTextureSet};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingSpawnKind {
    Cube,
    Sphere,
    PlanarWater,
}

fn draw_texture_slot(
    ui: &mut egui::Ui,
    label: &str,
    tooltip: &str,
    material_id: MaterialId,
    selected: &mut Option<String>,
    paths: &[String],
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(tooltip);
        egui::ComboBox::from_id_salt((label, material_id))
            .width(155.0)
            .selected_text(selected.as_deref().unwrap_or("None"))
            .show_ui(ui, |ui| {
                if ui.selectable_label(selected.is_none(), "None").clicked() {
                    *selected = None;
                    changed = true;
                }
                for path in paths {
                    if ui.selectable_label(selected.as_deref() == Some(path.as_str()), path).clicked() {
                        *selected = Some(path.clone());
                        changed = true;
                    }
                }
            });
    });
    changed
}

pub(crate) fn sync_material_texture_atlas(
    renderer: &mut VoodooRenderer,
    rhi: &mut dyn RhiDevice,
    material_sets: &HashMap<MaterialId, PbrMaterialTextureSet>,
    assets: &AssetRegistry,
) {
    let mut paths = BTreeSet::new();
    for set in material_sets.values() {
        for path in [
            set.base_color.as_ref(),
            set.normal.as_ref(),
            set.roughness.as_ref(),
            set.metallic.as_ref(),
            set.ao.as_ref(),
            set.orm.as_ref(),
            set.displacement.as_ref(),
        ].into_iter().flatten() {
            paths.insert(path.clone());
        }
    }

    let mut images = BTreeMap::new();
    for path in paths {
        if let Ok(Some(decoded)) = assets.decode_texture(&path) {
            images.insert(path.clone(), AtlasImage {
                key: path,
                width: decoded.width,
                height: decoded.height,
                rgba8: decoded.rgba8,
            });
        }
    }
    let atlas_images: Vec<AtlasImage> = images.into_values().collect();
    if let Ok(atlas) = build_texture_atlas(&atlas_images, 4096) {
        renderer.upload_material_texture_atlas(rhi, &atlas, material_sets);
    }
}

fn draw_material_controls(
    ui: &mut egui::Ui,
    renderer: &mut VoodooRenderer,
    rhi: &mut dyn RhiDevice,
    material_id: MaterialId,
    textures: &mut PbrMaterialTextureSet,
    assets: &AssetRegistry,
) -> bool {
    let Some((mut base_color, mut metallic, mut roughness, mut emissive)) =
        renderer.material_snapshot(material_id)
    else {
        ui.colored_label(egui::Color32::YELLOW, "Material slot is unavailable.");
        return false;
    };

    let mut changed = false;
    let texture_paths: Vec<String> = assets.entries.iter()
        .filter(|entry| entry.kind == AssetKind::Texture)
        .map(|entry| entry.rel_path.clone())
        .collect();
    ui.separator();
    ui.label("PBR Texture Maps");
    changed |= draw_texture_slot(ui, "Diffuse / Base Color", "Albedo texture. Surface color without baked lighting.", material_id, &mut textures.base_color, &texture_paths);
    changed |= draw_texture_slot(ui, "AO", "Grayscale ambient occlusion: creases, corners and cavities.", material_id, &mut textures.ao, &texture_paths);
    changed |= draw_texture_slot(ui, "AO / Rough / Metal (ORM)", "Packed channels: R = AO, G = Roughness, B = Metallic.", material_id, &mut textures.orm, &texture_paths);
    changed |= draw_texture_slot(ui, "Rough", "Black = smooth reflections; white = rough, blurry reflections.", material_id, &mut textures.roughness, &texture_paths);
    changed |= draw_texture_slot(ui, "Metallic", "Grayscale metalness: black = dielectric, white = metal.", material_id, &mut textures.metallic, &texture_paths);
    changed |= draw_texture_slot(ui, "Displacement", "Height map for geometry displacement or parallax mapping.", material_id, &mut textures.displacement, &texture_paths);
    changed |= draw_texture_slot(ui, "Normal", "Tangent-space normal map used for lighting.", material_id, &mut textures.normal, &texture_paths);
    ui.horizontal(|ui| {
        ui.label("Normal convention");
        egui::ComboBox::from_id_salt(("normal_map_type", material_id))
            .selected_text(match textures.normal_map_type { NormalMapType::DirectX => "DirectX (Y−)", NormalMapType::OpenGL => "OpenGL (Y+)" })
            .show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut textures.normal_map_type, NormalMapType::DirectX, "DirectX (Y−)").changed();
                changed |= ui.selectable_value(&mut textures.normal_map_type, NormalMapType::OpenGL, "OpenGL (Y+)").changed();
            });
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Base Color");
        let mut rgb = [base_color[0], base_color[1], base_color[2]];
        if ui.color_edit_button_rgb(&mut rgb).changed() {
            base_color[..3].copy_from_slice(&rgb);
            changed = true;
        }
    });
    changed |= ui
        .add(egui::Slider::new(&mut metallic, 0.0..=1.0).text("Metallic"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut roughness, 0.04..=1.0).text("Roughness"))
        .changed();
    ui.horizontal(|ui| {
        ui.label("Emissive");
        if ui.color_edit_button_rgb(&mut emissive).changed() {
            changed = true;
        }
    });

    if changed {
        renderer.update_material(rhi, material_id, base_color, metallic, roughness, emissive);
    }
    changed
}

pub struct HierarchyUiState {
    pub selected_entity: Option<EntityId>,
    pub selected_ui_element: Option<u32>,
    pub signal_url: String,
    pub room_name: String,
    pub use_matchmaking: bool,
    pub matchmaking_queue: String,
    pub matchmaking_region: String,
    pub matchmaking_max_players: u16,
    pub terrain_preset: TerrainPreset,
    pub terrain_height_scale: f32,
    pub terrain_json: String,
    pub terrain_status: String,
    pub pending_terrain_spawn: Option<BlockingVolumesDocument>,
    pub pending_terrain_export: bool,
    pub pending_spawn_object: Option<PendingSpawnKind>,
    pub pending_spawn_geometry: Option<String>,
    pub pending_create_subscript: Option<EntityId>,
    pub pending_open_subscript: Option<EntityId>,
    pub pending_delete_entity: Option<EntityId>,
    pub scene_modified: bool,
    pub material_textures: HashMap<MaterialId, PbrMaterialTextureSet>,
    /// Asset path associated with each renderer material handle.
    pub material_assets: HashMap<(EntityId, MaterialId), String>,
    /// Material asset assignments are applied by the app after the hierarchy UI pass.
    pub pending_material_assignments: Vec<(EntityId, MaterialId, String)>,
    pub pending_material_edits: Vec<MaterialId>,
}

impl Default for HierarchyUiState {
    fn default() -> Self {
        Self {
            selected_entity: None,
            selected_ui_element: None,
            signal_url: "ws://127.0.0.1:9090/ws".into(),
            room_name: "arena-01".into(),
            use_matchmaking: false,
            matchmaking_queue: "default".into(),
            matchmaking_region: "global".into(),
            matchmaking_max_players: 2,
            terrain_preset: TerrainPreset::RollingHills,
            terrain_height_scale: 2.5,
            terrain_json: String::new(),
            terrain_status: String::new(),
            pending_terrain_spawn: None,
            pending_terrain_export: false,
            pending_spawn_object: None,
            pending_spawn_geometry: None,
            pending_create_subscript: None,
            pending_open_subscript: None,
            pending_delete_entity: None,
            scene_modified: false,
            material_textures: HashMap::new(),
            material_assets: HashMap::new(),
            pending_material_assignments: Vec::new(),
            pending_material_edits: Vec::new(),
        }
    }
}

impl HierarchyUiState {
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        scene: &mut Scene,
        physics: &mut PhysicsWorld,
        net: &mut NetworkSession,
        renderer: &mut VoodooRenderer,
        assets: &AssetRegistry,
        rhi: &mut dyn RhiDevice,
        ui_canvas: &mut UiCanvas,
        sub_scripts: &std::collections::HashMap<EntityId, crate::project::SubScriptData>,
        hidden_entities: &std::collections::HashSet<EntityId>,
        imported_animations: &[(voodoo_gltf::AnimationClip, Vec<EntityId>)],
        signaling_status: &str,
        signaling_log: &[String],
    ) {
        ui.heading("Scene Hierarchy");
        ui.label(format!(
            "Entities: {} | Meshes: {} | Splats: {}",
            scene.entities.len(),
            scene.instances.len(),
            scene.splat_instances.len()
        ));
        ui.separator();

        egui::ScrollArea::vertical()
            .id_salt("scene_hierarchy_entities")
            .max_height(190.0)
            .show(ui, |ui| {
            let ids: Vec<(EntityId, String, bool, Option<EntityId>)> = scene
                .entities
                .iter()
                .filter(|(id, _)| !hidden_entities.contains(id))
                .map(|(id, m)| (id, m.name.clone(), m.active, scene.parent(id)))
                .collect();
            for (id, name, active, parent) in ids {
                let selected = self.selected_entity == Some(id);
                let mut tags = String::new();
                if physics.has_body(id) { tags.push_str(" [phy]"); }
                if scene.kinematic.bodies.values().any(|body| body.entity == Some(id)) {
                    tags.push_str(" [kinematicCustom]");
                }
                if scene.instances.iter().any(|instance| instance.entity == id) {
                    tags.push_str(" [static mesh]");
                }
                if scene.splat_instances.iter().any(|s| s.entity == id) {
                    tags.push_str(" [3DGS splat]");
                }
                if imported_animations.iter().any(|(_, entities)| entities.contains(&id)) {
                    tags.push_str(" [animation bvh]");
                }
                if let Some(ss) = sub_scripts.get(&id) {
                    tags.push_str(if ss.is_controller { " [🎮 Ctrl]" } else { " [📜 Sub]" });
                }
                let indent = if parent.is_some() { "  ↳ " } else { "" };
                let label = if active {
                    format!("{indent}{name}{tags}")
                } else {
                    format!("{indent}{name} (inactive){tags}")
                };
                let row = ui.add_sized(
                    [ui.available_width(), 23.0],
                    egui::SelectableLabel::new(selected, label),
                );
                if row.clicked() {
                    self.selected_entity = Some(id);
                    self.selected_ui_element = None;
                }
            }
        });

        ui.separator();
        ui.collapsing("App & Game UI", |ui| {
        ui.horizontal(|ui| {
            ui.checkbox(&mut ui_canvas.enabled, "Active HUD");
        });

        // Quick add toolbar
        ui.horizontal_wrapped(|ui| {
            ui.label("Add UI:");
            if ui.small_button("➕ Panel").on_hover_text("Add Container Panel").clicked() {
                let id = ui_canvas.add_panel("Panel", 20.0, 20.0, 260.0, 180.0);
                self.selected_ui_element = Some(id);
                self.selected_entity = None;
                self.scene_modified = true;
            }
            if ui.small_button("🔘 Button").on_hover_text("Add Interactive Button").clicked() {
                let parent = self.selected_ui_element.filter(|&id| ui_canvas.find_by_id(id).map_or(false, |e| e.kind == UiElementKind::Panel));
                let id = ui_canvas.add_button("Button", parent, 20.0, 20.0, 140.0, 40.0, "Click Me");
                self.selected_ui_element = Some(id);
                self.selected_entity = None;
                self.scene_modified = true;
            }
            if ui.small_button("🔲 Switch").on_hover_text("Add Toggle Switch").clicked() {
                let parent = self.selected_ui_element.filter(|&id| ui_canvas.find_by_id(id).map_or(false, |e| e.kind == UiElementKind::Panel));
                let id = ui_canvas.add_switch("Switch", parent, 20.0, 20.0, 150.0, 32.0, "Toggle Option", true);
                self.selected_ui_element = Some(id);
                self.selected_entity = None;
                self.scene_modified = true;
            }
            if ui.small_button("🔤 Label").on_hover_text("Add Text Label").clicked() {
                let parent = self.selected_ui_element.filter(|&id| ui_canvas.find_by_id(id).map_or(false, |e| e.kind == UiElementKind::Panel));
                let id = ui_canvas.add_label("Label", parent, 20.0, 20.0, 160.0, 28.0, "Status Text", 16.0);
                self.selected_ui_element = Some(id);
                self.selected_entity = None;
                self.scene_modified = true;
            }
            if ui.small_button("🎚️ Slider").on_hover_text("Add Value Slider").clicked() {
                let parent = self.selected_ui_element.filter(|&id| ui_canvas.find_by_id(id).map_or(false, |e| e.kind == UiElementKind::Panel));
                let id = ui_canvas.add_slider("Slider", parent, 20.0, 20.0, 180.0, 36.0, 0.5, 0.0, 1.0);
                self.selected_ui_element = Some(id);
                self.selected_entity = None;
                self.scene_modified = true;
            }
        });

        // Dedicated UI Canvas Tree Container
        egui::ScrollArea::vertical()
            .id_salt("app_game_ui_tree")
            .max_height(110.0)
            .show(ui, |ui| {
            let canvas_selected = self.selected_ui_element == Some(0);
            let canvas_row = ui.add_sized(
                [ui.available_width(), 23.0],
                egui::SelectableLabel::new(
                    canvas_selected,
                    format!("🖥️ UI Canvas (Parent Container - {} elements)", ui_canvas.elements.len()),
                ),
            );
            if canvas_row.clicked() {
                self.selected_ui_element = Some(0);
                self.selected_entity = None;
            }

            let panels: Vec<u32> = ui_canvas
                .elements
                .iter()
                .filter(|e| e.kind == UiElementKind::Panel)
                .map(|e| e.id)
                .collect();

            for pid in panels {
                if let Some(panel) = ui_canvas.find_by_id(pid) {
                    let sel = self.selected_ui_element == Some(pid);
                    let label = format!("  🖼️ {} [Panel: {}x{}]", panel.name, panel.w as i32, panel.h as i32);
                    let row = ui.add_sized(
                        [ui.available_width(), 22.0],
                        egui::SelectableLabel::new(sel, label),
                    );
                    if row.clicked() {
                        self.selected_ui_element = Some(pid);
                        self.selected_entity = None;
                    }

                    let child_ids: Vec<u32> = ui_canvas
                        .elements
                        .iter()
                        .filter(|e| e.parent_id == Some(pid))
                        .map(|e| e.id)
                        .collect();

                    for cid in child_ids {
                        if let Some(child) = ui_canvas.find_by_id(cid) {
                            let c_sel = self.selected_ui_element == Some(cid);
                            let c_label = format!("    ↳ {} {} [{}]", child.kind.icon(), child.name, child.kind.label());
                            let c_row = ui.add_sized(
                                [ui.available_width(), 21.0],
                                egui::SelectableLabel::new(c_sel, c_label),
                            );
                            if c_row.clicked() {
                                self.selected_ui_element = Some(cid);
                                self.selected_entity = None;
                            }
                        }
                    }
                }
            }

            let root_elements: Vec<u32> = ui_canvas
                .elements
                .iter()
                .filter(|e| e.parent_id.is_none() && e.kind != UiElementKind::Panel)
                .map(|e| e.id)
                .collect();

            for eid in root_elements {
                if let Some(elem) = ui_canvas.find_by_id(eid) {
                    let sel = self.selected_ui_element == Some(eid);
                    let label = format!("  {} {} [{}]", elem.kind.icon(), elem.name, elem.kind.label());
                    let row = ui.add_sized(
                        [ui.available_width(), 22.0],
                        egui::SelectableLabel::new(sel, label),
                    );
                    if row.clicked() {
                        self.selected_ui_element = Some(eid);
                        self.selected_entity = None;
                    }
                }
            }
        });

        // UI Canvas or Element Inspector
        let mut delete_ui_id = None;
        let mut duplicate_ui_id = None;
        if self.selected_ui_element == Some(0) {
            ui.separator();
            ui.heading("🖥️ UI Canvas Settings");
            ui.label(format!("Total UI Elements: {}", ui_canvas.elements.len()));
            ui.checkbox(&mut ui_canvas.enabled, "Enable UI Canvas (HUD)");
            ui.horizontal(|ui| {
                if ui.button("Clear All UI").clicked() {
                    ui_canvas.elements.clear();
                    self.selected_ui_element = None;
                    self.scene_modified = true;
                }
                if ui.button("Reset Default HUD").clicked() {
                    *ui_canvas = UiCanvas::default();
                    self.scene_modified = true;
                }
            });
        } else if let Some(elem_id) = self.selected_ui_element {
            let panel_options: Vec<(Option<u32>, String)> = std::iter::once((None, "None (Canvas Root)".to_string()))
                .chain(
                    ui_canvas
                        .elements
                        .iter()
                        .filter(|e| e.kind == UiElementKind::Panel && e.id != elem_id)
                        .map(|e| (Some(e.id), format!("Panel: {}", e.name))),
                )
                .collect();

            if let Some(elem) = ui_canvas.find_by_id_mut(elem_id) {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.heading(format!("{} UI Inspector", elem.kind.icon()));
                    if ui.small_button("📋 Duplicate").clicked() {
                        duplicate_ui_id = Some(elem_id);
                    }
                    if ui.small_button("🗑️ Delete").clicked() {
                        delete_ui_id = Some(elem_id);
                    }
                });

                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        if ui.text_edit_singleline(&mut elem.name).changed() {
                            self.scene_modified = true;
                        }
                        if ui.checkbox(&mut elem.visible, "Visible").changed() {
                            self.scene_modified = true;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Parent Container:");
                        let current_label = panel_options
                            .iter()
                            .find(|(pid, _)| *pid == elem.parent_id)
                            .map(|(_, l)| l.as_str())
                            .unwrap_or("None");

                        egui::ComboBox::from_id_salt(format!("ui_parent_{}", elem_id))
                            .selected_text(current_label)
                            .show_ui(ui, |ui| {
                                for (pid, label) in panel_options {
                                    if ui.selectable_label(elem.parent_id == pid, label).clicked() {
                                        elem.parent_id = pid;
                                        self.scene_modified = true;
                                    }
                                }
                            });
                    });
                });

                ui.group(|ui| {
                    ui.label(egui::RichText::new("📐 Geometry & Layout").strong());
                    ui.horizontal(|ui| {
                        ui.label("Pos:");
                        if ui.add(egui::DragValue::new(&mut elem.x).speed(1.0).prefix("X: ")).changed() {
                            self.scene_modified = true;
                        }
                        if ui.add(egui::DragValue::new(&mut elem.y).speed(1.0).prefix("Y: ")).changed() {
                            self.scene_modified = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Size:");
                        if ui.add(egui::DragValue::new(&mut elem.w).range(10.0..=2000.0).speed(1.0).prefix("W: ")).changed() {
                            self.scene_modified = true;
                        }
                        if ui.add(egui::DragValue::new(&mut elem.h).range(8.0..=2000.0).speed(1.0).prefix("H: ")).changed() {
                            self.scene_modified = true;
                        }
                    });
                });

                ui.group(|ui| {
                    ui.label(egui::RichText::new("🔤 Typography & Content").strong());
                    ui.horizontal(|ui| {
                        ui.label("Text:");
                        if ui.text_edit_singleline(&mut elem.text).changed() {
                            self.scene_modified = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Font Size:");
                        if ui.add(egui::DragValue::new(&mut elem.font_size).range(8.0..=72.0).speed(0.5)).changed() {
                            self.scene_modified = true;
                        }
                        ui.label("Color:");
                        let mut c = [elem.text_color[0], elem.text_color[1], elem.text_color[2]];
                        if ui.color_edit_button_rgb(&mut c).changed() {
                            elem.text_color[0] = c[0];
                            elem.text_color[1] = c[1];
                            elem.text_color[2] = c[2];
                            self.scene_modified = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Align:");
                        if ui.selectable_label(elem.align == UiTextAlign::Left, "Left").clicked() {
                            elem.align = UiTextAlign::Left;
                            self.scene_modified = true;
                        }
                        if ui.selectable_label(elem.align == UiTextAlign::Center, "Center").clicked() {
                            elem.align = UiTextAlign::Center;
                            self.scene_modified = true;
                        }
                        if ui.selectable_label(elem.align == UiTextAlign::Right, "Right").clicked() {
                            elem.align = UiTextAlign::Right;
                            self.scene_modified = true;
                        }
                    });
                });

                ui.group(|ui| {
                    ui.label(egui::RichText::new("🎨 Style & Appearance").strong());
                    ui.horizontal(|ui| {
                        ui.label("Background:");
                        let mut bg = [elem.bg_color[0], elem.bg_color[1], elem.bg_color[2]];
                        if ui.color_edit_button_rgb(&mut bg).changed() {
                            elem.bg_color[0] = bg[0];
                            elem.bg_color[1] = bg[1];
                            elem.bg_color[2] = bg[2];
                            self.scene_modified = true;
                        }
                        ui.label("Border:");
                        let mut bd = [elem.border_color[0], elem.border_color[1], elem.border_color[2]];
                        if ui.color_edit_button_rgb(&mut bd).changed() {
                            elem.border_color[0] = bd[0];
                            elem.border_color[1] = bd[1];
                            elem.border_color[2] = bd[2];
                            self.scene_modified = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Border Width:");
                        if ui.add(egui::DragValue::new(&mut elem.border_width).range(0.0..=12.0).speed(0.2)).changed() {
                            self.scene_modified = true;
                        }
                        ui.label("Radius:");
                        if ui.add(egui::DragValue::new(&mut elem.corner_radius).range(0.0..=50.0).speed(0.5)).changed() {
                            self.scene_modified = true;
                        }
                    });
                });

                match elem.kind {
                    UiElementKind::Switch => {
                        ui.group(|ui| {
                            ui.label(egui::RichText::new("⚡ Switch State").strong());
                            if ui.checkbox(&mut elem.is_on, "Is On / Checked").changed() {
                                self.scene_modified = true;
                            }
                        });
                    }
                    UiElementKind::Slider => {
                        ui.group(|ui| {
                            ui.label(egui::RichText::new("🎚️ Slider Range & Value").strong());
                            if ui.add(egui::Slider::new(&mut elem.value, elem.min_val..=elem.max_val).text("Value")).changed() {
                                self.scene_modified = true;
                            }
                            ui.horizontal(|ui| {
                                if ui.add(egui::DragValue::new(&mut elem.min_val).speed(0.1).prefix("Min: ")).changed() {
                                    self.scene_modified = true;
                                }
                                if ui.add(egui::DragValue::new(&mut elem.max_val).speed(0.1).prefix("Max: ")).changed() {
                                    self.scene_modified = true;
                                }
                            });
                        });
                    }
                    _ => {}
                }
            }
        }

        if let Some(id) = duplicate_ui_id {
            if let Some(new_id) = ui_canvas.duplicate(id) {
                self.selected_ui_element = Some(new_id);
                self.scene_modified = true;
            }
        }
        if let Some(id) = delete_ui_id {
            ui_canvas.remove(id);
            self.selected_ui_element = None;
            self.scene_modified = true;
        }
        });

        ui.separator();
        let mut delete_selected = false;
        if let Some(eid) = self.selected_entity {
            if let Some(meta) = scene.entities.get_mut(eid) {
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut meta.active, "").changed() {
                        self.scene_modified = true;
                    }
                    if ui
                        .add(egui::TextEdit::singleline(&mut meta.name).desired_width(140.0))
                        .changed()
                    {
                        self.scene_modified = true;
                    }
                    if ui.small_button("Delete").clicked() {
                        delete_selected = true;
                    }
                });

                // Create My Own Sub-Script / Open Sub-Script action
                ui.horizontal_wrapped(|ui| {
                    if let Some(ss) = sub_scripts.get(&eid) {
                        let btn_label = if ss.is_controller {
                            "🎮 Open Controller Sub-Script"
                        } else {
                            "📜 Open Sub-Script"
                        };
                        if ui.button(btn_label).clicked() {
                            self.pending_open_subscript = Some(eid);
                        }
                    } else {
                        if ui.button("➕ Create My Own Sub-Script").clicked() {
                            self.pending_create_subscript = Some(eid);
                        }
                    }
                });
            }

            if let Some(mut tr) = scene.transforms.local(eid) {
                ui.label("Transform");
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label("Pos:");
                    changed |= ui
                        .add(egui::DragValue::new(&mut tr.translation.x).speed(0.1))
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut tr.translation.y).speed(0.1))
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut tr.translation.z).speed(0.1))
                        .changed();
                });

                let (rx, ry, rz) = tr.rotation.to_euler(EulerRot::XYZ);
                let mut deg = [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()];
                let mut rot_changed = false;
                ui.horizontal(|ui| {
                    ui.label("Rot:");
                    rot_changed |= ui
                        .add(egui::DragValue::new(&mut deg[0]).speed(1.0).suffix("°"))
                        .changed();
                    rot_changed |= ui
                        .add(egui::DragValue::new(&mut deg[1]).speed(1.0).suffix("°"))
                        .changed();
                    rot_changed |= ui
                        .add(egui::DragValue::new(&mut deg[2]).speed(1.0).suffix("°"))
                        .changed();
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
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut tr.scale.x)
                                .speed(0.05)
                                .range(0.05..=100.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut tr.scale.y)
                                .speed(0.05)
                                .range(0.05..=100.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut tr.scale.z)
                                .speed(0.05)
                                .range(0.05..=100.0),
                        )
                        .changed();
                });

                if changed {
                    scene.transforms.set_local(eid, tr);


                if physics.has_body(eid) {
                        physics.set_body_transform(eid, tr.translation, tr.rotation);
                    }
                    self.scene_modified = true;
                }

                let material_ids: Vec<MaterialId> = scene
                    .instances
                    .iter()
                    .filter(|instance| instance.entity == eid)
                    .map(|instance| instance.material)
                    .collect();
                ui.separator();
                let mut material_changed = false;
                egui::CollapsingHeader::new("Material")
                    .default_open(true)
                    .show(ui, |ui| {
                        if material_ids.is_empty() {
                            ui.weak("No mesh is attached to this object.");
                        } else {
                            if material_ids.len() > 1 {
                                ui.small("Materials are assigned per mesh.");
                            }
                            for (index, material_id) in material_ids.iter().copied().enumerate() {
                                if material_ids.len() > 1 {
                                    ui.label(format!("Mesh {} Material", index + 1));
                                }
                                let selected_asset = self.material_assets.get(&(eid, material_id)).cloned();
                                let selected_label = selected_asset.as_deref().unwrap_or("Inline material");
                                egui::ComboBox::from_id_salt(("material_asset_picker", eid, index))
                                    .selected_text(selected_label)
                                    .width(190.0)
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(selected_asset.is_none(), "Inline material").clicked() {
                                            self.pending_material_assignments.push((eid, material_id, String::new()));
                                        }
                                        for entry in assets.entries.iter().filter(|entry| entry.kind == AssetKind::Material) {
                                            if ui.selectable_label(selected_asset.as_deref() == Some(entry.rel_path.as_str()), &entry.rel_path).clicked() {
                                                self.pending_material_assignments.push((eid, material_id, entry.rel_path.clone()));
                                            }
                                        }
                                    });
                                material_changed |=
                                    draw_material_controls(
                                        ui, renderer, rhi, material_id,
                                        self.material_textures.entry(material_id).or_default(),
                                        assets,
                                    );
                                if material_ids.len() > 1 && index + 1 < material_ids.len() {
                                    ui.separator();
                                }
                            }
                        }
                    });
                if material_changed {
                    sync_material_texture_atlas(renderer, rhi, &self.material_textures, assets);
                    for material_id in material_ids.iter().copied() {
                        if !self.pending_material_edits.contains(&material_id) {
                            self.pending_material_edits.push(material_id);
                        }
                    }
                    self.scene_modified = true;
                }

                if physics.has_body(eid) {
                    let cur_motion = physics.motion_type(eid).unwrap_or(MotionType::Static);
                    let mode_label = match cur_motion {
                        MotionType::Static => "Static",
                        MotionType::Kinematic => "Kinematic",
                        MotionType::Dynamic => "RigidBody (Dynamic)",
                    };
                    ui.label(format!("Real Physics Mode: {mode_label}"));
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .selectable_label(
                                cur_motion == MotionType::Kinematic,
                                "Switch to Kinematic",
                            )
                            .clicked()
                        {
                            physics.switch_to_kinematic(eid);
                            self.scene_modified = true;
                        }
                        if ui
                            .selectable_label(
                                cur_motion == MotionType::Dynamic,
                                "Switch to RigidBody",
                            )
                            .clicked()
                        {
                            physics.set_body_transform(eid, tr.translation, tr.rotation);
                            physics.switch_to_rigidbody(eid);
                            self.scene_modified = true;
                        }
                        if ui
                            .selectable_label(cur_motion == MotionType::Static, "Static")
                            .clicked()
                        {
                            physics.set_body_transform(eid, tr.translation, tr.rotation);
                            physics.switch_to_static(eid);
                            self.scene_modified = true;
                        }
                    });
                    if ui.button("Apply Jolt Impulse (+Y)").clicked() {
                        physics.apply_impulse(eid, Vec3::new(0.0, 9.5, 0.0));
                        if let Some(slot) = scene.transforms.slot_of(eid) {
                            net.send_packet(&ReplicationPacket::ApplyImpulseRpc {
                                entity_slot: slot as u32,
                                impulse: [0.0, 9.5, 0.0],
                            });
                        }
                    }
                }
            }



            if scene.water_entity == Some(eid) {
                if let Some(water) = scene.water.as_mut() {
                    ui.separator();
                    ui.label("Planar Water Component");
                    let mut wc = false;
                    wc |= ui
                        .add(egui::Slider::new(&mut water.size, 8.0..=300.0).text("Size"))
                        .changed();
                    wc |= ui
                        .add(egui::Slider::new(&mut water.wave_scale, 0.02..=2.0).text("Wave Scale"))
                        .changed();
                    wc |= ui
                        .add(egui::Slider::new(&mut water.wave_speed, 0.0..=4.0).text("Wave Speed"))
                        .changed();
                    wc |= ui
                        .add(egui::Slider::new(&mut water.distortion, 0.0..=0.25).text("Distortion"))
                        .changed();
                    if wc {
                        self.scene_modified = true;
                    }
                }
            }

            if let Some(light) = scene.light_mut(eid) {
                ui.separator();
                ui.label("Light Component");
                let mut lc = false;
                ui.horizontal_wrapped(|ui| {
                    lc |= ui
                        .selectable_value(&mut light.kind, LightKind::Directional, "Directional")
                        .changed();
                    lc |= ui
                        .selectable_value(&mut light.kind, LightKind::Point, "Point")
                        .changed();
                    lc |= ui
                        .selectable_value(&mut light.kind, LightKind::Spot, "Spot")
                        .changed();
                });
                let mut rgb = [light.color.x, light.color.y, light.color.z];
                ui.horizontal(|ui| {
                    ui.label("Color:");
                    if ui.color_edit_button_rgb(&mut rgb).changed() {
                        light.color = Vec3::from_array(rgb);
                        lc = true;
                    }
                });
                lc |= ui
                    .add(egui::Slider::new(&mut light.intensity, 0.0..=30.0).text("Intensity"))
                    .changed();
                if light.kind != LightKind::Directional {
                    lc |= ui
                        .add(egui::Slider::new(&mut light.range, 1.0..=150.0).text("Range"))
                        .changed();
                }
                if light.kind == LightKind::Spot {
                    lc |= ui
                        .add(
                            egui::Slider::new(&mut light.inner_cone_cos, 0.5..=0.99)
                                .text("Inner Cone"),
                        )
                        .changed();
                    lc |= ui
                        .add(
                            egui::Slider::new(&mut light.outer_cone_cos, 0.2..=0.98)
                                .text("Outer Cone"),
                        )
                        .changed();
                }
                lc |= ui
                    .add(
                        egui::Slider::new(&mut light.volumetric_scattering, 0.0..=1.5)
                            .text("Volumetric"),
                    )
                    .changed();
                lc |= ui
                    .checkbox(&mut light.casts_shadows, "Casts Shadows")
                    .changed();
                if lc {
                    self.scene_modified = true;
                }
            }

            if let Some(inst) = scene.instances.iter_mut().find(|i| i.entity == eid) {
                ui.separator();
                ui.label("GPU Vertex Anim & MorphTo");
                let mut ac = false;
                ui.horizontal_wrapped(|ui| {
                    ac |= ui
                        .selectable_value(&mut inst.vertex_anim.mode, VertexAnimMode::None, "None")
                        .changed();
                    ac |= ui
                        .selectable_value(&mut inst.vertex_anim.mode, VertexAnimMode::Wave, "Wave")
                        .changed();
                    ac |= ui
                        .selectable_value(
                            &mut inst.vertex_anim.mode,
                            VertexAnimMode::Tornado,
                            "Tornado",
                        )
                        .changed();
                    ac |= ui
                        .selectable_value(&mut inst.vertex_anim.mode, VertexAnimMode::Pulse, "Pulse")
                        .changed();
                    ac |= ui
                        .selectable_value(
                            &mut inst.vertex_anim.mode,
                            VertexAnimMode::FlagFlutter,
                            "Flag",
                        )
                        .changed();
                    if inst.vertex_anim.morph_base_vertex >= 0 {
                        ac |= ui
                            .selectable_value(
                                &mut inst.vertex_anim.mode,
                                VertexAnimMode::MorphTarget,
                                "MorphTo",
                            )
                            .changed();
                    }
                });
                if inst.vertex_anim.mode != VertexAnimMode::None {
                    ac |= ui
                        .add(egui::Slider::new(&mut inst.vertex_anim.speed, 0.0..=8.0).text("Speed"))
                        .changed();
                    ac |= ui
                        .add(
                            egui::Slider::new(&mut inst.vertex_anim.amplitude, 0.0..=1.5)
                                .text("Amp"),
                        )
                        .changed();
                    ac |= ui
                        .add(
                            egui::Slider::new(&mut inst.vertex_anim.frequency, 0.2..=8.0)
                                .text("Freq"),
                        )
                        .changed();
                }
                if inst.vertex_anim.morph_base_vertex >= 0 {
                    ac |= ui
                        .add(
                            egui::Slider::new(&mut inst.vertex_anim.morph_weight, 0.0..=1.0)
                                .text("MorphTo Weight"),
                        )
                        .changed();
                }
                if ac {
                    self.scene_modified = true;
                }
            }

            if let Some(splat_inst) = scene.splat_instances.iter_mut().find(|s| s.entity == eid) {
                ui.separator();
                ui.label("3D Gaussian Splat Cloud");
                let mut sc = false;
                sc |= ui.checkbox(&mut splat_inst.visible, "Visible").changed();
                sc |= ui
                    .add(
                        egui::Slider::new(&mut splat_inst.splat_scale, 0.05..=5.0)
                            .text("Splat Scale"),
                    )
                    .changed();
                sc |= ui
                    .add(
                        egui::Slider::new(&mut splat_inst.opacity_scale, 0.0..=2.0)
                            .text("Opacity"),
                    )
                    .changed();
                if sc {
                    self.scene_modified = true;
                }
            }

            if let Some(slot) = scene.transforms.slot_of(eid) {
                let slot_u32 = slot as u32;
                let mut mask = net.entity_sync_mask(slot_u32);
                let prev_mask = mask;
                ui.separator();
                ui.label("Network Replication Channels (20 Hz)");
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .selectable_label(
                            mask.contains(NetEmitMask::POS_AND_ROT),
                            "Full Pos+Rot",
                        )
                        .clicked()
                    {
                        mask = mask.with(
                            NetEmitMask::POS_AND_ROT,
                            !mask.contains(NetEmitMask::POS_AND_ROT),
                        );
                    }
                    if ui.button("All").clicked() {
                        mask = NetEmitMask::ALL;
                    }
                    if ui.button("Clear").clicked() {
                        mask = NetEmitMask::NONE;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let mut p = mask.contains(NetEmitMask::POSITION);
                    let mut r = mask.contains(NetEmitMask::ROTATION);
                    let mut s = mask.contains(NetEmitMask::SCALE);
                    let mut a = mask.contains(NetEmitMask::VERTEX_ANIM);
                    let mut sp = mask.contains(NetEmitMask::SPRITE_ANIM);
                    let mut m = mask.contains(NetEmitMask::MATERIAL);
                    if ui.checkbox(&mut p, "Pos").changed() {
                        mask = mask.with(NetEmitMask::POSITION, p);
                    }
                    if ui.checkbox(&mut r, "Rot").changed() {
                        mask = mask.with(NetEmitMask::ROTATION, r);
                    }
                    if ui.checkbox(&mut s, "Scale").changed() {
                        mask = mask.with(NetEmitMask::SCALE, s);
                    }
                    if ui.checkbox(&mut a, "Anim").changed() {
                        mask = mask.with(NetEmitMask::VERTEX_ANIM, a);
                    }
                    if ui.checkbox(&mut sp, "Sprite").changed() {
                        mask = mask.with(NetEmitMask::SPRITE_ANIM, sp);
                    }
                    if ui.checkbox(&mut m, "Material").changed() {
                        mask = mask.with(NetEmitMask::MATERIAL, m);
                    }
                });
                if mask != prev_mask {
                    net.set_entity_sync(slot_u32, mask, 20.0);
                }
            }

            if delete_selected {
                self.pending_delete_entity = Some(eid);
            }
        }

        ui.separator();
        ui.heading("Multiplayer Session");
        ui.label(format!("Dedicated server process: {signaling_status}"));
        ui.label(format!("Client transport: {}", if net.is_connected() { "Connected" } else { "Disconnected / waiting for match" }));
        ui.label(format!("Physics: {}", physics.backend_name()));
        let terminal_green = egui::Color32::from_rgb(125, 255, 95);
        ui.horizontal(|ui| {
            ui.colored_label(terminal_green, "▸ MULTIPLAYER SERVER // TERMINAL");
            if ui.button("Copy").on_hover_text("Copy all signaling output").clicked() {
                ui.ctx().copy_text(signaling_log.join("\n"));
            }
        });
        egui::Frame::none()
            .fill(egui::Color32::BLACK)
            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(45, 105, 38)))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("multiplayer_network_terminal")
                    .max_height(180.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if signaling_log.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(85, 155, 70),
                                "NO SIGNALING OUTPUT // WAITING...",
                            );
                        } else {
                            for line in signaling_log {
                                ui.label(
                                    egui::RichText::new(line)
                                        .monospace()
                                        .size(11.0)
                                        .color(terminal_green),
                                );
                            }
                        }
                    });
            });
        ui.label("WebSocket Server URL");
        ui.text_edit_singleline(&mut self.signal_url);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.use_matchmaking, false, "Direct Room");
            ui.selectable_value(&mut self.use_matchmaking, true, "Matchmaking");
        });
        if self.use_matchmaking {
            ui.horizontal(|ui| {
                ui.label("Queue");
                ui.text_edit_singleline(&mut self.matchmaking_queue);
            });
            ui.horizontal(|ui| {
                ui.label("Region");
                ui.text_edit_singleline(&mut self.matchmaking_region);
            });
            ui.add(egui::Slider::new(&mut self.matchmaking_max_players, 2..=16).text("Players per match"));
        } else {
            ui.label("Room");
            ui.text_edit_singleline(&mut self.room_name);
        }
        ui.horizontal(|ui| {
            if ui.button(if self.use_matchmaking { "Find Match" } else { "Join Room" }).clicked() {
                if self.use_matchmaking {
                    net.connect_matchmaking(
                        &self.signal_url,
                        &self.matchmaking_queue,
                        &self.matchmaking_region,
                        self.matchmaking_max_players,
                    );
                } else {
                    net.connect(&self.signal_url, &self.room_name);
                }
            }
            ui.label(format!("Peers: {}", net.connected_peers()));
        });
    }
}
