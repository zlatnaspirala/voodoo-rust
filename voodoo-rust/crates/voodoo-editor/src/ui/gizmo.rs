use egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2};
use glam::{EulerRot, Mat4, Quat, Vec3};
use voodoo_core::{EntityId, ProjectionMode, Scene};
use voodoo_physics::PhysicsWorld;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GizmoMode {
    #[default]
    Translate,
    Rotate,
    Scale,
}

impl GizmoMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Translate => "Move",
            Self::Rotate => "Rotate",
            Self::Scale => "Scale",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoAxis {
    X,
    Y,
    Z,
    Free,
}

impl GizmoAxis {
    fn vec3(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
            Self::Free => Vec3::ZERO,
        }
    }

    fn base_color(self) -> Color32 {
        match self {
            Self::X => Color32::from_rgb(235, 78, 78),
            Self::Y => Color32::from_rgb(88, 218, 112),
            Self::Z => Color32::from_rgb(82, 156, 250),
            Self::Free => Color32::from_rgb(230, 234, 242),
        }
    }
}

#[derive(Default)]
pub struct GizmoState {
    pub mode: GizmoMode,
    pub active_axis: Option<GizmoAxis>,
    pub hovered_axis: Option<GizmoAxis>,
    last_pointer_pos: Option<Pos2>,
}

impl GizmoState {
    pub fn is_interacting(&self) -> bool {
        self.active_axis.is_some() || self.hovered_axis.is_some()
    }

    pub fn is_dragging(&self) -> bool {
        self.active_axis.is_some()
    }

    /// Draws the 3D transform gizmo over `viewport_rect` (projecting through full `screen_rect`)
    /// and updates the selected entity's Transform & Physics body when dragged.
    /// Returns `true` if the entity transform was modified this frame.
    pub fn draw_and_interact(
        &mut self,
        ctx: &egui::Context,
        viewport_rect: Rect,
        screen_rect: Rect,
        selected: Option<EntityId>,
        scene: &mut Scene,
        physics: &mut PhysicsWorld,
    ) -> bool {
        if viewport_rect.width() < 8.0 || viewport_rect.height() < 8.0 {
            self.hovered_axis = None;
            self.active_axis = None;
            return false;
        }

        // Keep transform handles below all editor windows/popups. The gizmo must never
        // draw over modal dialogs or steal pointer interaction from editor UI.
        if ctx.memory(|memory| memory.any_popup_open()) {
            self.hovered_axis = None;
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.active_axis = None;
                self.last_pointer_pos = None;
            }
            return false;
        }

        let Some(eid) = selected else {
            self.hovered_axis = None;
            self.active_axis = None;
            self.last_pointer_pos = None;
            return false;
        };
        let Some(mut tr) = scene.transforms.local(eid) else {
            self.hovered_axis = None;
            self.active_axis = None;
            self.last_pointer_pos = None;
            return false;
        };

        let world_pos = scene
            .transforms
            .world(eid)
            .map(|m| m.col(3).truncate())
            .unwrap_or(tr.translation);

        let vp = scene.camera.view_proj();
        let Some(p0) = project_world(vp, screen_rect, world_pos) else {
            self.hovered_axis = None;
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.active_axis = None;
                self.last_pointer_pos = None;
            }
            return false;
        };

        let world_len = match scene.camera.projection {
            ProjectionMode::Perspective => {
                let dist = (world_pos - scene.camera.position).length().max(0.8);
                dist * 0.16
            }
            ProjectionMode::Orthographic => scene.camera.ortho_height * 0.14,
        };

        let pointer_over_ui = ctx.is_pointer_over_area() || ctx.wants_pointer_input();
        let (pointer_pos, primary_down, primary_pressed) = ctx.input(|i| {
            (
                i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()),
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
            )
        });

        let pointer_delta = match (pointer_pos, self.last_pointer_pos) {
            (Some(cur), Some(prev)) => cur - prev,
            _ => Vec2::ZERO,
        };
        self.last_pointer_pos = pointer_pos;

        if !primary_down {
            self.active_axis = None;
        }

        let painter = ctx
            .layer_painter(egui::LayerId::new(
                egui::Order::Background,
                egui::Id::new("voodoo_transform_gizmo"),
            ))
            .with_clip_rect(viewport_rect);

        // Compute screen-space geometry & hit testing
        let mut hovered = None;
        let hit_thresh = 11.0_f32;

        match self.mode {
            GizmoMode::Translate | GizmoMode::Scale => {
                let axes = [GizmoAxis::X, GizmoAxis::Y, GizmoAxis::Z];
                let mut best_dist = hit_thresh;

                if let Some(pos) = pointer_pos {
                    if self.active_axis.is_none() && !pointer_over_ui && viewport_rect.contains(pos) {
                        if pos.distance(p0) <= 12.0 {
                            hovered = Some(GizmoAxis::Free);
                        } else {
                            for axis in axes {
                                if let Some(pe) =
                                    project_world(vp, screen_rect, world_pos + axis.vec3() * world_len)
                                {
                                    let d = dist_to_segment(pos, p0, pe);
                                    if d < best_dist {
                                        best_dist = d;
                                        hovered = Some(axis);
                                    }
                                }
                            }
                        }
                    }
                }
                self.hovered_axis = hovered;

                if primary_pressed && self.hovered_axis.is_some() {
                    self.active_axis = self.hovered_axis;
                }

                // Draw X, Y, Z shafts
                for axis in axes {
                    let Some(pe) =
                        project_world(vp, screen_rect, world_pos + axis.vec3() * world_len)
                    else {
                        continue;
                    };
                    let highlighted =
                        self.active_axis == Some(axis) || self.hovered_axis == Some(axis);
                    let color = if highlighted {
                        Color32::from_rgb(255, 224, 92)
                    } else {
                        axis.base_color()
                    };
                    let width = if highlighted { 3.6_f32 } else { 2.4_f32 };
                    painter.line_segment([p0, pe], Stroke::new(width, color));

                    let dir = (pe - p0).normalized();
                    if dir.length_sq() > 0.1 {
                        if self.mode == GizmoMode::Translate {
                            let perp = Vec2::new(-dir.y, dir.x);
                            let tip = pe + dir * 6.0;
                            let b1 = pe - dir * 7.0 + perp * 4.5;
                            let b2 = pe - dir * 7.0 - perp * 4.5;
                            painter.add(Shape::convex_polygon(
                                vec![tip, b1, b2],
                                color,
                                Stroke::NONE,
                            ));
                        } else {
                            let cap = Rect::from_center_size(pe, Vec2::splat(9.0));
                            painter.rect_filled(cap, 1.5, color);
                        }
                    }

                    let label = match axis {
                        GizmoAxis::X => "X",
                        GizmoAxis::Y => "Y",
                        GizmoAxis::Z => "Z",
                        GizmoAxis::Free => "",
                    };
                    painter.text(
                        pe + dir * 13.0,
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(11.0),
                        color,
                    );
                }

                // Draw center handle
                let center_hi = self.active_axis == Some(GizmoAxis::Free)
                    || self.hovered_axis == Some(GizmoAxis::Free);
                let center_col = if center_hi {
                    Color32::from_rgb(255, 224, 92)
                } else {
                    Color32::from_rgb(235, 238, 245)
                };
                if self.mode == GizmoMode::Translate {
                    painter.circle_filled(p0, if center_hi { 6.0 } else { 4.8 }, center_col);
                    painter.circle_stroke(
                        p0,
                        7.5,
                        Stroke::new(1.2_f32, Color32::from_black_alpha(180)),
                    );
                } else {
                    let r = Rect::from_center_size(p0, Vec2::splat(if center_hi { 12.0 } else { 9.5 }));
                    painter.rect_filled(r, 2.0, center_col);
                }
            }
            GizmoMode::Rotate => {
                let radius = world_len * 0.92;
                let rings = [
                    (GizmoAxis::X, Vec3::Y, Vec3::Z),
                    (GizmoAxis::Y, Vec3::Z, Vec3::X),
                    (GizmoAxis::Z, Vec3::X, Vec3::Y),
                ];
                let segments = 36usize;
                let mut best_dist = hit_thresh;
                let mut projected_rings: Vec<(GizmoAxis, Vec<Option<Pos2>>)> =
                    Vec::with_capacity(3);

                for (axis, u, v) in rings {
                    let mut pts = Vec::with_capacity(segments + 1);
                    for s in 0..=segments {
                        let a = (s as f32 / segments as f32) * std::f32::consts::TAU;
                        let wp = world_pos + (u * a.cos() + v * a.sin()) * radius;
                        pts.push(project_world(vp, screen_rect, wp));
                    }
                    if let Some(pos) = pointer_pos {
                        if self.active_axis.is_none()
                            && !pointer_over_ui
                            && viewport_rect.contains(pos)
                        {
                            for w in pts.windows(2) {
                                if let (Some(a), Some(b)) = (w[0], w[1]) {
                                    let d = dist_to_segment(pos, a, b);
                                    if d < best_dist {
                                        best_dist = d;
                                        hovered = Some(axis);
                                    }
                                }
                            }
                        }
                    }
                    projected_rings.push((axis, pts));
                }

                self.hovered_axis = hovered;
                if primary_pressed && self.hovered_axis.is_some() {
                    self.active_axis = self.hovered_axis;
                }

                for (axis, pts) in projected_rings {
                    let highlighted =
                        self.active_axis == Some(axis) || self.hovered_axis == Some(axis);
                    let color = if highlighted {
                        Color32::from_rgb(255, 224, 92)
                    } else {
                        axis.base_color()
                    };
                    let width = if highlighted { 3.2_f32 } else { 2.0_f32 };
                    for w in pts.windows(2) {
                        if let (Some(a), Some(b)) = (w[0], w[1]) {
                            painter.line_segment([a, b], Stroke::new(width, color));
                        }
                    }
                }
                painter.circle_filled(p0, 3.8, Color32::from_rgb(235, 238, 245));
            }
        }

        if self.active_axis.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if self.hovered_axis.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }

        // Apply drag transformation
        let mut modified = false;
        if let Some(active) = self.active_axis {
            if primary_down && pointer_delta.length_sq() > 0.0001 {
                match self.mode {
                    GizmoMode::Translate => {
                        if active == GizmoAxis::Free {
                            let right = scene
                                .camera
                                .forward
                                .cross(scene.camera.up)
                                .normalize_or_zero();
                            let up = right.cross(scene.camera.forward).normalize_or_zero();
                            let scale = world_len / 88.0;
                            tr.translation +=
                                right * (pointer_delta.x * scale) - up * (pointer_delta.y * scale);
                            modified = true;
                        } else if let Some(pe) =
                            project_world(vp, screen_rect, world_pos + active.vec3() * world_len)
                        {
                            let axis_2d = pe - p0;
                            if axis_2d.length_sq() > 2.0 {
                                let dir_2d = axis_2d.normalized();
                                let units_per_px = world_len / axis_2d.length();
                                let delta_units = pointer_delta.dot(dir_2d) * units_per_px;
                                tr.translation += active.vec3() * delta_units;
                                modified = true;
                            }
                        }
                    }
                    GizmoMode::Rotate => {
                        if active != GizmoAxis::Free {
                            let pos = pointer_pos.unwrap_or(p0);
                            let r = pos - p0;
                            let axis_vec = active.vec3();
                            let angle = if r.length() > 6.0 {
                                let vis_ccw = Vec2::new(r.y, -r.x).normalized();
                                let sign = if axis_vec.dot(scene.camera.forward) <= 0.0 {
                                    1.0
                                } else {
                                    -1.0
                                };
                                (pointer_delta.dot(vis_ccw) / r.length().max(28.0)) * sign * 1.4
                            } else {
                                (pointer_delta.x - pointer_delta.y) * 0.015
                            };
                            tr.rotation =
                                (Quat::from_axis_angle(axis_vec, angle) * tr.rotation).normalize();
                            modified = true;
                        }
                    }
                    GizmoMode::Scale => {
                        if active == GizmoAxis::Free {
                            let factor = 1.0 + (pointer_delta.x - pointer_delta.y) * 0.008;
                            tr.scale = (tr.scale * factor.clamp(0.5, 2.0))
                                .clamp(Vec3::splat(0.05), Vec3::splat(100.0));
                            modified = true;
                        } else if let Some(pe) =
                            project_world(vp, screen_rect, world_pos + active.vec3() * world_len)
                        {
                            let axis_2d = pe - p0;
                            if axis_2d.length_sq() > 2.0 {
                                let dir_2d = axis_2d.normalized();
                                let units_per_px = world_len / axis_2d.length();
                                let delta_units = pointer_delta.dot(dir_2d) * units_per_px;
                                let next = tr.scale + active.vec3() * delta_units;
                                tr.scale = next.clamp(Vec3::splat(0.05), Vec3::splat(100.0));
                                modified = true;
                            }
                        }
                    }
                }
            }

            // Show live transform readout near gizmo while dragging
            let readout = match self.mode {
                GizmoMode::Translate => format!(
                    "Pos ({:.2}, {:.2}, {:.2})",
                    tr.translation.x, tr.translation.y, tr.translation.z
                ),
                GizmoMode::Rotate => {
                    let (rx, ry, rz) = tr.rotation.to_euler(EulerRot::XYZ);
                    format!(
                        "Rot ({:.1}°, {:.1}°, {:.1}°)",
                        rx.to_degrees(),
                        ry.to_degrees(),
                        rz.to_degrees()
                    )
                }
                GizmoMode::Scale => format!(
                    "Scl ({:.2}, {:.2}, {:.2})",
                    tr.scale.x, tr.scale.y, tr.scale.z
                ),
            };
            painter.text(
                p0 + Vec2::new(14.0, -18.0),
                egui::Align2::LEFT_BOTTOM,
                readout,
                egui::FontId::monospace(11.0),
                Color32::from_rgb(255, 232, 128),
            );
        }

        if modified {
            scene.transforms.set_local(eid, tr);
            if physics.has_body(eid) {
                physics.set_body_transform(eid, tr.translation, tr.rotation);
            }
        }

        modified
    }
}

fn project_world(view_proj: Mat4, screen_rect: Rect, world: Vec3) -> Option<Pos2> {
    let clip = view_proj * world.extend(1.0);
    if clip.w <= 0.001 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if !ndc.x.is_finite() || !ndc.y.is_finite() {
        return None;
    }
    let sx = screen_rect.left() + (ndc.x * 0.5 + 0.5) * screen_rect.width();
    let sy = screen_rect.top() + (0.5 - ndc.y * 0.5) * screen_rect.height();
    Some(Pos2::new(sx, sy))
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a + ab * t;
    p.distance(proj)
}
