use crate::assets::{AssetEntry, AssetKind, AssetRegistry, PbrMaterialDocument};
use crate::project::SavedCinematicPath;
use egui::{Color32, FontId, Pos2, Rect, RichText, Shape, Stroke, Vec2};
use std::collections::HashMap;
use std::path::Path;
#[cfg(not(target_os = "emscripten"))]
use std::process::Command;
use voodoo_gltf::{
    import_blocking_volumes_json, inspect_ply_summary, load_glb_bytes, load_obj_bytes,
};

#[derive(Debug, Clone)]
pub enum AssetsPanelAction {
    None,
    SpawnAsset(String),
    AddScriptNode(String, AssetKind),
    SelectCinematicPath(u64),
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

fn edit_video_material_settings(
    ui: &mut egui::Ui,
    assets: &mut AssetRegistry,
    rel_path: &str,
) -> Option<String> {
    let bytes = assets.read_bytes(rel_path)?;
    let mut document: PbrMaterialDocument = serde_json::from_slice(&bytes).ok()?;
    ui.separator();
    ui.strong("Video Material");
    if document.video.is_none() {
        if ui.button("Enable Video Source").clicked() {
            document.video = Some(voodoo_gltf::VideoMaterialAsset::default());
            return Some(match assets.save_material_document(rel_path, &document) {
                Ok(()) => "Enabled video material settings".into(),
                Err(error) => error,
            });
        }
        return None;
    }

    let video = document.video.as_mut()?;
    let mut source_kind = match video.source.as_ref() {
        Some(voodoo_gltf::VideoMaterialSource::File { .. }) => 1,
        Some(voodoo_gltf::VideoMaterialSource::Webcam { .. }) => 2,
        Some(voodoo_gltf::VideoMaterialSource::CameraRenderTarget { .. }) => 3,
        None => 0,
    };
    egui::ComboBox::from_id_salt(("video_material_source", rel_path))
        .selected_text(match source_kind {
            1 => "Video File",
            2 => "Webcam",
            3 => "Camera Render Target",
            _ => "No Source",
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut source_kind, 0, "No Source");
            ui.selectable_value(&mut source_kind, 1, "Video File");
            ui.selectable_value(&mut source_kind, 2, "Webcam");
            ui.selectable_value(&mut source_kind, 3, "Camera Render Target");
        });
    if source_kind != (match video.source.as_ref() {
        Some(voodoo_gltf::VideoMaterialSource::File { .. }) => 1,
        Some(voodoo_gltf::VideoMaterialSource::Webcam { .. }) => 2,
        Some(voodoo_gltf::VideoMaterialSource::CameraRenderTarget { .. }) => 3,
        None => 0,
    }) {
        video.source = match source_kind {
            1 => Some(voodoo_gltf::VideoMaterialSource::File { asset: "videos/clip.mp4".into() }),
            2 => Some(voodoo_gltf::VideoMaterialSource::Webcam { device_id: None }),
            3 => Some(voodoo_gltf::VideoMaterialSource::CameraRenderTarget { target: "camera_main".into() }),
            _ => None,
        };
    }

    match video.source.as_mut() {
        Some(voodoo_gltf::VideoMaterialSource::File { asset }) => {
            ui.label("Project asset path");
            ui.text_edit_singleline(asset);
        }
        Some(voodoo_gltf::VideoMaterialSource::Webcam { device_id }) => {
            let mut id = device_id.clone().unwrap_or_default();
            ui.label("Device ID (optional)");
            if ui.text_edit_singleline(&mut id).changed() {
                *device_id = if id.trim().is_empty() { None } else { Some(id) };
            }
        }
        Some(voodoo_gltf::VideoMaterialSource::CameraRenderTarget { target }) => {
            ui.label("Scene camera target");
            ui.text_edit_singleline(target);
        }
        None => {}
    }

    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut video.autoplay, "Autoplay");
        ui.checkbox(&mut video.looping, "Loop");
        ui.checkbox(&mut video.muted, "Muted");
    });
    ui.label("UV fit: Stretch (Contain/Cover rendering is not active yet)");

    if ui.button("Save Video Settings").clicked() {
        return Some(match assets.save_material_document(rel_path, &document) {
            Ok(()) => format!("Saved video settings: {rel_path}"),
            Err(error) => error,
        });
    }
    None
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    let haystack = haystack.as_bytes();
    let needle = needle.as_bytes();
    needle.is_empty()
        || (needle.len() <= haystack.len()
            && haystack
                .windows(needle.len())
                .any(|window| window.eq_ignore_ascii_case(needle)))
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

// const OBJ_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-obj.webp");
// const GLB_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-glb.webp");
// const BVH_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-bvh.webp");
// const MP3_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-mp3.webp");
// const MP4_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-mp4.webp");
const FONT_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-font.png");
const UNKNOWN_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/unknown.png");
const TEXTURE_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-texture.png");

fn asset_icon_texture_key(kind: AssetKind, ext: &str) -> &str {
    // Audio/video formats are classified as generic files by the asset registry,
    // but still have dedicated format icons in the Assets browser.
    match ext {
        "mp3" => "mp3",
        "mp4" => "mp4",
        _ => match kind {
            AssetKind::Texture => "texture",
            AssetKind::Font => "font",
            AssetKind::Other => "unknown",
            _ => ext,
        },
    }
}

const OBJ_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-obj.png");
const GLB_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-glb.png");
const BVH_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-bvh.webp");
const MP3_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-mp3.png");
const MP4_ICON: &[u8] = include_bytes!("../../../../assets/icons/assets-icons/file-icon-mp4.webp");

/// Paints a bundled format icon when one exists, retaining vector fallbacks for other assets.
pub fn paint_asset_icon(
    painter: &egui::Painter,
    rect: Rect,
    kind: AssetKind,
    _ext: &str,
    texture: Option<&egui::TextureHandle>,
) {
    if let Some(texture) = texture {
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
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

fn compact_asset_folder_label(path: &str) -> String {
    const MAX_CHARS: usize = 22;
    let mut chars = path.chars();
    let shortened: String = chars.by_ref().take(MAX_CHARS).collect();
    if chars.next().is_some() { format!("{shortened}…") } else { shortened }
}

#[derive(Default)]
pub struct AssetsPanelState {
    pub filter: String,
    pub selected_rel_path: Option<String>,
    pub category: AssetCategoryFilter,
    pub subfolder_filter: String,
    cached: Option<CachedAssetPreview>,
    delete_confirmation: Option<String>,
    rename_target: Option<String>,
    rename_name: String,
    status_message: Option<String>,
    folder_index_scratch: Vec<usize>,
    matching_index_scratch: Vec<usize>,
    icon_textures: HashMap<String, egui::TextureHandle>,
}

impl AssetsPanelState {
    fn ensure_icon_textures(&mut self, ctx: &egui::Context) {
        for (ext, bytes) in [
            ("obj", OBJ_ICON),
            ("glb", GLB_ICON),
            ("bvh", BVH_ICON),
            ("mp3", MP3_ICON),
            ("mp4", MP4_ICON),
            ("texture", TEXTURE_ICON),
            ("font", FONT_ICON),
            ("unknown", UNKNOWN_ICON),
        ] {
            if self.icon_textures.contains_key(ext) {
                continue;
            }
            let Ok(decoded) = image::load_from_memory(bytes) else {
                log::warn!("Could not decode bundled {ext} asset icon");
                continue;
            };
            let rgba = decoded.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            let texture = ctx.load_texture(
                format!("asset-format-icon-{ext}"),
                color_image,
                egui::TextureOptions::LINEAR,
            );
            self.icon_textures.insert(ext.to_string(), texture);
        }
    }

    pub fn invalidate_cache(&mut self) {
        self.cached = None;
    }

    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        assets: &mut AssetRegistry,
        cinematic_paths: &[SavedCinematicPath],
        active_cinematic_path_id: u64,
    ) -> AssetsPanelAction {
        self.ensure_icon_textures(ui.ctx());
        // Custom-painted asset tiles must never escape the visible inspector viewport.
        ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
        let mut action = AssetsPanelAction::None;

        // Top Header
        ui.horizontal(|ui| {
            ui.heading("Assets");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("New Video Material").on_hover_text("Create a reusable material that can display a video file, webcam, or camera render target").clicked() {
                    match assets.create_video_material("NewVideo") {
                        Ok(path) => {
                            self.selected_rel_path = Some(path);
                            self.cached = None;
                        }
                        Err(error) => log::warn!("Could not create video material: {error}"),
                    }
                }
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
                if ui.small_button("Open in folder")
                    .on_hover_text("Open the selected asset's folder in the operating system file explorer")
                    .clicked()
                {
                    if let Some(root) = assets.root_dir.as_ref() {
                        let folder = self.selected_rel_path.as_deref()
                            .and_then(|relative| Path::new(relative).parent())
                            .filter(|parent| !parent.as_os_str().is_empty())
                            .map(|parent| root.join(parent))
                            .unwrap_or_else(|| root.clone());
                        #[cfg(target_os = "windows")]
                        let result = Command::new("explorer").arg(&folder).spawn();
                        #[cfg(target_os = "macos")]
                        let result = Command::new("open").arg(&folder).spawn();
                        #[cfg(all(unix, not(target_os = "macos"), not(target_os = "emscripten")))]
                        let result = Command::new("xdg-open").arg(&folder).spawn();
                        #[cfg(not(target_os = "emscripten"))]
                        if let Err(error) = result {
                            log::warn!("Could not open asset folder {}: {error}", folder.display());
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

        // Project-owned cinematic paths live beside imported file assets. They are
        // selectable project assets, not files in the external assets directory.
        ui.horizontal(|ui| {
            ui.strong("Cinematic Paths");
            ui.label(format!("{} project assets", cinematic_paths.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.small("Project");
            });
        });
        if cinematic_paths.is_empty() {
            ui.label(RichText::new("No cinematic paths yet. Create one from the Cinematic Path tool.").weak());
        } else {
            egui::ScrollArea::horizontal()
                .id_salt("cinematic_path_assets_scroll")
                .max_height(94.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for path in cinematic_paths {
                            let selected = path.id == active_cinematic_path_id;
                            let tile_size = Vec2::new(104.0, 86.0);
                            let (rect, response) = ui.allocate_exact_size(tile_size, egui::Sense::click());
                            if selected {
                                ui.painter().rect_filled(rect, 5.0, Color32::from_rgb(33, 62, 102));
                                ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0_f32, Color32::from_rgb(60, 130, 230)));
                            } else if response.hovered() {
                                ui.painter().rect_filled(rect, 5.0, Color32::from_rgb(30, 36, 48));
                            }

                            // Camera-on-rails glyph: three keyframe points connected by a path.
                            let center = Pos2::new(rect.center().x, rect.min.y + 25.0);
                            let p0 = center + Vec2::new(-20.0, 7.0);
                            let p1 = center + Vec2::new(0.0, -7.0);
                            let p2 = center + Vec2::new(20.0, 5.0);
                            let path_color = Color32::from_rgb(96, 210, 190);
                            let path_stroke = Stroke::new(2.0_f32, path_color);
                            ui.painter().line_segment([p0, p1], path_stroke);
                            ui.painter().line_segment([p1, p2], path_stroke);
                            for point in [p0, p1, p2] {
                                ui.painter().circle_filled(point, 3.5, Color32::from_rgb(20, 24, 34));
                                ui.painter().circle_stroke(point, 3.5, Stroke::new(1.5_f32, path_color));
                            }
                            let camera = Rect::from_center_size(center + Vec2::new(0.0, 0.0), Vec2::new(12.0, 8.0));
                            ui.painter().rect_stroke(camera, 1.5, Stroke::new(1.2_f32, Color32::from_rgb(190, 220, 255)));
                            ui.painter().line_segment(
                                [Pos2::new(camera.max.x, camera.center().y - 2.0), Pos2::new(camera.max.x + 4.0, camera.center().y - 4.0)],
                                Stroke::new(1.2_f32, Color32::from_rgb(190, 220, 255)),
                            );

                            let name_clip = Rect::from_min_max(
                                Pos2::new(rect.min.x + 4.0, rect.min.y + 48.0),
                                Pos2::new(rect.max.x - 4.0, rect.max.y - 17.0),
                            );
                            let name_color = if selected { Color32::WHITE } else { Color32::from_rgb(205, 211, 222) };
                            let name_galley = ui.painter().layout(
                                path.name.clone(),
                                FontId::proportional(10.5),
                                name_color,
                                name_clip.width(),
                            );
                            ui.painter()
                                .with_clip_rect(name_clip)
                                .galley(Pos2::new(rect.center().x - name_galley.size().x * 0.5, name_clip.min.y), name_galley, name_color);
                            ui.painter().text(
                                Pos2::new(rect.center().x, rect.max.y - 8.0),
                                egui::Align2::CENTER_CENTER,
                                format!("{} keys", path.path.keyframes.len()),
                                FontId::proportional(9.0),
                                Color32::from_rgb(145, 160, 180),
                            );
                            let clicked = response.clicked();
                            response.on_hover_text(format!(
                                "{}  •  ID {}  •  {} keyframes",
                                path.name,
                                path.id,
                                path.path.keyframes.len()
                            ));
                            if clicked && !selected {
                                action = AssetsPanelAction::SelectCinematicPath(path.id);
                            }
                        }
                    });
                });
        }
        ui.separator();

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
                self.folder_index_scratch.clear();
                for (index, entry) in assets.entries.iter().enumerate() {
                    if self.category.matches(entry) && !entry.folder().is_empty() {
                        self.folder_index_scratch.push(index);
                    }
                }
                self.folder_index_scratch.sort_unstable_by(|&left, &right| {
                    assets.entries[left].folder().cmp(assets.entries[right].folder())
                });
                self.folder_index_scratch.dedup_by(|left, right| {
                    assets.entries[*left].folder() == assets.entries[*right].folder()
                });

                ui.horizontal(|ui| {
                    ui.label("Folder:");
                    let display_folder = if self.subfolder_filter.is_empty() { "All Subfolders" } else { self.subfolder_filter.as_str() };
                    egui::ComboBox::from_id_salt("assets_subfolder_cb")
                        .width(180.0)
                        .selected_text(compact_asset_folder_label(display_folder))
                        .show_ui(ui, |ui| {
                            ui.set_width(230.0);
                            ui.set_max_width(230.0);
                            if ui.selectable_label(self.subfolder_filter.is_empty(), "All Subfolders").clicked() {
                                self.subfolder_filter.clear();
                            }
                            for &folder_index in &self.folder_index_scratch {
                                let folder = assets.entries[folder_index].folder();
                                let is_sel = self.subfolder_filter == folder;
                                if ui.add_sized([218.0, 22.0], egui::SelectableLabel::new(is_sel, compact_asset_folder_label(folder))).on_hover_text(folder).clicked() {
                                    self.subfolder_filter.clear();
                                    self.subfolder_filter.push_str(folder);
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
                let needle = self.filter.trim();
                self.matching_index_scratch.clear();
                for (index, e) in assets.entries.iter().enumerate() {
                    if !self.category.matches(e) {
                        continue;
                    }
                    if !self.subfolder_filter.is_empty() {
                        let folder = e.folder();
                        if folder != self.subfolder_filter
                            && !folder.strip_prefix(&self.subfolder_filter).is_some_and(|rest| rest.starts_with('/'))
                        {
                            continue;
                        }
                    }
                    if !needle.is_empty() {
                        let ext = Path::new(&e.rel_path).extension().and_then(|ext| ext.to_str()).unwrap_or("");
                        if !contains_ascii_case_insensitive(&e.rel_path, needle)
                            && !contains_ascii_case_insensitive(e.file_name(), needle)
                            && !contains_ascii_case_insensitive(ext, needle)
                        {
                            continue;
                        }
                    }
                    self.matching_index_scratch.push(index);
                }

                // Default selection if none selected
                if self.selected_rel_path.is_none() {
                    if let Some(&first_index) = self.matching_index_scratch.first() {
                        self.selected_rel_path = Some(assets.entries[first_index].rel_path.clone());
                    }
                }

                ui.horizontal(|ui| {
                    ui.small(format!(
                        "Showing {} of {} assets",
                        self.matching_index_scratch.len(),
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

                // Only the asset content scrolls. The Assets title, category
                // filters, folder selector and search controls stay fixed above.
                egui::ScrollArea::vertical()
                    .id_salt("assets_imported_items_scroll")
                    .max_height(ui.available_height().max(1.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                // Compact icon-only asset grid. Full file details remain available on hover
                // and in the selected asset preview below.
                ui.vertical(|ui| {
                        let available_width = ui.available_width().max(1.0);
                        let columns = ((available_width / 96.0).floor() as usize).max(1);
                        let item_width = ((available_width
                            - 4.0 * columns.saturating_sub(1) as f32)
                            / columns as f32)
                            .max(1.0);
                        let item_size = Vec2::new(item_width, 104.0);
                        let icon_side = (item_width - 8.0).clamp(1.0, 48.0);
                        let icon_size = Vec2::splat(icon_side);
                        egui::Grid::new("assets_icon_grid")
                            .num_columns(columns)
                            .spacing(Vec2::splat(4.0))
                            .show(ui, |ui| {
                                for (item_index, &entry_index) in self.matching_index_scratch.iter().enumerate() {
                                    let entry = &assets.entries[entry_index];
                                    let is_selected =
                                        self.selected_rel_path.as_deref() == Some(entry.rel_path.as_str());
                                    let (item_rect, item_response) =
                                        ui.allocate_exact_size(item_size, egui::Sense::click());

                                    if item_response.clicked() && !is_selected {
                                        self.selected_rel_path = Some(entry.rel_path.clone());
                                        self.cached = None;
                                    }

                                    if is_selected {
                                        ui.painter().rect_filled(
                                            item_rect,
                                            5.0,
                                            Color32::from_rgb(33, 62, 102),
                                        );
                                        ui.painter().rect_stroke(
                                            item_rect,
                                            5.0,
                                            Stroke::new(1.0_f32, Color32::from_rgb(60, 130, 230)),
                                        );
                                    } else if item_response.hovered() {
                                        ui.painter().rect_filled(
                                            item_rect,
                                            5.0,
                                            Color32::from_rgb(30, 36, 48),
                                        );
                                    }

                                    let icon_center = Pos2::new(item_rect.center().x, item_rect.min.y + 27.0);
                                    let icon_rect = Rect::from_center_size(icon_center, icon_size);
                                    let ext = entry.extension();
                                    paint_asset_icon(
                                        ui.painter(),
                                        icon_rect,
                                        entry.kind,
                                        &ext,
                                        self.icon_textures.get(asset_icon_texture_key(entry.kind, &ext)),
                                    );

                                    let filename_color = if is_selected {
                                        Color32::WHITE
                                    } else {
                                        Color32::from_rgb(205, 211, 222)
                                    };
                                    let text_inset = (item_width * 0.04).min(4.0);
                                    let filename_clip = Rect::from_min_max(
                                        Pos2::new(item_rect.min.x + text_inset, item_rect.min.y + 53.0),
                                        Pos2::new(item_rect.max.x - text_inset, item_rect.max.y - 3.0),
                                    );
                                    let filename_galley = ui.painter().layout(
                                        entry.file_name().to_owned(),
                                        FontId::proportional(10.5),
                                        filename_color,
                                        filename_clip.width(),
                                    );
                                    let filename_pos = Pos2::new(
                                        item_rect.center().x - filename_galley.size().x * 0.5,
                                        filename_clip.min.y,
                                    );
                                    ui.painter()
                                        .with_clip_rect(filename_clip)
                                        .galley(filename_pos, filename_galley, filename_color);

                                    item_response.on_hover_ui(|ui| {
                                        ui.strong(&entry.rel_path);
                                        ui.small(format!(
                                            "Format: {} | Size: {} bytes ({:.2} KB)",
                                            entry.kind.label(),
                                            entry.byte_len,
                                            entry.byte_len as f32 / 1024.0
                                        ));
                                    });

                                    if (item_index + 1) % columns == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });

                ui.separator();

                // Selected Asset Preview Card
                let mut request_delete: Option<String> = None;
                let mut request_rename: Option<String> = None;
                let mut video_status_message = None;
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
                                    paint_asset_icon(ui.painter(), preview_icon_rect, preview.kind, &ext, self.icon_textures.get(asset_icon_texture_key(preview.kind, &ext)));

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

                                if preview.kind == AssetKind::Material {
                                    video_status_message = edit_video_material_settings(ui, assets, &preview.rel_path);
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
                                    let is_bundled = assets.is_bundled_asset(&preview.rel_path);
                                    if preview.kind == AssetKind::Material
                                        && ui.add_enabled(!is_bundled, egui::Button::new("Rename")).clicked()
                                    {
                                        self.rename_name = Path::new(&preview.rel_path)
                                            .file_stem()
                                            .and_then(|stem| stem.to_str())
                                            .unwrap_or("Material")
                                            .to_string();
                                        request_rename = Some(preview.rel_path.clone());
                                    }
                                    if ui.add_enabled(!is_bundled, egui::Button::new("Delete"))
                                        .on_hover_text(if is_bundled {
                                            "Bundled engine assets cannot be deleted"
                                        } else {
                                            "Delete only this selected asset"
                                        })
                                        .clicked()
                                    {
                                        request_delete = Some(preview.rel_path.clone());
                                    }
                                });
                            });
                    }
                } else {
                    ui.label("No assets found matching current filters.");
                }
                if let Some(message) = video_status_message {
                    self.status_message = Some(message);
                }

                if let Some(path) = request_rename {
                    self.rename_target = Some(path);
                }
                if let Some(path) = self.rename_target.clone() {
                    let mut open = true;
                    let mut confirm_rename = false;
                    let mut cancel_rename = false;
                    egui::Window::new("Rename material asset")
                        .collapsible(false)
                        .resizable(false)
                        .open(&mut open)
                        .show(ui.ctx(), |ui| {
                            ui.label(format!("Rename assets/{path}"));
                            ui.horizontal(|ui| {
                                ui.label("Name:");
                                ui.add(egui::TextEdit::singleline(&mut self.rename_name).desired_width(190.0));
                                ui.label(".material");
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Rename").clicked() {
                                    confirm_rename = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    cancel_rename = true;
                                }
                            });
                        });
                    if confirm_rename {
                        match assets.rename_material_asset(&path, &self.rename_name) {
                            Ok(new_path) => {
                                self.selected_rel_path = Some(new_path.clone());
                                self.cached = None;
                                self.status_message = Some(format!("Renamed material to {new_path}"));
                            }
                            Err(error) => self.status_message = Some(error),
                        }
                        self.rename_target = None;
                    } else if cancel_rename || !open {
                        self.rename_target = None;
                    }
                }

                if let Some(path) = request_delete {
                    self.delete_confirmation = Some(path);
                }

                if let Some(path) = self.delete_confirmation.clone() {
                    let mut open = true;
                    let mut confirm_delete = false;
                    let mut cancel_delete = false;
                    egui::Window::new("Delete selected asset?")
                        .collapsible(false)
                        .resizable(false)
                        .open(&mut open)
                        .show(ui.ctx(), |ui| {
                            ui.label(format!("Delete assets/{path}?"));
                            ui.label(RichText::new("This removes the file from the project assets folder.").weak());
                            ui.horizontal(|ui| {
                                if ui.button(RichText::new("Delete").color(Color32::from_rgb(255, 120, 120))).clicked() {
                                    confirm_delete = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    cancel_delete = true;
                                }
                            });
                        });
                    if confirm_delete {
                        match assets.delete_asset(&path) {
                            Ok(()) => {
                                self.selected_rel_path = None;
                                self.cached = None;
                                self.status_message = Some(format!("Deleted {path}"));
                            }
                            Err(error) => self.status_message = Some(error),
                        }
                        self.delete_confirmation = None;
                    } else if cancel_delete || !open {
                        self.delete_confirmation = None;
                    }
                }
                if let Some(message) = &self.status_message {
                    ui.label(RichText::new(message).color(Color32::from_rgb(145, 210, 170)));
                }
            });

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
