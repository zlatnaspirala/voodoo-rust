use crate::assets::{AssetKind, AssetRegistry};
use egui::{Color32, RichText, Stroke};
use voodoo_gltf::{import_blocking_volumes_json, load_glb_bytes, load_obj_bytes};

#[derive(Debug, Clone)]
pub enum AssetsPanelAction {
    None,
    SpawnAsset(String),
    AddScriptNode(String, AssetKind),
}

#[derive(Debug, Clone)]
struct CachedAssetPreview {
    rel_path: String,
    kind: AssetKind,
    byte_len: usize,
    summary_lines: Vec<String>,
    materials: Vec<(String, [f32; 4], f32, f32)>,
    error: Option<String>,
}

#[derive(Default)]
pub struct AssetsPanelState {
    pub filter: String,
    pub selected_rel_path: Option<String>,
    cached: Option<CachedAssetPreview>,
}

impl AssetsPanelState {
    pub fn invalidate_cache(&mut self) {
        self.cached = None;
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, assets: &mut AssetRegistry) -> AssetsPanelAction {
        let mut action = AssetsPanelAction::None;

        ui.horizontal(|ui| {
            ui.heading("Assets Preview");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Rescan").clicked() {
                    assets.rescan();
                    self.cached = None;
                }
                ui.label(format!("{} files", assets.entries.len()));
            });
        });

        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("glb, json, name...")
                    .desired_width(f32::INFINITY),
            );
        });
        ui.separator();

        if self.selected_rel_path.is_none() {
            if let Some(first) = assets.entries.first() {
                self.selected_rel_path = Some(first.rel_path.clone());
            }
        }

        let needle = self.filter.trim().to_ascii_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("assets_list_scroll")
            .max_height(130.0)
            .show(ui, |ui| {
                for entry in &assets.entries {
                    if !needle.is_empty() && !entry.rel_path.to_ascii_lowercase().contains(&needle)
                    {
                        continue;
                    }
                    let is_selected =
                        self.selected_rel_path.as_deref() == Some(entry.rel_path.as_str());
                    let badge = entry.kind.label();
                    let size_kb = entry.byte_len as f32 / 1024.0;
                    let label = format!("[{badge}] {} ({size_kb:.1} KB)", entry.rel_path);
                    if ui.selectable_label(is_selected, label).clicked() {
                        if !is_selected {
                            self.selected_rel_path = Some(entry.rel_path.clone());
                            self.cached = None;
                        }
                    }
                }
            });

        ui.separator();

        if let Some(selected_path) = self.selected_rel_path.clone() {
            let needs_refresh = self
                .cached
                .as_ref()
                .map(|c| c.rel_path != selected_path)
                .unwrap_or(true);
            if needs_refresh {
                self.cached = Some(build_preview(assets, &selected_path));
            }

            if let Some(preview) = &self.cached {
                egui::Frame::group(ui.style())
                    .fill(Color32::from_rgb(28, 32, 42))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(66, 78, 102)))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let kind_col = match preview.kind {
                                AssetKind::ModelGlb => Color32::from_rgb(105, 195, 255),
                                AssetKind::ModelObj => Color32::from_rgb(245, 195, 95),
                                AssetKind::ModelPly => Color32::from_rgb(215, 150, 255),
                                AssetKind::TerrainJson => Color32::from_rgb(120, 225, 145),
                                AssetKind::Texture => Color32::from_rgb(245, 140, 175),
                                AssetKind::Other => Color32::from_rgb(200, 200, 210),
                            };
                            ui.colored_label(
                                kind_col,
                                RichText::new(format!("[{}]", preview.kind.label())).strong(),
                            );
                            ui.strong(&preview.rel_path);
                        });
                        ui.small(format!(
                            "Size: {} bytes ({:.2} KB)",
                            preview.byte_len,
                            preview.byte_len as f32 / 1024.0
                        ));

                        if let Some(err) = &preview.error {
                            ui.colored_label(Color32::from_rgb(240, 95, 95), err);
                        } else {
                            for line in &preview.summary_lines {
                                ui.label(line);
                            }
                            if !preview.materials.is_empty() {
                                ui.separator();
                                ui.small("Materials:");
                                for (name, rgba, met, rough) in preview.materials.iter().take(4) {
                                    ui.horizontal(|ui| {
                                        let col = Color32::from_rgba_unmultiplied(
                                            (rgba[0].clamp(0.0, 1.0) * 255.0) as u8,
                                            (rgba[1].clamp(0.0, 1.0) * 255.0) as u8,
                                            (rgba[2].clamp(0.0, 1.0) * 255.0) as u8,
                                            255,
                                        );
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(12.0, 12.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(rect, 2.0, col);
                                        ui.small(format!("{name} (M:{met:.2} R:{rough:.2})"));
                                    });
                                }
                            }
                        }

                        let can_spawn = matches!(
                            preview.kind,
                            AssetKind::ModelGlb | AssetKind::ModelObj | AssetKind::TerrainJson
                        );
                        if can_spawn {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Spawn in Scene").clicked() {
                                    action = AssetsPanelAction::SpawnAsset(preview.rel_path.clone());
                                }
                                if ui.button("+ Asset Node").clicked() {
                                    action = AssetsPanelAction::AddScriptNode(
                                        preview.rel_path.clone(),
                                        preview.kind,
                                    );
                                }
                            });
                        }
                    });
            }
        } else {
            ui.label("No assets found in assets/");
        }

        action
    }
}

fn build_preview(assets: &AssetRegistry, rel_path: &str) -> CachedAssetPreview {
    let entry_kind = assets
        .entries
        .iter()
        .find(|e| e.rel_path == rel_path)
        .map(|e| e.kind)
        .unwrap_or(AssetKind::Other);

    let Some(bytes) = assets.read_bytes(rel_path) else {
        return CachedAssetPreview {
            rel_path: rel_path.to_string(),
            kind: entry_kind,
            byte_len: 0,
            summary_lines: Vec::new(),
            materials: Vec::new(),
            error: Some(format!("Unable to read assets/{rel_path}")),
        };
    };

    let byte_len = bytes.len();
    match entry_kind {
        AssetKind::ModelGlb => match load_glb_bytes(&bytes) {
            Ok(imported) => {
                let total_verts: usize = imported
                    .meshes
                    .iter()
                    .map(|m| m.geometry.vertices.len())
                    .sum();
                let total_tris: usize = imported
                    .meshes
                    .iter()
                    .map(|m| m.geometry.lod_indices[0].len() / 3)
                    .sum();
                let summary_lines = vec![
                    format!(
                        "Meshes: {} | Nodes: {} | Verts: {} | Tris: {}",
                        imported.meshes.len(),
                        imported.nodes.len(),
                        total_verts,
                        total_tris
                    ),
                    format!(
                        "Animations: {} | Lights: {}",
                        imported.animations.len(),
                        imported.lights.len()
                    ),
                ];
                let materials = imported
                    .materials
                    .iter()
                    .map(|m| (m.name.clone(), m.base_color, m.metallic, m.roughness))
                    .collect();
                CachedAssetPreview {
                    rel_path: rel_path.to_string(),
                    kind: entry_kind,
                    byte_len,
                    summary_lines,
                    materials,
                    error: None,
                }
            }
            Err(e) => CachedAssetPreview {
                rel_path: rel_path.to_string(),
                kind: entry_kind,
                byte_len,
                summary_lines: Vec::new(),
                materials: Vec::new(),
                error: Some(format!("GLB decode error: {e}")),
            },
        },
        AssetKind::TerrainJson => match std::str::from_utf8(&bytes) {
            Ok(txt) => match import_blocking_volumes_json(txt) {
                Ok(doc) => {
                    let mut summary_lines = vec![format!(
                        "Terrains: {} | Blocking Volumes: {}",
                        doc.terrains.len(),
                        doc.volumes.len()
                    )];
                    for t in doc.terrains.iter().take(3) {
                        summary_lines.push(format!(
                            "Terrain '{}' ({}x{}m, {}x{} grid)",
                            t.name, t.width, t.depth, t.segments_x, t.segments_z
                        ));
                    }
                    CachedAssetPreview {
                        rel_path: rel_path.to_string(),
                        kind: entry_kind,
                        byte_len,
                        summary_lines,
                        materials: Vec::new(),
                        error: None,
                    }
                }
                Err(e) => CachedAssetPreview {
                    rel_path: rel_path.to_string(),
                    kind: entry_kind,
                    byte_len,
                    summary_lines: Vec::new(),
                    materials: Vec::new(),
                    error: Some(format!("Terrain JSON parse error: {e}")),
                },
            },
            Err(_) => CachedAssetPreview {
                rel_path: rel_path.to_string(),
                kind: entry_kind,
                byte_len,
                summary_lines: Vec::new(),
                materials: Vec::new(),
                error: Some("Invalid UTF-8 text".into()),
            },
        },
        AssetKind::ModelObj => match load_obj_bytes(&bytes) {
            Ok(imported) => {
                let total_verts: usize = imported
                    .meshes
                    .iter()
                    .map(|m| m.geometry.vertices.len())
                    .sum();
                let total_tris: usize = imported
                    .meshes
                    .iter()
                    .map(|m| m.geometry.lod_indices[0].len() / 3)
                    .sum();
                CachedAssetPreview {
                    rel_path: rel_path.to_string(),
                    kind: entry_kind,
                    byte_len,
                    summary_lines: vec![format!(
                        "OBJ Meshes: {} | Verts: {} | Tris: {}",
                        imported.meshes.len(),
                        total_verts,
                        total_tris
                    )],
                    materials: Vec::new(),
                    error: None,
                }
            }
            Err(e) => CachedAssetPreview {
                rel_path: rel_path.to_string(),
                kind: entry_kind,
                byte_len,
                summary_lines: Vec::new(),
                materials: Vec::new(),
                error: Some(format!("OBJ decode error: {e}")),
            },
        },
        AssetKind::ModelPly => CachedAssetPreview {
            rel_path: rel_path.to_string(),
            kind: entry_kind,
            byte_len,
            summary_lines: vec!["Stanford PLY mesh/point-cloud asset".into()],
            materials: Vec::new(),
            error: None,
        },
        AssetKind::Texture => CachedAssetPreview {
            rel_path: rel_path.to_string(),
            kind: entry_kind,
            byte_len,
            summary_lines: vec!["Texture image asset (PNG/JPG/WebP)".into()],
            materials: Vec::new(),
            error: None,
        },
        AssetKind::Other => CachedAssetPreview {
            rel_path: rel_path.to_string(),
            kind: entry_kind,
            byte_len,
            summary_lines: vec!["Generic asset file".into()],
            materials: Vec::new(),
            error: None,
        },
    }
}
