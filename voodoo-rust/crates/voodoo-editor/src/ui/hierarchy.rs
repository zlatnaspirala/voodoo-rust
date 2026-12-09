use glam::{EulerRot, Quat, Vec3};
use voodoo_core::{EntityId, LightKind, MaterialId, Scene, VertexAnimMode};
use voodoo_render::VoodooRenderer;
use voodoo_rhi::RhiDevice;
use voodoo_gltf::{
    BlockingVolumesDocument, TerrainPreset,
};
use voodoo_net::{NetEmitMask, NetTransport, NetworkSession, ReplicationPacket};
use voodoo_physics::{MotionType, PhysicsWorld};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingSpawnKind {
    Cube,
    Sphere,
    PlanarWater,
}

fn draw_material_controls(
    ui: &mut egui::Ui,
    renderer: &mut VoodooRenderer,
    rhi: &mut dyn RhiDevice,
    material_id: MaterialId,
) -> bool {
    let Some((mut base_color, mut metallic, mut roughness, mut emissive)) =
        renderer.material_snapshot(material_id)
    else {
        ui.colored_label(egui::Color32::YELLOW, "Material slot is unavailable.");
        return false;
    };

    let mut changed = false;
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
}

impl Default for HierarchyUiState {
    fn default() -> Self {
        Self {
            selected_entity: None,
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
        rhi: &mut dyn RhiDevice,
        sub_scripts: &std::collections::HashMap<EntityId, crate::project::SubScriptData>,
        hidden_entities: &std::collections::HashSet<EntityId>,
        imported_animations: &[(voodoo_gltf::AnimationClip, Vec<EntityId>)],
        signaling_status: &str,
        signaling_log: &[String],
    ) {
        ui.heading("Scene Hierarchy (Flat SoA)");
        ui.label(format!(
            "Entities: {} | Meshes: {} | Splats: {}",
            scene.entities.len(),
            scene.instances.len(),
            scene.splat_instances.len()
        ));
        ui.separator();

        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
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
                }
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
                                material_changed |=
                                    draw_material_controls(ui, renderer, rhi, material_id);
                                if material_ids.len() > 1 && index + 1 < material_ids.len() {
                                    ui.separator();
                                }
                            }
                        }
                    });
                if material_changed {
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
        ui.horizontal(|ui| {
            ui.label("Multiplayer Server Log");
            if ui.button("Copy").on_hover_text("Copy all signaling output").clicked() {
                ui.ctx().copy_text(signaling_log.join("\n"));
            }
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if signaling_log.is_empty() {
                        ui.weak("No signaling output yet.");
                    } else {
                        for line in signaling_log {
                            ui.label(egui::RichText::new(line).monospace().size(11.0));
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
