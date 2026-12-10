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

    /// Applies a semantic click without depending on a windowing or rendering backend.
    pub fn activate(&mut self) -> Option<UiInteractionEvent> {
        match self.kind {
            UiElementKind::Button => Some(UiInteractionEvent::Clicked {
                name: self.name.clone(),
                id: self.id,
            }),
            UiElementKind::Switch => {
                self.is_on = !self.is_on;
                Some(UiInteractionEvent::Toggled {
                    name: self.name.clone(),
                    id: self.id,
                    is_on: self.is_on,
                })
            }
            _ => None,
        }
    }

    /// Updates a slider from a normalized input position in the inclusive 0..=1 range.
    pub fn set_normalized_value(&mut self, normalized: f32) -> bool {
        if self.kind != UiElementKind::Slider {
            return false;
        }
        let span = (self.max_val - self.min_val).max(0.001);
        self.value = self.min_val + normalized.clamp(0.0, 1.0) * span;
        true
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
    SliderChanged { name: String, id: u32, value: f32 },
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

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_canvas_has_starter_hud() {
        let canvas = UiCanvas::default();
        assert!(canvas.enabled);
        assert_eq!(canvas.elements.len(), 4);
        assert!(canvas.find_by_name("ScoreLabel").is_some());
    }

    #[test]
    fn removing_panel_removes_children() {
        let mut canvas = UiCanvas::default();
        let panel = canvas.elements[0].id;
        canvas.remove(panel);
        assert!(canvas.elements.iter().all(|element| element.parent_id != Some(panel)));
    }

    #[test]
    fn activation_and_slider_updates_are_backend_independent() {
        let mut button = UiElement::new(1, "Fire".into(), UiElementKind::Button);
        assert!(matches!(button.activate(), Some(UiInteractionEvent::Clicked { id: 1, .. })));

        let mut switch = UiElement::new(2, "Audio".into(), UiElementKind::Switch);
        assert!(matches!(switch.activate(), Some(UiInteractionEvent::Toggled { is_on: false, .. })));

        let mut slider = UiElement::new(3, "Volume".into(), UiElementKind::Slider);
        assert!(slider.set_normalized_value(0.25));
        assert!((slider.value - 0.25).abs() < f32::EPSILON);
    }
}
