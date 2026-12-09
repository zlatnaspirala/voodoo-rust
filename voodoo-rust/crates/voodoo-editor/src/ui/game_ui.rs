use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiElementKind {
    Panel,
    Button,
    Switch,
    Label,
    Slider,
}

impl UiElementKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Panel => "Panel",
            Self::Button => "Button",
            Self::Switch => "Switch",
            Self::Label => "Label",
            Self::Slider => "Slider",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Panel => "🖼️",
            Self::Button => "🔘",
            Self::Switch => "🔲",
            Self::Label => "🔤",
            Self::Slider => "🎚️",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiTextAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiElement {
    pub id: u32,
    pub name: String,
    pub kind: UiElementKind,
    pub parent_id: Option<u32>,
    pub visible: bool,

    // Layout (X, Y relative to canvas or parent panel; W, H in screen pixels)
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,

    // Typography & Content
    pub text: String,
    pub font_size: f32,
    pub text_color: [f32; 4],
    pub align: UiTextAlign,

    // Styling & Appearance
    pub bg_color: [f32; 4],
    pub border_color: [f32; 4],
    pub border_width: f32,
    pub corner_radius: f32,

    // Interactive State
    pub is_on: bool,
    pub value: f32,
    pub min_val: f32,
    pub max_val: f32,
}

impl UiElement {
    pub fn new(id: u32, name: String, kind: UiElementKind) -> Self {
        let (w, h, text, font_size, bg_color, border_color, corner_radius) = match kind {
            UiElementKind::Panel => (
                280.0,
                200.0,
                "Game Panel".to_string(),
                16.0,
                [0.08, 0.11, 0.16, 0.88],
                [0.24, 0.35, 0.52, 0.95],
                8.0,
            ),
            UiElementKind::Button => (
                140.0,
                42.0,
                "Action Button".to_string(),
                15.0,
                [0.18, 0.38, 0.68, 0.95],
                [0.35, 0.60, 0.95, 1.0],
                6.0,
            ),
            UiElementKind::Switch => (
                150.0,
                32.0,
                "Toggle Setting".to_string(),
                14.0,
                [0.14, 0.18, 0.25, 0.90],
                [0.28, 0.38, 0.55, 0.90],
                16.0,
            ),
            UiElementKind::Label => (
                160.0,
                28.0,
                "Score: 100".to_string(),
                16.0,
                [0.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 0.0],
                0.0,
            ),
            UiElementKind::Slider => (
                180.0,
                36.0,
                "Volume".to_string(),
                13.0,
                [0.12, 0.16, 0.22, 0.90],
                [0.30, 0.42, 0.60, 0.90],
                4.0,
            ),
        };

        Self {
            id,
            name,
            kind,
            parent_id: None,
            visible: true,
            x: 20.0,
            y: 20.0,
            w,
            h,
            text,
            font_size,
            text_color: [0.95, 0.97, 1.0, 1.0],
            align: match kind {
                UiElementKind::Button => UiTextAlign::Center,
                _ => UiTextAlign::Left,
            },
            bg_color,
            border_color,
            border_width: if kind == UiElementKind::Label { 0.0 } else { 1.5 },
            corner_radius,
            is_on: true,
            value: 0.75,
            min_val: 0.0,
            max_val: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiCanvas {
    pub enabled: bool,
    pub next_id: u32,
    pub elements: Vec<UiElement>,
}

impl Default for UiCanvas {
    fn default() -> Self {
        let mut canvas = Self {
            enabled: true,
            next_id: 1,
            elements: Vec::new(),
        };

        // Create default starter Game HUD container & widgets
        let panel_id = canvas.add_panel("HUD_Panel", 24.0, 24.0, 240.0, 180.0);
        if let Some(panel) = canvas.find_by_id_mut(panel_id) {
            panel.text = "🎮 In-Game HUD".to_string();
            panel.bg_color = [0.07, 0.10, 0.16, 0.85];
        }

        let label_id = canvas.add_label("ScoreLabel", Some(panel_id), 16.0, 40.0, 200.0, 26.0, "Score: 0000", 16.0);
        if let Some(lbl) = canvas.find_by_id_mut(label_id) {
            lbl.text_color = [0.98, 0.85, 0.25, 1.0];
        }

        let _ = canvas.add_button("ActionButton", Some(panel_id), 16.0, 76.0, 208.0, 38.0, "⚡ Fire Pulse");
        let _ = canvas.add_switch("SoundSwitch", Some(panel_id), 16.0, 126.0, 208.0, 30.0, "Audio FX", true);

        canvas
    }
}

#[derive(Debug, Clone)]
pub enum UiInteractionEvent {
    Clicked { name: String, id: u32 },
    Toggled { name: String, id: u32, is_on: bool },
}

impl UiCanvas {
    pub fn new() -> Self {
        Self {
            enabled: true,
            next_id: 1,
            elements: Vec::new(),
        }
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_panel(&mut self, name: &str, x: f32, y: f32, w: f32, h: f32) -> u32 {
        let id = self.alloc_id();
        let mut elem = UiElement::new(id, name.to_string(), UiElementKind::Panel);
        elem.x = x;
        elem.y = y;
        elem.w = w;
        elem.h = h;
        self.elements.push(elem);
        id
    }

    pub fn add_button(&mut self, name: &str, parent_id: Option<u32>, x: f32, y: f32, w: f32, h: f32, text: &str) -> u32 {
        let id = self.alloc_id();
        let mut elem = UiElement::new(id, name.to_string(), UiElementKind::Button);
        elem.parent_id = parent_id;
        elem.x = x;
        elem.y = y;
        elem.w = w;
        elem.h = h;
        elem.text = text.to_string();
        self.elements.push(elem);
        id
    }

    pub fn add_switch(&mut self, name: &str, parent_id: Option<u32>, x: f32, y: f32, w: f32, h: f32, label: &str, is_on: bool) -> u32 {
        let id = self.alloc_id();
        let mut elem = UiElement::new(id, name.to_string(), UiElementKind::Switch);
        elem.parent_id = parent_id;
        elem.x = x;
        elem.y = y;
        elem.w = w;
        elem.h = h;
        elem.text = label.to_string();
        elem.is_on = is_on;
        self.elements.push(elem);
        id
    }

    pub fn add_label(&mut self, name: &str, parent_id: Option<u32>, x: f32, y: f32, w: f32, h: f32, text: &str, font_size: f32) -> u32 {
        let id = self.alloc_id();
        let mut elem = UiElement::new(id, name.to_string(), UiElementKind::Label);
        elem.parent_id = parent_id;
        elem.x = x;
        elem.y = y;
        elem.w = w;
        elem.h = h;
        elem.text = text.to_string();
        elem.font_size = font_size;
        self.elements.push(elem);
        id
    }

    pub fn add_slider(&mut self, name: &str, parent_id: Option<u32>, x: f32, y: f32, w: f32, h: f32, val: f32, min_val: f32, max_val: f32) -> u32 {
        let id = self.alloc_id();
        let mut elem = UiElement::new(id, name.to_string(), UiElementKind::Slider);
        elem.parent_id = parent_id;
        elem.x = x;
        elem.y = y;
        elem.w = w;
        elem.h = h;
        elem.value = val;
        elem.min_val = min_val;
        elem.max_val = max_val;
        self.elements.push(elem);
        id
    }

    pub fn remove(&mut self, id: u32) {
        // Collect all IDs to remove: element itself and any child elements
        let mut to_remove = vec![id];
        let mut cursor = 0;
        while cursor < to_remove.len() {
            let pid = to_remove[cursor];
            for child in &self.elements {
                if child.parent_id == Some(pid) && !to_remove.contains(&child.id) {
                    to_remove.push(child.id);
                }
            }
            cursor += 1;
        }
        self.elements.retain(|e| !to_remove.contains(&e.id));
    }

    pub fn duplicate(&mut self, id: u32) -> Option<u32> {
        let original = self.find_by_id(id)?.clone();
        let new_id = self.alloc_id();
        let mut cloned = original;
        cloned.id = new_id;
        cloned.name = format!("{}_copy", cloned.name);
        cloned.x += 16.0;
        cloned.y += 16.0;
        self.elements.push(cloned);
        Some(new_id)
    }

    pub fn find_by_name(&self, name: &str) -> Option<&UiElement> {
        let trimmed = name.trim();
        self.elements.iter().find(|e| e.name.eq_ignore_ascii_case(trimmed))
    }

    pub fn find_by_name_mut(&mut self, name: &str) -> Option<&mut UiElement> {
        let trimmed = name.trim();
        self.elements.iter_mut().find(|e| e.name.eq_ignore_ascii_case(trimmed))
    }

    pub fn find_by_id(&self, id: u32) -> Option<&UiElement> {
        self.elements.iter().find(|e| e.id == id)
    }

    pub fn find_by_id_mut(&mut self, id: u32) -> Option<&mut UiElement> {
        self.elements.iter_mut().find(|e| e.id == id)
    }

    /// Renders the Game/App UI overlay onto the viewport rect.
    /// Handles user interaction and returns any triggered event and clicked element selection.
    pub fn draw_overlay(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: Rect,
        is_interactive: bool,
        selected_id: Option<u32>,
    ) -> (Option<UiInteractionEvent>, Option<u32>) {
        if !self.enabled || self.elements.is_empty() {
            return (None, None);
        }

        let mut event_out = None;
        let mut selected_out = None;

        // Calculate absolute screen rect for each element
        // Panels first so they form containers for their children
        let mut abs_rects: std::collections::HashMap<u32, Rect> = std::collections::HashMap::new();

        // 1. Compute rects for root elements (no parent)
        for elem in &self.elements {
            if elem.parent_id.is_none() {
                let min = Pos2::new(viewport_rect.min.x + elem.x, viewport_rect.min.y + elem.y);
                let rect = Rect::from_min_size(min, Vec2::new(elem.w, elem.h));
                abs_rects.insert(elem.id, rect);
            }
        }

        // 2. Compute rects for child elements (relative to parent rect)
        for elem in &self.elements {
            if let Some(pid) = elem.parent_id {
                let parent_origin = abs_rects.get(&pid).map(|r| r.min).unwrap_or(viewport_rect.min);
                let min = Pos2::new(parent_origin.x + elem.x, parent_origin.y + elem.y);
                let rect = Rect::from_min_size(min, Vec2::new(elem.w, elem.h));
                abs_rects.insert(elem.id, rect);
            }
        }

        let painter = ui.painter_at(viewport_rect);

        // Draw in two passes: Panels first, then interactive elements
        let mut panel_indices = Vec::new();
        let mut other_indices = Vec::new();
        for (i, elem) in self.elements.iter().enumerate() {
            if !elem.visible {
                continue;
            }
            if elem.kind == UiElementKind::Panel {
                panel_indices.push(i);
            } else {
                other_indices.push(i);
            }
        }

        let mut process_element = |idx: usize,
                                   ui: &mut egui::Ui,
                                   painter: &egui::Painter,
                                   event_out: &mut Option<UiInteractionEvent>,
                                   selected_out: &mut Option<u32>| {
            let elem = &mut self.elements[idx];
            let Some(&rect) = abs_rects.get(&elem.id) else { return; };

            let bg = Color32::from_rgba_unmultiplied(
                (elem.bg_color[0] * 255.0) as u8,
                (elem.bg_color[1] * 255.0) as u8,
                (elem.bg_color[2] * 255.0) as u8,
                (elem.bg_color[3] * 255.0) as u8,
            );
            let border = Color32::from_rgba_unmultiplied(
                (elem.border_color[0] * 255.0) as u8,
                (elem.border_color[1] * 255.0) as u8,
                (elem.border_color[2] * 255.0) as u8,
                (elem.border_color[3] * 255.0) as u8,
            );
            let text_col = Color32::from_rgba_unmultiplied(
                (elem.text_color[0] * 255.0) as u8,
                (elem.text_color[1] * 255.0) as u8,
                (elem.text_color[2] * 255.0) as u8,
                (elem.text_color[3] * 255.0) as u8,
            );

            let font = FontId::proportional(elem.font_size.clamp(8.0, 64.0));
            let stroke = Stroke::new(elem.border_width, border);

            let id = egui::Id::new(("game_ui_elem", elem.id));
            let response = ui.interact(rect, id, egui::Sense::click_and_drag());

            if response.clicked() {
                selected_out.replace(elem.id);
            }

            match elem.kind {
                UiElementKind::Panel => {
                    painter.rect_filled(rect, elem.corner_radius, bg);
                    if elem.border_width > 0.0 {
                        painter.rect_stroke(rect, elem.corner_radius, stroke);
                    }
                    if !elem.text.is_empty() {
                        let header_h = 28.0;
                        let header_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h));
                        painter.rect_filled(
                            header_rect,
                            elem.corner_radius,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                        );
                        painter.text(
                            Pos2::new(rect.min.x + 10.0, rect.min.y + header_h * 0.5),
                            Align2::LEFT_CENTER,
                            &elem.text,
                            font,
                            text_col,
                        );
                    }
                }
                UiElementKind::Button => {
                    let is_hover = response.hovered();
                    let is_press = response.is_pointer_button_down_on();
                    let final_bg = if is_press {
                        Color32::from_rgba_unmultiplied(
                            (bg.r() as f32 * 0.75) as u8,
                            (bg.g() as f32 * 0.75) as u8,
                            (bg.b() as f32 * 0.75) as u8,
                            bg.a(),
                        )
                    } else if is_hover {
                        Color32::from_rgba_unmultiplied(
                            (bg.r() as f32 * 1.25).min(255.0) as u8,
                            (bg.g() as f32 * 1.25).min(255.0) as u8,
                            (bg.b() as f32 * 1.25).min(255.0) as u8,
                            bg.a(),
                        )
                    } else {
                        bg
                    };

                    painter.rect_filled(rect, elem.corner_radius, final_bg);
                    if elem.border_width > 0.0 {
                        painter.rect_stroke(rect, elem.corner_radius, stroke);
                    }
                    let align = match elem.align {
                        UiTextAlign::Left => (Align2::LEFT_CENTER, Pos2::new(rect.min.x + 12.0, rect.center().y)),
                        UiTextAlign::Center => (Align2::CENTER_CENTER, rect.center()),
                        UiTextAlign::Right => (Align2::RIGHT_CENTER, Pos2::new(rect.max.x - 12.0, rect.center().y)),
                    };
                    painter.text(align.1, align.0, &elem.text, font, text_col);

                    if response.clicked() {
                        event_out.replace(UiInteractionEvent::Clicked {
                            name: elem.name.clone(),
                            id: elem.id,
                        });
                    }
                }
                UiElementKind::Switch => {
                    let switch_w = 44.0;
                    let switch_h = 24.0;
                    let switch_rect = Rect::from_min_size(
                        Pos2::new(rect.min.x, rect.center().y - switch_h * 0.5),
                        Vec2::new(switch_w, switch_h),
                    );

                    let track_bg = if elem.is_on {
                        Color32::from_rgb(34, 197, 94) // Emerald green when active
                    } else {
                        Color32::from_rgb(60, 70, 85) // Muted gray when inactive
                    };
                    painter.rect_filled(switch_rect, switch_h * 0.5, track_bg);
                    painter.rect_stroke(switch_rect, switch_h * 0.5, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 40)));

                    let thumb_radius = (switch_h - 4.0) * 0.5;
                    let thumb_x = if elem.is_on {
                        switch_rect.max.x - thumb_radius - 2.0
                    } else {
                        switch_rect.min.x + thumb_radius + 2.0
                    };
                    let thumb_center = Pos2::new(thumb_x, switch_rect.center().y);
                    painter.circle_filled(thumb_center, thumb_radius, Color32::WHITE);

                    // Label beside switch
                    if !elem.text.is_empty() {
                        let text_pos = Pos2::new(switch_rect.max.x + 8.0, rect.center().y);
                        painter.text(text_pos, Align2::LEFT_CENTER, &elem.text, font, text_col);
                    }

                    if response.clicked() {
                        elem.is_on = !elem.is_on;
                        event_out.replace(UiInteractionEvent::Toggled {
                            name: elem.name.clone(),
                            id: elem.id,
                            is_on: elem.is_on,
                        });
                    }
                }
                UiElementKind::Label => {
                    let align = match elem.align {
                        UiTextAlign::Left => (Align2::LEFT_CENTER, Pos2::new(rect.min.x, rect.center().y)),
                        UiTextAlign::Center => (Align2::CENTER_CENTER, rect.center()),
                        UiTextAlign::Right => (Align2::RIGHT_CENTER, Pos2::new(rect.max.x, rect.center().y)),
                    };
                    painter.text(align.1, align.0, &elem.text, font, text_col);
                }
                UiElementKind::Slider => {
                    let track_h = 6.0;
                    let track_rect = Rect::from_min_size(
                        Pos2::new(rect.min.x, rect.center().y - track_h * 0.5),
                        Vec2::new(rect.width(), track_h),
                    );
                    painter.rect_filled(track_rect, 3.0, Color32::from_rgb(45, 55, 75));

                    let span = (elem.max_val - elem.min_val).max(0.001);
                    let ratio = ((elem.value - elem.min_val) / span).clamp(0.0, 1.0);
                    let fill_w = rect.width() * ratio;
                    let fill_rect = Rect::from_min_size(track_rect.min, Vec2::new(fill_w, track_h));
                    painter.rect_filled(fill_rect, 3.0, Color32::from_rgb(59, 130, 246));

                    let knob_center = Pos2::new(rect.min.x + fill_w, rect.center().y);
                    painter.circle_filled(knob_center, 7.0, Color32::WHITE);

                    if response.dragged() {
                        if let Some(pointer_pos) = ui.ctx().pointer_latest_pos() {
                            let drag_ratio = ((pointer_pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                            elem.value = elem.min_val + drag_ratio * span;
                        }
                    }

                    if !elem.text.is_empty() {
                        painter.text(
                            Pos2::new(rect.min.x, rect.min.y - 4.0),
                            Align2::LEFT_BOTTOM,
                            format!("{}: {:.2}", elem.text, elem.value),
                            FontId::proportional(12.0),
                            text_col,
                        );
                    }
                }
            }

            // Draw selection box in editor mode
            if !is_interactive && selected_id == Some(elem.id) {
                painter.rect_stroke(
                    rect.expand(2.5),
                    elem.corner_radius + 2.0,
                    Stroke::new(1.8_f32, Color32::from_rgb(250, 204, 21)),
                );
                painter.text(
                    Pos2::new(rect.min.x, rect.min.y - 4.0),
                    Align2::LEFT_BOTTOM,
                    format!("[UI: {}]", elem.name),
                    FontId::proportional(11.0),
                    Color32::from_rgb(250, 204, 21),
                );
            }
        };

        for idx in panel_indices {
            process_element(idx, ui, &painter, &mut event_out, &mut selected_out);
        }
        for idx in other_indices {
            process_element(idx, ui, &painter, &mut event_out, &mut selected_out);
        }

        (event_out, selected_out)
    }
}
