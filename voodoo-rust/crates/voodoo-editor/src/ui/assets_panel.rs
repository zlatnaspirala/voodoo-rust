use crate::assets::{AssetEntry, AssetKind, AssetRegistry};
use egui::{Color32, FontId, Pos2, Rect, RichText, Shape, Stroke, Vec2};
use std::path::Path;
use voodoo_gltf::{
    import_blocking_volumes_json, inspect_ply_summary, load_glb_bytes, load_obj_bytes,
};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssetCategoryFilter {
    #[default]
    All,
    Models,
    Textures,
    AnimBvh,
    Terrains,
    Fonts,
}

impl AssetCategoryFilter {
    pub fn matches(self, entry: &AssetEntry) -> bool {
        match self {
            Self::All => true,
            Self::Models => {
                matches!(
                    entry.kind,
                    AssetKind::ModelGlb | AssetKind::ModelObj | AssetKind::ModelPly
                ) || entry.folder().starts_with("models")
            }
            Self::Textures => {
                matches!(entry.kind, AssetKind::Texture)
                    || entry.folder().contains("texture")
            }
            Self::AnimBvh => {
                matches!(entry.kind, AssetKind::AnimBvh)
                    || entry.folder().starts_with("bvh")
            }
            Self::Terrains => {
                matches!(entry.kind, AssetKind::TerrainJson)
                    || entry.folder().starts_with("terrains")
            }
            Self::Fonts => {
                matches!(entry.kind, AssetKind::Font)
                    || entry.folder().starts_with("fonts")
            }
        }
    }
}

pub fn kind_color(kind: AssetKind) -> Color32 {
    match kind {
        AssetKind::ModelGlb => Color32::from_rgb(56, 189, 248),   // Sky Blue
        AssetKind::ModelObj => Color32::from_rgb(251, 146, 60),   // Amber Orange
        AssetKind::ModelPly => Color32::from_rgb(192, 132, 252),  // Purple
        AssetKind::TerrainJson => Color32::from_rgb(45, 212, 191), // Mint Teal
        AssetKind::Texture => Color32::from_rgb(244, 63, 94),     // Rose Pink
        AssetKind::Material => Color32::from_rgb(250, 204, 21),
        AssetKind::AnimBvh => Color32::from_rgb(34, 197, 94),     // Emerald Green
        AssetKind::Font => Color32::from_rgb(129, 140, 248),      // Indigo
        AssetKind::Other => Color32::from_rgb(148, 163, 184),     // Slate Gray
    }
}

/// Paints a crisp, handcrafted vector icon corresponding to the asset format.
pub fn paint_asset_icon(painter: &egui::Painter, rect: Rect, kind: AssetKind, _ext: &str) {
    let kcol = kind_color(kind);
    // Dark rounded background tile
    painter.rect_filled(rect, 3.0, Color32::from_rgb(20, 24, 34));
    let border_col = Color32::from_rgba_unmultiplied(kcol.r() / 2, kcol.g() / 2, kcol.b() / 2, 255);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, border_col));

    let c = rect.center();
    let sz = rect.width().min(rect.height());
    let scale = sz / 18.0;

    match kind {
        AssetKind::ModelGlb => {
            // Isometric 3D Shaded Cube
            let top = c + Vec2::new(0.0, -5.0 * scale);
            let left_mid = c + Vec2::new(-5.0 * scale, -2.0 * scale);
            let right_mid = c + Vec2::new(5.0 * scale, -2.0 * scale);
            let center = c + Vec2::new(0.0, 1.0 * scale);
            let left_bot = c + Vec2::new(-5.0 * scale, 4.0 * scale);
            let right_bot = c + Vec2::new(5.0 * scale, 4.0 * scale);
            let bottom = c + Vec2::new(0.0, 7.0 * scale);

            // Shaded faces
            painter.add(Shape::convex_polygon(
                vec![top, right_mid, center, left_mid],
                Color32::from_rgb(125, 211, 252),
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                vec![left_mid, center, bottom, left_bot],
                Color32::from_rgb(14, 165, 233),
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                vec![center, right_mid, right_bot, bottom],
                Color32::from_rgb(3, 105, 161),
                Stroke::NONE,
            ));

            // Edge wireframe strokes
            let edge_stroke = Stroke::new(1.0_f32, Color32::from_rgb(224, 242, 254));
            painter.line_segment([top, left_mid], edge_stroke);
            painter.line_segment([top, right_mid], edge_stroke);
            painter.line_segment([left_mid, center], edge_stroke);
            painter.line_segment([right_mid, center], edge_stroke);
            painter.line_segment([center, bottom], edge_stroke);
            painter.line_segment([left_bot, bottom], edge_stroke);
            painter.line_segment([right_bot, bottom], edge_stroke);
        }
        AssetKind::Material => {
            let center = rect.center();
            painter.circle_filled(center, 5.5 * scale, Color32::from_rgb(250, 204, 21));
            painter.circle_stroke(center, 7.0 * scale, Stroke::new(1.0 * scale, Color32::WHITE));
        }
        AssetKind::ModelObj => {
            // 3D Faceted Diamond / Polyhedron
            let top = c + Vec2::new(0.0, -5.5 * scale);
            let left = c + Vec2::new(-5.5 * scale, 0.0);
            let right = c + Vec2::new(5.5 * scale, 0.0);
            let bottom = c + Vec2::new(0.0, 5.5 * scale);
            let center = c + Vec2::new(0.0, 0.5 * scale);

            let amber = Color32::from_rgb(251, 146, 60);
            let amber_light = Color32::from_rgb(254, 215, 170);
            let stroke_outer = Stroke::new(1.2 * scale, amber);
            let stroke_inner = Stroke::new(1.0 * scale, amber_light);

            painter.line_segment([top, left], stroke_outer);
            painter.line_segment([top, right], stroke_outer);
            painter.line_segment([left, bottom], stroke_outer);
            painter.line_segment([right, bottom], stroke_outer);

            painter.line_segment([top, center], stroke_inner);
            painter.line_segment([left, center], stroke_inner);
            painter.line_segment([right, center], stroke_inner);
            painter.line_segment([bottom, center], stroke_inner);

            painter.circle_filled(top, 1.4 * scale, amber_light);
            painter.circle_filled(left, 1.4 * scale, amber_light);
            painter.circle_filled(right, 1.4 * scale, amber_light);
            painter.circle_filled(bottom, 1.4 * scale, amber_light);
            painter.circle_filled(center, 1.6 * scale, Color32::WHITE);
        }
        AssetKind::ModelPly => {
            // Point Cloud Constellation
            let p1 = c + Vec2::new(-4.0 * scale, -3.5 * scale);
            let p2 = c + Vec2::new(1.0 * scale, -5.0 * scale);
            let p3 = c + Vec2::new(4.5 * scale, -2.0 * scale);
            let p4 = c + Vec2::new(-2.5 * scale, 2.0 * scale);
            let p5 = c + Vec2::new(3.5 * scale, 3.5 * scale);
            let p6 = c + Vec2::new(-4.5 * scale, 5.0 * scale);
            let p7 = c + Vec2::new(0.5 * scale, 5.5 * scale);

            let faint = Stroke::new(0.8 * scale, Color32::from_rgb(147, 51, 234));
            painter.line_segment([p1, p2], faint);
            painter.line_segment([p2, p3], faint);
            painter.line_segment([p1, p4], faint);
            painter.line_segment([p4, p5], faint);
            painter.line_segment([p4, p6], faint);
            painter.line_segment([p5, p7], faint);

            let purple = Color32::from_rgb(216, 180, 254);
            painter.circle_filled(p1, 1.3 * scale, purple);
            painter.circle_filled(p2, 1.5 * scale, Color32::WHITE);
            painter.circle_filled(p3, 1.3 * scale, purple);
            painter.circle_filled(p4, 1.6 * scale, Color32::WHITE);
            painter.circle_filled(p5, 1.4 * scale, purple);
            painter.circle_filled(p6, 1.2 * scale, purple);
            painter.circle_filled(p7, 1.4 * scale, purple);
        }
        AssetKind::Texture => {
            // Picture Frame with Mountain Peaks and Sun
            let inner = rect.shrink(3.0 * scale);
            painter.rect_filled(inner, 1.5, Color32::from_rgb(38, 20, 28));
            painter.rect_stroke(inner, 1.5, Stroke::new(1.0_f32, Color32::from_rgb(225, 75, 110)));

            let sun = Pos2::new(inner.max.x - 3.2 * scale, inner.min.y + 3.2 * scale);
            painter.circle_filled(sun, 1.5 * scale, Color32::from_rgb(254, 215, 170));

            let m1 = Pos2::new(inner.min.x + 1.0 * scale, inner.max.y - 1.0 * scale);
            let m2 = Pos2::new(inner.min.x + 4.5 * scale, inner.min.y + 4.5 * scale);
            let m3 = Pos2::new(inner.min.x + 8.0 * scale, inner.max.y - 1.0 * scale);
            let m4 = Pos2::new(inner.min.x + 6.0 * scale, inner.max.y - 1.0 * scale);
            let m5 = Pos2::new(inner.min.x + 9.0 * scale, inner.min.y + 6.0 * scale);
            let m6 = Pos2::new(inner.max.x - 1.0 * scale, inner.max.y - 1.0 * scale);

            let m_stroke1 = Stroke::new(1.2 * scale, Color32::from_rgb(251, 113, 133));
            let m_stroke2 = Stroke::new(1.0 * scale, Color32::from_rgb(244, 63, 94));
            painter.line_segment([m1, m2], m_stroke1);
            painter.line_segment([m2, m3], m_stroke1);
            painter.line_segment([m4, m5], m_stroke2);
            painter.line_segment([m5, m6], m_stroke2);
        }
        AssetKind::AnimBvh => {
            // Motion Skeleton Runner / Stick Figure
            let head = c + Vec2::new(0.0, -4.8 * scale);
            let neck = c + Vec2::new(0.0, -3.0 * scale);
            let pelvis = c + Vec2::new(0.0, 1.2 * scale);

            painter.circle_filled(head, 1.8 * scale, Color32::from_rgb(187, 247, 208));

            let bone_stroke = Stroke::new(1.4 * scale, Color32::from_rgb(34, 197, 94));
            let limb_stroke = Stroke::new(1.2 * scale, Color32::from_rgb(74, 222, 128));

            painter.line_segment([neck, pelvis], bone_stroke);

            let hand_l = c + Vec2::new(-4.2 * scale, -3.8 * scale);
            let hand_r = c + Vec2::new(4.2 * scale, -0.8 * scale);
            painter.line_segment([neck, hand_l], limb_stroke);
            painter.line_segment([neck, hand_r], limb_stroke);

            let foot_l = c + Vec2::new(-3.5 * scale, 5.8 * scale);
            let foot_r = c + Vec2::new(3.5 * scale, 4.8 * scale);
            painter.line_segment([pelvis, foot_l], bone_stroke);
            painter.line_segment([pelvis, foot_r], bone_stroke);

            painter.circle_filled(hand_l, 1.0 * scale, Color32::WHITE);
            painter.circle_filled(hand_r, 1.0 * scale, Color32::WHITE);
        }
        AssetKind::TerrainJson => {
            // Contour Elevation Lines / Topographic Peaks
            let l1_a = c + Vec2::new(-5.0 * scale, 4.5 * scale);
            let l1_b = c + Vec2::new(-0.8 * scale, 3.0 * scale);
            let l1_c = c + Vec2::new(5.0 * scale, 4.5 * scale);

            let l2_a = c + Vec2::new(-4.0 * scale, 0.5 * scale);
            let l2_b = c + Vec2::new(0.5 * scale, -1.0 * scale);
            let l2_c = c + Vec2::new(4.0 * scale, 0.5 * scale);

            let l3_a = c + Vec2::new(-2.5 * scale, -3.5 * scale);
            let l3_b = c + Vec2::new(0.0, -4.5 * scale);
            let l3_c = c + Vec2::new(2.5 * scale, -3.5 * scale);

            painter.line_segment([l1_a, l1_b], Stroke::new(1.1 * scale, Color32::from_rgb(13, 148, 136)));
            painter.line_segment([l1_b, l1_c], Stroke::new(1.1 * scale, Color32::from_rgb(13, 148, 136)));

            painter.line_segment([l2_a, l2_b], Stroke::new(1.3 * scale, Color32::from_rgb(20, 184, 166)));
            painter.line_segment([l2_b, l2_c], Stroke::new(1.3 * scale, Color32::from_rgb(20, 184, 166)));

            painter.line_segment([l3_a, l3_b], Stroke::new(1.4 * scale, Color32::from_rgb(45, 212, 191)));
            painter.line_segment([l3_b, l3_c], Stroke::new(1.4 * scale, Color32::from_rgb(45, 212, 191)));

            painter.circle_filled(c + Vec2::new(0.0, -4.5 * scale), 1.2 * scale, Color32::WHITE);
        }
        AssetKind::Font => {
            // Typography Letter "A"
            let apex = c + Vec2::new(0.0, -5.5 * scale);
            let bot_l = c + Vec2::new(-4.0 * scale, 5.5 * scale);
            let bot_r = c + Vec2::new(4.0 * scale, 5.5 * scale);
            let bar_l = c + Vec2::new(-2.2 * scale, 1.2 * scale);
            let bar_r = c + Vec2::new(2.2 * scale, 1.2 * scale);

            let font_stroke = Stroke::new(1.5 * scale, Color32::from_rgb(129, 140, 248));
            painter.line_segment([apex, bot_l], font_stroke);
            painter.line_segment([apex, bot_r], font_stroke);
            painter.line_segment([bar_l, bar_r], Stroke::new(1.2 * scale, Color32::from_rgb(199, 210, 254)));
            painter.circle_filled(apex, 1.0 * scale, Color32::WHITE);
        }
        AssetKind::Other => {
            // Document Page
            let doc = rect.shrink(3.0 * scale);
            painter.rect_filled(doc, 1.5, Color32::from_rgb(30, 35, 45));
            painter.rect_stroke(doc, 1.5, Stroke::new(1.0_f32, Color32::from_rgb(148, 163, 184)));

            let line1 = [doc.min + Vec2::new(2.5 * scale, 3.5 * scale), doc.min + Vec2::new(7.5 * scale, 3.5 * scale)];
            let line2 = [doc.min + Vec2::new(2.5 * scale, 6.0 * scale), doc.min + Vec2::new(6.0 * scale, 6.0 * scale)];
            painter.line_segment(line1, Stroke::new(1.0 * scale, Color32::from_rgb(148, 163, 184)));
            painter.line_segment(line2, Stroke::new(1.0 * scale, Color32::from_rgb(148, 163, 184)));
        }
    }
}

#[derive(Default)]
pub struct AssetsPanelState {
    pub filter: String,
    pub selected_rel_path: Option<String>,
    pub category: AssetCategoryFilter,
    pub subfolder_filter: String,
    cached: Option<CachedAssetPreview>,
}

impl AssetsPanelState {
    pub fn invalidate_cache(&mut self) {
        self.cached = None;
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, assets: &mut AssetRegistry) -> AssetsPanelAction {
        let mut action = AssetsPanelAction::None;

        // Top Header
        ui.horizontal(|ui| {
            ui.heading("Assets Browser");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Import PBR folder").on_hover_text("Detect maps in the current subfolder and save reusable .material assets").clicked() {
                    let folder = self.subfolder_filter.trim().trim_matches('/').to_string();
                    let documents = crate::assets::detect_pbr_texture_sets(&assets.entries, &folder);
                    if let Some(root) = assets.root_dir.as_ref() {
                        let dir = root.join("materials");
                        let result = std::fs::create_dir_all(&dir).and_then(|_| {
                            for doc in &documents {
                                let safe_name: String = doc.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
                                let path = dir.join(format!("{safe_name}.material"));
                                let bytes = serde_json::to_vec_pretty(doc).map_err(std::io::Error::other)?;
                                std::fs::write(path, bytes)?;
                            }
                            Ok(())
                        });
                        if let Err(error) = result {
                            log::warn!("PBR texture folder import failed: {error}");
                        } else {
                            assets.rescan();
                        }
                    }
                }
                if ui.small_button("Rescan").clicked() {
                    assets.rescan();
                    self.cached = None;
                }
                ui.label(format!("{} total assets", assets.entries.len()));
            });
        });

        // Category Filter Chips
        let total_all = assets.entries.len();
        let count_models = assets
            .entries
            .iter()
            .filter(|e| AssetCategoryFilter::Models.matches(e))
            .count();
        let count_textures = assets
            .entries
            .iter()
            .filter(|e| AssetCategoryFilter::Textures.matches(e))
            .count();
        let count_bvh = assets
            .entries
            .iter()
            .filter(|e| AssetCategoryFilter::AnimBvh.matches(e))
            .count();
        let count_terrains = assets
            .entries
            .iter()
            .filter(|e| AssetCategoryFilter::Terrains.matches(e))
            .count();
        let count_fonts = assets
            .entries
            .iter()
            .filter(|e| AssetCategoryFilter::Fonts.matches(e))
            .count();

        let categories = [
            (AssetCategoryFilter::All, "All", total_all, Color32::from_rgb(180, 195, 215)),
            (AssetCategoryFilter::Models, "Models", count_models, Color32::from_rgb(56, 189, 248)),
            (AssetCategoryFilter::Textures, "Textures", count_textures, Color32::from_rgb(244, 63, 94)),
            (AssetCategoryFilter::AnimBvh, "BVH / Mocap", count_bvh, Color32::from_rgb(34, 197, 94)),
            (AssetCategoryFilter::Terrains, "Terrains", count_terrains, Color32::from_rgb(45, 212, 191)),
            (AssetCategoryFilter::Fonts, "Fonts", count_fonts, Color32::from_rgb(129, 140, 248)),
        ];

        ui.horizontal_wrapped(|ui| {
            for (cat, label, count, col) in categories {
                let is_active = self.category == cat;
                let btn_text = format!("{label} ({count})");
                let btn = if is_active {
                    egui::Button::new(RichText::new(btn_text).color(Color32::WHITE).strong())
                        .fill(Color32::from_rgba_unmultiplied(col.r() / 3, col.g() / 3, col.b() / 3, 255))
                        .stroke(Stroke::new(1.5_f32, col))
                } else {
                    egui::Button::new(RichText::new(btn_text).color(col))
                        .fill(Color32::from_rgb(24, 28, 38))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(45, 52, 68)))
                };
                if ui.add(btn).clicked() && self.category != cat {
                    self.category = cat;
                    self.subfolder_filter.clear();
                }
            }
        });

        // Folder Combobox and Search Filter
        let mut unique_folders: Vec<String> = Vec::new();
        for entry in &assets.entries {
            if self.category.matches(entry) {
                let f = entry.folder();
                if !f.is_empty() && !unique_folders.contains(&f.to_string()) {
                    unique_folders.push(f.to_string());
                }
            }
        }
        unique_folders.sort();

        ui.horizontal(|ui| {
            ui.label("Folder:");
            let display_folder = if self.subfolder_filter.is_empty() {
                "All Subfolders".to_string()
            } else {
                format!("📁 {}/", self.subfolder_filter)
            };
            egui::ComboBox::from_id_salt("assets_subfolder_cb")
                .selected_text(display_folder)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(self.subfolder_filter.is_empty(), "All Subfolders").clicked() {
                        self.subfolder_filter.clear();
                    }
                    for folder in &unique_folders {
                        let is_sel = self.subfolder_filter == *folder;
                        if ui.selectable_label(is_sel, format!("📁 {folder}/")).clicked() {
                            self.subfolder_filter = folder.clone();
                        }
                    }
                });

            if !self.subfolder_filter.is_empty() && ui.small_button("Clear").clicked() {
                self.subfolder_filter.clear();
            }

            ui.separator();
            ui.label("Search:");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("glb, zombie, mutant...")
                    .desired_width(120.0),
            );
            if !self.filter.is_empty() && ui.small_button("×").clicked() {
                self.filter.clear();
            }
        });

        ui.separator();

        // Filter and collect entries
        let needle = self.filter.trim().to_ascii_lowercase();
        let matching_entries: Vec<&AssetEntry> = assets
            .entries
            .iter()
            .filter(|e| {
                if !self.category.matches(e) {
                    return false;
                }
                if !self.subfolder_filter.is_empty() {
                    let folder = e.folder();
                    if folder != self.subfolder_filter
                        && !folder.starts_with(&format!("{}/", self.subfolder_filter))
                    {
                        return false;
                    }
                }
                if !needle.is_empty() {
                    let rel_lower = e.rel_path.to_ascii_lowercase();
                    let name_lower = e.file_name().to_ascii_lowercase();
                    let ext_lower = e.extension();
                    if !rel_lower.contains(&needle)
                        && !name_lower.contains(&needle)
                        && !ext_lower.contains(&needle)
                    {
                        return false;
                    }
                }
                true
            })
            .collect();

        // Default selection if none selected
        if self.selected_rel_path.is_none() {
            if let Some(first) = matching_entries.first() {
                self.selected_rel_path = Some(first.rel_path.clone());
            }
        }

        ui.horizontal(|ui| {
            ui.small(format!(
                "Showing {} of {} assets",
                matching_entries.len(),
                assets.entries.len()
            ));
            if (!self.subfolder_filter.is_empty() || !self.filter.is_empty() || self.category != AssetCategoryFilter::All)
                && ui.small_button("Reset Filters").clicked()
            {
                self.category = AssetCategoryFilter::All;
                self.subfolder_filter.clear();
                self.filter.clear();
            }
        });

        // Scrollable List with Vector Icons and Badges
        egui::ScrollArea::vertical()
            .id_salt("assets_list_scroll")
            .max_height(160.0)
            .show(ui, |ui| {
                for entry in &matching_entries {
                    let is_selected =
                        self.selected_rel_path.as_deref() == Some(entry.rel_path.as_str());
                    let row_height = 24.0;
                    let (row_rect, row_resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), row_height),
                        egui::Sense::click(),
                    );

                    if row_resp.clicked() && !is_selected {
                        self.selected_rel_path = Some(entry.rel_path.clone());
                        self.cached = None;
                    }

                    let is_hovered = row_resp.hovered();

                    // Row background
                    if is_selected {
                        ui.painter().rect_filled(
                            row_rect,
                            3.0,
                            Color32::from_rgb(33, 62, 102),
                        );
                        ui.painter().rect_stroke(
                            row_rect,
                            3.0,
                            Stroke::new(1.0_f32, Color32::from_rgb(60, 130, 230)),
                        );
                    } else if is_hovered {
                        ui.painter().rect_filled(
                            row_rect,
                            3.0,
                            Color32::from_rgb(30, 36, 48),
                        );
                    }

                    // 1. Icon (18x18)
                    let icon_rect = Rect::from_min_size(
                        Pos2::new(row_rect.min.x + 4.0, row_rect.min.y + 3.0),
                        Vec2::new(18.0, 18.0),
                    );
                    let ext = entry.extension();
                    paint_asset_icon(ui.painter(), icon_rect, entry.kind, &ext);

                    // 2. Format Badge (e.g. GLB, PNG, BVH)
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(row_rect.min.x + 26.0, row_rect.min.y + 4.0),
                        Vec2::new(32.0, 16.0),
                    );
                    let kcol = kind_color(entry.kind);
                    let badge_bg = Color32::from_rgba_unmultiplied(
                        kcol.r() / 5,
                        kcol.g() / 5,
                        kcol.b() / 5,
                        255,
                    );
                    ui.painter().rect_filled(badge_rect, 2.0, badge_bg);
                    ui.painter().rect_stroke(
                        badge_rect,
                        2.0,
                        Stroke::new(1.0_f32, kcol.linear_multiply(0.7)),
                    );
                    ui.painter().text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        entry.kind.label(),
                        FontId::monospace(9.0),
                        kcol,
                    );

                    // 3. Filename & Folder tag
                    let name = entry.file_name();
                    let folder = entry.folder();
                    let text_pos = Pos2::new(row_rect.min.x + 64.0, row_rect.center().y);
                    let text_color = if is_selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(220, 225, 235)
                    };

                    let label_text = if folder.is_empty() {
                        name.to_string()
                    } else {
                        format!("{name}  [{folder}]")
                    };

                    // Size text right-aligned
                    let size_kb = entry.byte_len as f32 / 1024.0;
                    let size_text = if size_kb > 1024.0 {
                        format!("{:.1} MB", size_kb / 1024.0)
                    } else {
                        format!("{size_kb:.1} KB")
                    };
                    let right_x = row_rect.max.x - 6.0;
                    ui.painter().text(
                        Pos2::new(right_x, row_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        size_text,
                        FontId::monospace(10.0),
                        Color32::from_rgb(130, 140, 160),
                    );

                    // Truncated display text
                    let max_chars = (((right_x - (row_rect.min.x + 68.0) - 50.0).max(10.0))
                        / 7.0) as usize;
                    let display_label = if label_text.len() > max_chars && max_chars > 3 {
                        format!("{}...", &label_text[..max_chars - 3])
                    } else {
                        label_text
                    };
                    ui.painter().text(
                        text_pos,
                        egui::Align2::LEFT_CENTER,
                        display_label,
                        FontId::proportional(12.0),
                        text_color,
                    );

                    // Tooltip on hover
                    row_resp.on_hover_ui(|ui| {
                        ui.horizontal(|ui| {
                            let (tip_icon_rect, _) = ui.allocate_exact_size(
                                Vec2::new(22.0, 22.0),
                                egui::Sense::hover(),
                            );
                            paint_asset_icon(ui.painter(), tip_icon_rect, entry.kind, &ext);
                            ui.vertical(|ui| {
                                ui.strong(&entry.rel_path);
                                ui.small(format!(
                                    "Format: {} | Size: {} bytes ({:.2} KB)",
                                    entry.kind.label(),
                                    entry.byte_len,
                                    entry.byte_len as f32 / 1024.0
                                ));
                                if !entry.folder().is_empty() {
                                    ui.small(format!("Folder: assets/{}/", entry.folder()));
                                }
                            });
                        });
                    });
                }
            });

        ui.separator();

        // Selected Asset Preview Card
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
                    .fill(Color32::from_rgb(26, 30, 40))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(60, 72, 95)))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (preview_icon_rect, _) = ui.allocate_exact_size(
                                Vec2::new(24.0, 24.0),
                                egui::Sense::hover(),
                            );
                            let ext = Path::new(&preview.rel_path)
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|s| s.to_ascii_lowercase())
                                .unwrap_or_default();
                            paint_asset_icon(ui.painter(), preview_icon_rect, preview.kind, &ext);

                            let kind_col = kind_color(preview.kind);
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
                        let can_node = matches!(
                            preview.kind,
                            AssetKind::ModelGlb
                                | AssetKind::ModelObj
                                | AssetKind::ModelPly
                                | AssetKind::TerrainJson
                                | AssetKind::AnimBvh
                                | AssetKind::Texture
                        );

                        if can_spawn || can_node {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                if can_spawn && ui.button("Spawn in Scene").clicked() {
                                    action = AssetsPanelAction::SpawnAsset(preview.rel_path.clone());
                                }
                                if can_node && ui.button("+ Asset Node").clicked() {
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
            ui.label("No assets found matching current filters.");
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
        AssetKind::ModelPly => match inspect_ply_summary(&bytes) {
            Ok(summary) => {
                let mut attrs = Vec::new();
                if summary.is_gaussian_splat {
                    attrs.push("3DGS SH/Scale/Rot/Opacity");
                }
                if summary.has_normals {
                    attrs.push("Normals");
                }
                if summary.has_uvs {
                    attrs.push("UVs");
                }
                if summary.has_colors {
                    attrs.push("Color");
                }
                let attr_str = if attrs.is_empty() {
                    "XYZ only".to_string()
                } else {
                    attrs.join(", ")
                };
                CachedAssetPreview {
                    rel_path: rel_path.to_string(),
                    kind: entry_kind,
                    byte_len,
                    summary_lines: vec![
                        format!("{} ({})", summary.kind.label(), summary.format.label()),
                        format!(
                            "Vertices/Splats: {} | Faces: {} | Props: {}",
                            summary.vertex_count,
                            summary.face_count,
                            summary.property_names.len()
                        ),
                        format!("Attributes: {attr_str}"),
                    ],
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
                error: Some(format!("PLY decode error: {e}")),
            },
        },
        AssetKind::Texture => {
            let ext = Path::new(rel_path)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("image")
                .to_ascii_uppercase();
            CachedAssetPreview {
                rel_path: rel_path.to_string(),
                kind: entry_kind,
                byte_len,
                summary_lines: vec![
                    format!("{ext} Image Texture Asset"),
                    "Suitable for material diffuse, normal, or specular mapping".into(),
                ],
                materials: Vec::new(),
                error: None,
            }
        }
        AssetKind::Material => CachedAssetPreview {
            rel_path: rel_path.to_string(), kind: entry_kind, byte_len,
            summary_lines: vec!["Reusable PBR material texture set".into(), "glTF metallic-roughness channel convention".into()],
            materials: Vec::new(), error: None,
        },
        AssetKind::AnimBvh => {
            let mut summary_lines = vec!["Motion Capture Skeletal Animation (BVH)".to_string()];
            if let Ok(txt) = std::str::from_utf8(&bytes) {
                let mut joints = 0;
                let mut root_name = String::new();
                let mut frame_count = None;
                let mut frame_time = None;
                for line in txt.lines().take(400) {
                    let trimmed = line.trim();
                    if trimmed.starts_with("ROOT") {
                        root_name = trimmed.strip_prefix("ROOT").unwrap_or("").trim().to_string();
                        joints += 1;
                    } else if trimmed.starts_with("JOINT") {
                        joints += 1;
                    } else if trimmed.starts_with("Frames:") {
                        frame_count = trimmed.split(':').nth(1).and_then(|s| s.trim().parse::<usize>().ok());
                    } else if trimmed.starts_with("Frame Time:") {
                        frame_time = trimmed.split(':').nth(1).and_then(|s| s.trim().parse::<f32>().ok());
                    }
                }
                if let (Some(frames), Some(ft)) = (frame_count, frame_time) {
                    let fps = if ft > 0.0 { 1.0 / ft } else { 0.0 };
                    let duration = frames as f32 * ft;
                    summary_lines.push(format!("Frames: {frames} | FPS: {fps:.1} | Duration: {duration:.2}s"));
                }
                if joints > 0 {
                    let root_info = if !root_name.is_empty() {
                        format!(" (Root: '{root_name}')")
                    } else {
                        String::new()
                    };
                    summary_lines.push(format!("Hierarchy Joints: {joints}{root_info}"));
                }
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
        AssetKind::Font => CachedAssetPreview {
            rel_path: rel_path.to_string(),
            kind: entry_kind,
            byte_len,
            summary_lines: vec![
                "Vector Typography Font (TTF/OTF)".to_string(),
                "Ready for UI typography and 3D mesh extrusion".to_string(),
            ],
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
