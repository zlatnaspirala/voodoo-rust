use glam::Vec3;
use lord_core::{EntityId, Scene, VertexAnimMode};
use lord_gltf::{
    BlockingVolumesDocument, TerrainPreset, build_blocking_volumes_document,
    export_blocking_volumes_json, import_blocking_volumes_json,
};
use lord_net::{NetTransport, NetworkSession, ReplicationPacket};
use lord_physics::PhysicsWorld;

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
