use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

pub use voodoo_ui::*;

pub trait UiCanvasEditorExt {
    fn draw_overlay(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: Rect,
        is_interactive: bool,
        selected_id: Option<u32>,
    ) -> (Option<UiInteractionEvent>, Option<u32>);
}

impl UiCanvasEditorExt for UiCanvas {
    fn draw_overlay(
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
            let sense = if elem.kind == UiElementKind::Slider {
                egui::Sense::click_and_drag()
            } else {
                egui::Sense::click()
            };
            let response = ui.interact(rect, id, sense);

            if response.clicked() {
                if !is_interactive {
                    selected_out.replace(elem.id);
                }
                if is_interactive || elem.kind == UiElementKind::Button || elem.kind == UiElementKind::Switch {
                    if let Some(event) = elem.activate() {
                        event_out.replace(event);
                    }
                }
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

                    if response.dragged() || response.clicked() {
                        if let Some(pointer_pos) = ui.ctx().pointer_latest_pos() {
                            let old_val = elem.value;
                            let drag_ratio = (pointer_pos.x - rect.min.x) / rect.width().max(1.0);
                            if elem.set_normalized_value(drag_ratio) && (elem.value - old_val).abs() > 1e-5 {
                                event_out.replace(UiInteractionEvent::SliderChanged {
                                    name: elem.name.clone(),
                                    id: elem.id,
                                    value: elem.value,
                                });
                            }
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
