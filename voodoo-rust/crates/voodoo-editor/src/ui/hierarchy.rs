use glam::{EulerRot, Quat, Vec3};
use voodoo_core::{EntityId, LightData, LightKind, Scene, VertexAnimMode, WaterPlaneData};
use voodoo_gltf::{
    BlockingVolumesDocument, TerrainPreset, import_blocking_volumes_json,
};
use voodoo_net::{NetEmitMask, NetTransport, NetworkSession, ReplicationPacket};
use voodoo_physics::{MotionType, PhysicsWorld};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingSpawnKind {
    Cube,
    Sphere,
    PlanarWater,
}

pub struct HierarchyUiState {
    pub selected_entity: Option<EntityId>,
    pub signal_url: String,
    pub room_name: String,
    pub terrain_preset: TerrainPreset,
    pub terrain_height_scale: f32,
    pub terrain_json: String,
    pub terrain_status: String,
    pub pending_terrain_spawn: Option<BlockingVolumesDocument>,
    pub pending_terrain_export: bool,
    pub pending_spawn_object: Option<PendingSpawnKind>,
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
            terrain_preset: TerrainPreset::RollingHills,
            terrain_height_scale: 2.5,
            terrain_json: String::new(),
            terrain_status: String::new(),
            pending_terrain_spawn: None,
            pending_terrain_export: false,
            pending_spawn_object: None,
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
        sub_scripts: &std::collections::HashMap<EntityId, crate::project::SubScriptData>,
        hidden_entities: &std::collections::HashSet<EntityId>,
        imported_animations: &[(voodoo_gltf::AnimationClip, Vec<EntityId>)],
    ) {
        ui.heading("Scene Hierarchy (Flat SoA)");
        ui.label(format!(
            "Entities: {} | Instances: {}",
            scene.entities.len(),
            scene.instances.len()
        ));
        ui.horizontal_wrapped(|ui| {
            ui.label("+ Add:");
            if ui.small_button("Cube").clicked() {
                self.pending_spawn_object = Some(PendingSpawnKind::Cube);
            }
            if ui.small_button("Sphere").clicked() {
                self.pending_spawn_object = Some(PendingSpawnKind::Sphere);
            }
            if ui.small_button("Water").clicked() {
                let eid = scene.spawn_water_plane(WaterPlaneData::default());
                self.selected_entity = Some(eid);
                self.scene_modified = true;
            }
            if ui.small_button("Light").clicked() {
                let idx = scene.entities.len();
                let light = LightData {
                    kind: LightKind::Point,
                    position: Vec3::new(0.0, 4.0, 0.0),
                    intensity: 8.0,
                    range: 28.0,
                    casts_shadows: false,
                    ..Default::default()
                };
                let eid = scene.spawn_light(format!("Light_{idx}"), light);
                self.selected_entity = Some(eid);
                self.scene_modified = true;
            }
        });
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

            if let Some(slot) = scene.transforms.slot_of(eid) {
                let slot_u32 = slot as u32;
                let mut mask = net.entity_sync_mask(slot_u32);
                let prev_mask = mask;
                ui.separator();
                ui.label("WebRTC Net Emit Channels (20 Hz)");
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
        ui.heading("Terrain JSON (blocking-volumes-v1)");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("terrain_preset_cb")
                .selected_text(self.terrain_preset.label())
                .show_ui(ui, |ui| {
                    for &p in TerrainPreset::all() {
                        ui.selectable_value(&mut self.terrain_preset, p, p.label());
                    }
                });
            ui.add(
                egui::DragValue::new(&mut self.terrain_height_scale)
                    .speed(0.1)
                    .prefix("H:"),
            );
        });
        ui.horizontal(|ui| {
            if ui.button("Export JSON").clicked() {
                self.pending_terrain_export = true;
            }
            if ui.button("Import JSON").clicked() {
                match import_blocking_volumes_json(&self.terrain_json) {
                    Ok(doc) => {
                        if let Some(t) = doc.terrains.first() {
                            self.terrain_height_scale = t.height_scale;
                        }
                        self.terrain_status = format!(
                            "Loaded {} vols, {} terrains",
                            doc.volumes.len(),
                            doc.terrains.len()
                        );
                        self.pending_terrain_spawn = Some(doc);
                        self.scene_modified = true;
                    }
                    Err(e) => self.terrain_status = format!("Parse Error: {e}"),
                }
            }
        });
        if !self.terrain_status.is_empty() {
            ui.small(&self.terrain_status);
        }
        if !self.terrain_json.is_empty() {
            egui::ScrollArea::vertical().max_height(70.0).show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.terrain_json)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
            });
        }

        ui.separator();
        ui.heading("WebRTC Multiplayer");
        ui.label(format!("Physics: {}", physics.backend_name()));
        ui.text_edit_singleline(&mut self.signal_url);
        ui.text_edit_singleline(&mut self.room_name);
        ui.horizontal(|ui| {
            if ui.button("Connect Signaling").clicked() {
                net.connect(&self.signal_url, &self.room_name);
            }
            ui.label(format!("Peers: {}", net.connected_peers()));
        });
    }
}
