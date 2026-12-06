use glam::Vec3;
use voodoo_core::{EntityId, Scene, VertexAnimMode};
use voodoo_gltf::{
    BlockingVolumesDocument, TerrainPreset, build_blocking_volumes_document,
    export_blocking_volumes_json, import_blocking_volumes_json,
};
use voodoo_net::{NetEmitMask, NetTransport, NetworkSession, ReplicationPacket};
use voodoo_physics::{MotionType, PhysicsWorld};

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
    ) {
        ui.heading("Scene Hierarchy (Flat SoA)");
        ui.label(format!(
            "Entities: {} | Instances: {}",
            scene.entities.len(),
            scene.instances.len()
        ));
        ui.separator();

        egui::ScrollArea::vertical().max_height(145.0).show(ui, |ui| {
            let ids: Vec<(EntityId, String)> = scene
                .entities
                .iter()
                .map(|(id, m)| (id, m.name.clone()))
                .collect();
            for (id, name) in ids {
                let selected = self.selected_entity == Some(id);
                if ui.selectable_label(selected, &name).clicked() {
                    self.selected_entity = Some(id);
                }
            }
        });

        ui.separator();
        if let Some(eid) = self.selected_entity {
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
                if changed {
                    scene.transforms.set_local(eid, tr);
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
                        }
                        if ui
                            .selectable_label(cur_motion == MotionType::Static, "Static")
                            .clicked()
                        {
                            physics.set_body_transform(eid, tr.translation, tr.rotation);
                            physics.switch_to_static(eid);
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

            if let Some(inst) = scene.instances.iter_mut().find(|i| i.entity == eid) {
                ui.separator();
                ui.label("GPU Vertex Anim & MorphTo");
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut inst.vertex_anim.mode, VertexAnimMode::None, "None");
                    ui.selectable_value(&mut inst.vertex_anim.mode, VertexAnimMode::Wave, "Wave");
                    ui.selectable_value(
                        &mut inst.vertex_anim.mode,
                        VertexAnimMode::Tornado,
                        "Tornado",
                    );
                    ui.selectable_value(&mut inst.vertex_anim.mode, VertexAnimMode::Pulse, "Pulse");
                    ui.selectable_value(
                        &mut inst.vertex_anim.mode,
                        VertexAnimMode::FlagFlutter,
                        "Flag",
                    );
                    if inst.vertex_anim.morph_base_vertex >= 0 {
                        ui.selectable_value(
                            &mut inst.vertex_anim.mode,
                            VertexAnimMode::MorphTarget,
                            "MorphTo",
                        );
                    }
                });
                if inst.vertex_anim.mode != VertexAnimMode::None {
                    ui.add(egui::Slider::new(&mut inst.vertex_anim.speed, 0.0..=8.0).text("Speed"));
                    ui.add(
                        egui::Slider::new(&mut inst.vertex_anim.amplitude, 0.0..=1.5).text("Amp"),
                    );
                    ui.add(
                        egui::Slider::new(&mut inst.vertex_anim.frequency, 0.2..=8.0).text("Freq"),
                    );
                }
                if inst.vertex_anim.morph_base_vertex >= 0 {
                    ui.add(
                        egui::Slider::new(&mut inst.vertex_anim.morph_weight, 0.0..=1.0)
                            .text("MorphTo Weight"),
                    );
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
        ui.heading("Lights & Reflections");
        if let Some((_, sun)) = scene.lights.iter_mut().next() {
            ui.add(egui::Slider::new(&mut sun.intensity, 0.0..=15.0).text("Sun Intensity"));
            ui.add(egui::Slider::new(&mut sun.direction.x, -1.0..=1.0).text("Sun Dir X"));
            ui.add(egui::Slider::new(&mut sun.direction.z, -1.0..=1.0).text("Sun Dir Z"));
            sun.direction = sun.direction.normalize_or_zero();
        }
        if let Some(water) = scene.water.as_mut() {
            ui.checkbox(&mut water.enabled, "Planar Water Plane");
            ui.add(egui::Slider::new(&mut water.height, -5.0..=5.0).text("Water Y"));
            ui.add(egui::Slider::new(&mut water.wave_speed, 0.0..=4.0).text("Wave Speed"));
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
