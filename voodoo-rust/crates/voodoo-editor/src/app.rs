use crate::assets::AssetRegistry;
use crate::egui_rhi::EguiRhiRenderer;
use crate::input::{CameraControlMode, FpsControllerState, KeyboardState};
use crate::ui::hierarchy::HierarchyUiState;
use crate::ui::node_canvas::NodeCanvasState;
use crate::ui::viewport::draw_render_debugger;
use glam::{EulerRot, Mat4, Quat, Vec3};
use voodoo_core::{
    Aabb, EntityId, KinematicCollider, KinematicRole, LightData, LightKind, MeshId,
    ProjectionMode, ReflectionProbeData, Scene, Transform, VertexAnimMode,
};
use voodoo_gltf::{
    AnimationClip, BlockingVolumesDocument, GeometryBucket, PbrMaterialAsset, RgbColorJson,
    VolumeJson, VolumePhysicsJson, build_blocking_volumes_document, build_morph_to_target,
    create_box, create_capsule, create_cone, create_cylinder, create_icosphere, create_pbr_sphere,
    create_plane, create_sprite_quad, create_terrain_grid, create_torus, create_torus_knot,
    export_blocking_volumes_json, import_blocking_volumes_json, load_glb_bytes,
    terrain_entry_to_geometry,
};
use voodoo_graph::{EngineScriptHost, EventKind, ScriptVm};
use voodoo_net::{NetEmitMask, NetTransport, NetworkSession, ReplicationPacket};
use voodoo_physics::{BodyDesc, BodyShape, MotionType, PhysicsWorld};
use voodoo_render::{VoodooRenderer, RenderSettings};
use voodoo_rhi::{CullModeKind, RhiDevice};
use std::collections::HashMap;

struct AppScriptHost<'a> {
    scene: &'a mut Scene,
    physics: &'a mut PhysicsWorld,
    renderer: &'a mut VoodooRenderer,
    rhi: &'a mut dyn RhiDevice,
    imported_animations: &'a mut Vec<(AnimationClip, Vec<EntityId>)>,
    mesh_hull_points: &'a mut HashMap<MeshId, Vec<[f32; 3]>>,
    mesh_buckets: &'a mut HashMap<MeshId, GeometryBucket>,
    assets: &'a AssetRegistry,
    net: &'a mut NetworkSession,
    camera_mode: &'a mut CameraControlMode,
    ortho_height: &'a mut f32,
    dt: f32,
}

impl<'a> AppScriptHost<'a> {
    fn spawn_glb_internal(
        &mut self,
        asset_path: &str,
        name: &str,
        pos: Vec3,
        rot_deg: Vec3,
        scale: Vec3,
    ) -> usize {
        let Some(bytes) = self.assets.read_bytes(asset_path) else {
            log::warn!("[VisualScript] Asset not found in assets/: {asset_path}");
            return 0;
        };
        let Ok(imported) = load_glb_bytes(&bytes) else {
            log::warn!("[VisualScript] Failed to decode glTF/GLB: {asset_path}");
            return 0;
        };

        let mat_ids: Vec<_> = imported
            .materials
            .iter()
            .map(|m| self.renderer.push_material(self.rhi, m))
            .collect();
        let mesh_ids: Vec<_> = imported
            .meshes
            .iter()
            .map(|m| {
                let id = self.renderer.geometry.push_geometry(&m.geometry);
                let pts: Vec<[f32; 3]> = m.geometry.vertices.iter().map(|v| v.position).collect();
                self.mesh_hull_points.insert(id, pts);
                self.mesh_buckets.insert(id, m.geometry.clone());
                id
            })
            .collect();

        let root_rot = Quat::from_euler(
            EulerRot::XYZ,
            rot_deg.x.to_radians(),
            rot_deg.y.to_radians(),
            rot_deg.z.to_radians(),
        );
        let mut node_entities: Vec<Option<EntityId>> = vec![None; imported.nodes.len()];
        let mut root_eid: Option<EntityId> = None;

        for (idx, node) in imported.nodes.iter().enumerate() {
            let parent_eid = node
                .parent
                .and_then(|p| node_entities.get(p).copied().flatten());
            let mut tr = node.transform;
            let entity_name = if parent_eid.is_none() && !name.is_empty() {
                tr.translation += pos;
                tr.rotation = (root_rot * tr.rotation).normalize();
                tr.scale *= scale;
                name.to_string()
            } else {
                node.name.clone()
            };

            let eid = self.scene.spawn_entity(entity_name, tr, parent_eid);
            if root_eid.is_none() {
                root_eid = Some(eid);
            }
            node_entities[idx] = Some(eid);
            for &mi in &node.mesh_indices {
                let mesh_id = mesh_ids[mi];
                let mat_id = mat_ids[imported.meshes[mi].material_index.min(mat_ids.len() - 1)];
                let bounds = imported.meshes[mi].geometry.bounds;
                self.scene.attach_mesh(eid, mesh_id, mat_id, bounds);
            }
        }

        let resolved_entities: Vec<EntityId> = node_entities
            .into_iter()
            .map(|e| e.unwrap_or_default())
            .collect();
        for l in imported.lights {
            self.scene.lights.insert(l);
        }
        for clip in imported.animations {
            self.imported_animations
                .push((clip, resolved_entities.clone()));
        }

        root_eid
            .and_then(|eid| self.scene.transforms.slot_of(eid))
            .unwrap_or(0)
    }
}

impl<'a> EngineScriptHost for AppScriptHost<'a> {
    fn time_sec(&self) -> f32 {
        self.scene.time_sec
    }
    fn delta_time(&self) -> f32 {
        self.dt
    }

    fn get_scene_object(&self, name: &str) -> (usize, bool) {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed == "*" {
            return (0, !self.scene.transforms.is_empty());
        }
        if let Some(eid) = self.scene.find_entity_by_name(trimmed) {
            if let Some(slot) = self.scene.transforms.slot_of(eid) {
                return (slot, true);
            }
        }
        (0, false)
    }

    fn get_entity_count(&self) -> usize {
        self.scene.transforms.len()
    }

    fn get_position(&self, slot: usize) -> Vec3 {
        if slot >= self.scene.transforms.len() {
            return Vec3::ZERO;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.scene
            .transforms
            .local(eid)
            .map(|t| t.translation)
            .unwrap_or(Vec3::ZERO)
    }

    fn get_rotation_euler(&self, slot: usize) -> (Vec3, Vec3) {
        if slot >= self.scene.transforms.len() {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let Some(tr) = self.scene.transforms.local(eid) else {
            return (Vec3::ZERO, Vec3::ZERO);
        };
        let (rx, ry, rz) = tr.rotation.to_euler(EulerRot::XYZ);
        let rad = Vec3::new(rx, ry, rz);
        let deg = Vec3::new(rx.to_degrees(), ry.to_degrees(), rz.to_degrees());
        (deg, rad)
    }

    fn get_scale(&self, slot: usize) -> Vec3 {
        if slot >= self.scene.transforms.len() {
            return Vec3::ONE;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.scene
            .transforms
            .local(eid)
            .map(|t| t.scale)
            .unwrap_or(Vec3::ONE)
    }

    fn get_camera_position(&self) -> Vec3 {
        self.scene.camera.position
    }

    fn get_sun_intensity(&self) -> f32 {
        self.scene
            .lights
            .iter()
            .next()
            .map(|(_, l)| l.intensity)
            .unwrap_or(4.5)
    }

    fn set_position(&mut self, slot: usize, pos: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation = pos;
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn translate_entity(&mut self, slot: usize, delta: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation += delta;
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn rotate_entity(&mut self, slot: usize, axis: Vec3, angle_rad: f32) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            let n = axis.normalize_or_zero();
            if n.length_squared() > 1e-6 {
                tr.rotation = (Quat::from_axis_angle(n, angle_rad) * tr.rotation).normalize();
                self.scene.transforms.set_local(eid, tr);
            }
        }
    }

    fn set_rotation_euler(&mut self, slot: usize, deg: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.rotation = Quat::from_euler(
                EulerRot::XYZ,
                deg.x.to_radians(),
                deg.y.to_radians(),
                deg.z.to_radians(),
            );
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn rotate_euler(&mut self, slot: usize, delta_deg: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            let dq = Quat::from_euler(
                EulerRot::XYZ,
                delta_deg.x.to_radians(),
                delta_deg.y.to_radians(),
                delta_deg.z.to_radians(),
            );
            tr.rotation = (dq * tr.rotation).normalize();
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn look_at(&mut self, slot: usize, target: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            let forward = (target - tr.translation).normalize_or_zero();
            if forward.length_squared() > 1e-6 {
                let mat = Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y).inverse();
                let (_, rot, _) = mat.to_scale_rotation_translation();
                tr.rotation = rot.normalize();
                self.scene.transforms.set_local(eid, tr);
            }
        }
    }

    fn set_scale(&mut self, slot: usize, scale: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.scale = scale;
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn scale_entity(&mut self, slot: usize, factor: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.scale *= factor;
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn add_scale(&mut self, slot: usize, delta: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.scale = (tr.scale + delta).max(Vec3::splat(0.01));
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn despawn_entity(&mut self, slot: usize) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.scene.despawn_entity(eid);
    }

    fn add_mesh(
        &mut self,
        name: &str,
        source: &str,
        pos: Vec3,
        rot_deg: Vec3,
        scale: Vec3,
        color: Vec3,
        metallic: f32,
        roughness: f32,
    ) -> usize {
        let lower = source.trim().to_ascii_lowercase();
        if lower.ends_with(".glb") || lower.ends_with(".gltf") {
            return self.spawn_glb_internal(source, name, pos, rot_deg, scale);
        }
        if lower.ends_with(".json") {
            return self.add_json_terrain(source, pos, true);
        }

        let bucket = match lower.as_str() {
            "sphere" | "pbr_sphere" => create_pbr_sphere(1.0, 24, 36),
            "plane" | "quad" => create_plane(10.0, 8),
            "sprite_quad" | "sprite" => create_sprite_quad(1.5, 1.5),
            "torus" | "ring" => create_torus(1.15, 0.36, 32, 18),
            "torus_knot" | "knot" => create_torus_knot(3, 5, 0.45, 0.22, 64, 16),
            "cylinder" => create_cylinder(0.65, 0.65, 2.0, 28),
            "cone" => create_cone(0.85, 2.0, 28),
            "capsule" => create_capsule(0.55, 0.85, 14, 24),
            "icosphere" | "ico" => create_icosphere(1.0, 2),
            "terrain" | "terrain_grid" => create_terrain_grid(14.0, 24, 2.5, 1.0),
            _ => create_box(Vec3::splat(0.75)),
        };

        let bounds = bucket.bounds;
        let hull_pts: Vec<[f32; 3]> = bucket.vertices.iter().map(|v| v.position).collect();
        let mesh_id = self.renderer.geometry.push_geometry(&bucket);
        self.mesh_hull_points.insert(mesh_id, hull_pts);
        self.mesh_buckets.insert(mesh_id, bucket);

        let mat_id = self.renderer.push_material(
            self.rhi,
            &PbrMaterialAsset {
                name: format!("{name}_Mat"),
                base_color: [color.x, color.y, color.z, 1.0],
                metallic: metallic.clamp(0.0, 1.0),
                roughness: roughness.clamp(0.04, 1.0),
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let entity_name = if name.trim().is_empty() {
            format!("Mesh_{}", self.scene.entities.len())
        } else {
            name.trim().to_string()
        };
        let tr = Transform {
            translation: pos,
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                rot_deg.x.to_radians(),
                rot_deg.y.to_radians(),
                rot_deg.z.to_radians(),
            ),
            scale,
        };
        let eid = self.scene.spawn_entity(entity_name, tr, None);
        self.scene.attach_mesh(eid, mesh_id, mat_id, bounds);
        self.scene.transforms.slot_of(eid).unwrap_or(0)
    }

    fn add_glb(
        &mut self,
        asset_path: &str,
        name: &str,
        pos: Vec3,
        rot_deg: Vec3,
        scale: Vec3,
    ) -> usize {
        self.spawn_glb_internal(asset_path, name, pos, rot_deg, scale)
    }

    fn add_json_terrain(
        &mut self,
        asset_path: &str,
        pos: Vec3,
        convex_hull_collider: bool,
    ) -> usize {
        let Some(json_str) = self.assets.read_text(asset_path) else {
            log::warn!("[VisualScript] Terrain JSON not found in assets/: {asset_path}");
            return 0;
        };
        let Ok(mut doc) = import_blocking_volumes_json(&json_str) else {
            log::warn!("[VisualScript] Invalid blocking-volumes-v1 JSON: {asset_path}");
            return 0;
        };
        for t in &mut doc.terrains {
            t.position[0] += pos.x;
            t.position[1] += pos.y;
            t.position[2] += pos.z;
        }
        for v in &mut doc.volumes {
            v.position[0] += pos.x;
            v.position[1] += pos.y;
            v.position[2] += pos.z;
            if convex_hull_collider {
                v.physics.enabled = true;
            }
        }
        spawn_blocking_volumes_document(
            self.rhi,
            self.renderer,
            self.scene,
            self.physics,
            self.mesh_hull_points,
            &doc,
        )
    }

    fn add_volumetric_light(
        &mut self,
        kind: u32,
        pos: Vec3,
        dir: Vec3,
        color: Vec3,
        intensity: f32,
        range: f32,
        scattering: f32,
        casts_shadows: bool,
    ) {
        let parsed_kind = match kind {
            0 => LightKind::Directional,
            1 => LightKind::Point,
            _ => LightKind::Spot,
        };
        self.scene.lights.insert(LightData {
            kind: parsed_kind,
            position: pos,
            direction: dir.normalize_or_zero(),
            color,
            intensity: intensity.max(0.0),
            range: range.max(0.5),
            inner_cone_cos: 0.92,
            outer_cone_cos: 0.78,
            casts_shadows,
            volumetric_scattering: scattering.max(0.0),
        });
    }

    fn add_reflection_probe(
        &mut self,
        pos: Vec3,
        extents: Vec3,
        intensity: f32,
        parallax_corrected: bool,
    ) {
        self.scene.probes.insert(ReflectionProbeData {
            position: pos,
            box_extents: extents.max(Vec3::splat(1.0)),
            intensity: intensity.max(0.0),
            parallax_corrected,
        });
    }

    fn set_vertex_anim(&mut self, slot: usize, mode: u32, speed: f32, amp: f32, freq: f32) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let parsed = match mode {
            1 => VertexAnimMode::Wave,
            2 => VertexAnimMode::Tornado,
            3 => VertexAnimMode::Pulse,
            4 => VertexAnimMode::FlagFlutter,
            5 => VertexAnimMode::MorphTarget,
            _ => VertexAnimMode::None,
        };
        for inst in &mut self.scene.instances {
            if inst.entity == eid {
                inst.vertex_anim.mode = parsed;
                inst.vertex_anim.speed = speed;
                inst.vertex_anim.amplitude = amp;
                inst.vertex_anim.frequency = freq;
            }
        }
    }

    fn set_morph_weight(&mut self, slot: usize, weight: f32) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        for inst in &mut self.scene.instances {
            if inst.entity == eid {
                inst.vertex_anim.morph_weight = weight.clamp(0.0, 1.0);
                if inst.vertex_anim.morph_base_vertex >= 0 {
                    inst.vertex_anim.mode = VertexAnimMode::MorphTarget;
                }
            }
        }
    }

    fn apply_impulse(&mut self, slot: usize, impulse: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.physics.apply_impulse(eid, impulse);
    }

    fn add_convex_hull_collider(
        &mut self,
        slot: usize,
        motion: u32,
        mass: f32,
        restitution: f32,
    ) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let tr = self.scene.transforms.local(eid).unwrap_or_default();
        let points = self
            .scene
            .instances
            .iter()
            .find(|i| i.entity == eid)
            .and_then(|i| self.mesh_hull_points.get(&i.mesh))
            .cloned()
            .unwrap_or_else(|| {
                vec![
                    [-0.5, -0.5, -0.5],
                    [0.5, -0.5, -0.5],
                    [0.5, 0.5, -0.5],
                    [-0.5, 0.5, -0.5],
                    [-0.5, -0.5, 0.5],
                    [0.5, -0.5, 0.5],
                    [0.5, 0.5, 0.5],
                    [-0.5, 0.5, 0.5],
                ]
            });
        let motion_ty = match motion {
            0 => MotionType::Static,
            1 => MotionType::Kinematic,
            _ => MotionType::Dynamic,
        };
        self.physics.add_body(
            eid,
            tr,
            BodyDesc {
                shape: BodyShape::ConvexHull {
                    points,
                    max_convex_radius: 0.05,
                },
                motion: motion_ty,
                mass: mass.max(0.1),
                restitution: restitution.clamp(0.0, 1.0),
            },
        );
    }

    fn physics_switch_to_kinematic(&mut self, slot: usize) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.physics.switch_to_kinematic(eid);
    }

    fn physics_switch_to_rigidbody(&mut self, slot: usize) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(tr) = self.scene.transforms.local(eid) {
            self.physics
                .set_body_transform(eid, tr.translation, tr.rotation);
        }
        self.physics.switch_to_rigidbody(eid);
    }

    fn physics_switch_to_static(&mut self, slot: usize) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(tr) = self.scene.transforms.local(eid) {
            self.physics
                .set_body_transform(eid, tr.translation, tr.rotation);
        }
        self.physics.switch_to_static(eid);
    }

    fn physics_move_kinematic(&mut self, slot: usize, pos: Vec3, euler_deg: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let rot = Quat::from_euler(
            EulerRot::XYZ,
            euler_deg.x.to_radians(),
            euler_deg.y.to_radians(),
            euler_deg.z.to_radians(),
        );
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation = pos;
            tr.rotation = rot;
            self.scene.transforms.set_local(eid, tr);
        }
        self.physics.move_kinematic(eid, pos, rot, self.dt);
    }

    fn physics_get_motion(&self, slot: usize) -> (u32, bool, bool) {
        if slot >= self.scene.transforms.len() {
            return (0, false, false);
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        match self.physics.motion_type(eid) {
            Some(MotionType::Kinematic) => (1, true, false),
            Some(MotionType::Dynamic) => (2, false, true),
            _ => (0, false, false),
        }
    }

    fn add_kinematic_box(&mut self, slot: usize, role: u32, half_extents: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let tr = self.scene.transforms.local(eid).unwrap_or_default();
        let tag = self
            .scene
            .entities
            .get(eid)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| format!("Kinematic_{slot}"));
        let role_enum = match role {
            1 => KinematicRole::TriggerZone,
            2 => KinematicRole::Mover,
            _ => KinematicRole::StaticBlocker,
        };
        let layer = match role_enum {
            KinematicRole::StaticBlocker => 0x1,
            KinematicRole::Mover => 0x2,
            KinematicRole::TriggerZone => 0x4,
        };
        self.scene.kinematic.remove_by_entity(eid);
        self.scene.kinematic.register(KinematicCollider {
            entity: Some(eid),
            tag,
            center: tr.translation,
            half_extents: half_extents.abs().max(Vec3::splat(0.01)),
            role: role_enum,
            layer,
            mask: u32::MAX,
            enabled: true,
            grounded: false,
            step_height: if role_enum == KinematicRole::Mover {
                0.35
            } else {
                0.0
            },
            last_hit_normal: Vec3::ZERO,
        });
    }

    fn kinematic_move_and_slide(&mut self, slot: usize, delta: Vec3) -> (bool, bool) {
        if slot >= self.scene.transforms.len() {
            return (false, false);
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let Some(kid) = self.scene.kinematic.find_by_entity(eid) else {
            return (false, false);
        };
        let res = self.scene.kinematic.move_and_slide(kid, delta);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation = res.new_center;
            self.scene.transforms.set_local(eid, tr);
        }
        (res.grounded, res.hit_wall)
    }

    fn kinematic_raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> (bool, f32, Vec3) {
        if let Some(hit) = self
            .scene
            .kinematic
            .raycast_aabb(origin, dir, max_dist, u32::MAX, None)
        {
            (true, hit.distance, hit.point)
        } else {
            (false, max_dist, Vec3::ZERO)
        }
    }

    fn kinematic_overlap_check(
        &self,
        center: Vec3,
        half_extents: Vec3,
        mask: u32,
    ) -> (bool, usize) {
        let query = Aabb::from_center_half_extents(
            center,
            half_extents.abs().max(Vec3::splat(0.01)),
        );
        let effective_mask = if mask == 0 { u32::MAX } else { mask };
        let hits = self.scene.kinematic.overlap_aabb(query, effective_mask, None);
        (!hits.is_empty(), hits.len())
    }

    fn set_material(
        &mut self,
        slot: usize,
        color: Vec3,
        alpha: f32,
        metallic: f32,
        roughness: f32,
        emissive: Vec3,
    ) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mat_id) = self
            .scene
            .instances
            .iter()
            .find(|i| i.entity == eid)
            .map(|i| i.material)
        {
            self.renderer.update_material(
                self.rhi,
                mat_id,
                [
                    color.x.clamp(0.0, 1.0),
                    color.y.clamp(0.0, 1.0),
                    color.z.clamp(0.0, 1.0),
                    alpha.clamp(0.0, 1.0),
                ],
                metallic,
                roughness,
                [
                    emissive.x.max(0.0),
                    emissive.y.max(0.0),
                    emissive.z.max(0.0),
                ],
            );
        }
    }

    fn attach_morph_target(&mut self, slot: usize, target_shape: &str) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let Some(mesh_id) = self
            .scene
            .instances
            .iter()
            .find(|i| i.entity == eid)
            .map(|i| i.mesh)
        else {
            return;
        };
        let lower = target_shape.trim().to_ascii_lowercase();
        let target_bucket = match lower.as_str() {
            "sphere" | "pbr_sphere" => create_pbr_sphere(1.0, 24, 36),
            "box" | "cube" => create_box(Vec3::splat(0.85)),
            "torus" | "ring" => create_torus(1.15, 0.36, 32, 18),
            "cylinder" => create_cylinder(0.65, 0.65, 2.0, 28),
            "cone" => create_cone(0.85, 2.0, 28),
            "capsule" => create_capsule(0.55, 0.85, 14, 24),
            "icosphere" | "ico" => create_icosphere(1.0, 2),
            _ => create_torus_knot(3, 5, 0.45, 0.22, 64, 16),
        };
        let fallback_src = create_pbr_sphere(1.0, 20, 28);
        let src = self.mesh_buckets.get(&mesh_id).unwrap_or(&fallback_src);
        let morphed = build_morph_to_target(src, &target_bucket);
        let morph_base = self.renderer.geometry.push_morph_target(&morphed);
        for inst in &mut self.scene.instances {
            if inst.entity == eid {
                inst.vertex_anim.morph_base_vertex = morph_base;
                inst.vertex_anim.mode = VertexAnimMode::MorphTarget;
            }
        }
    }

    fn set_camera_mode(&mut self, mode: u32, ortho_height: f32) {
        *self.camera_mode = match mode {
            1 => CameraControlMode::FirstPerson,
            2 => CameraControlMode::Ortho2D,
            _ => CameraControlMode::Orbit,
        };
        *self.ortho_height = ortho_height.max(1.0);
    }

    fn set_sprite_anim(
        &mut self,
        slot: usize,
        enabled: bool,
        cols: u32,
        rows: u32,
        start_frame: u32,
        frame_count: u32,
        fps: f32,
        flip_x: bool,
        billboard_y: bool,
    ) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        for inst in &mut self.scene.instances {
            if inst.entity == eid {
                inst.sprite.enabled = enabled;
                inst.sprite.cols = cols.max(1);
                inst.sprite.rows = rows.max(1);
                inst.sprite.start_frame = start_frame;
                inst.sprite.frame_count = frame_count.max(1);
                inst.sprite.fps = fps.max(0.0);
                inst.sprite.flip_x = flip_x;
                inst.sprite.billboard_y = billboard_y;
            }
        }
    }

    fn set_hiz_enabled(&mut self, enabled: bool) {
        self.renderer.settings.enable_hiz_occlusion = enabled;
    }
    fn set_ssr_enabled(&mut self, enabled: bool) {
        self.renderer.settings.enable_ssr = enabled;
    }
    fn set_contact_shadows_enabled(&mut self, enabled: bool) {
        self.renderer.settings.enable_contact_shadows = enabled;
    }
    fn set_bloom_enabled(&mut self, enabled: bool, strength: f32) {
        self.renderer.settings.enable_bloom = enabled;
        self.renderer.settings.bloom_strength = strength.clamp(0.0, 2.0);
    }
    fn set_planar_water(&mut self, enabled: bool, height: f32, speed: f32) {
        self.renderer.settings.enable_planar_water = enabled;
        if let Some(w) = self.scene.water.as_mut() {
            w.enabled = enabled;
            w.height = height;
            w.wave_speed = speed.max(0.0);
        }
    }
    fn set_cull_meshlet64(&mut self, meshlet64: bool) {
        self.renderer.settings.cull_mode = if meshlet64 {
            CullModeKind::Meshlet64
        } else {
            CullModeKind::LodBuckets
        };
    }

    fn set_sun_intensity(&mut self, intensity: f32) {
        if let Some((_, sun)) = self.scene.lights.iter_mut().next() {
            sun.intensity = intensity;
        }
    }
    fn set_pcss_softness(&mut self, softness: f32) {
        self.renderer.settings.pcss_softness = softness.clamp(0.1, 5.0);
    }
    fn set_water_height(&mut self, height: f32) {
        if let Some(w) = self.scene.water.as_mut() {
            w.height = height;
        }
    }
    fn set_water_wave_speed(&mut self, speed: f32) {
        if let Some(w) = self.scene.water.as_mut() {
            w.wave_speed = speed.max(0.0);
        }
    }
    fn set_bloom_strength(&mut self, strength: f32) {
        self.renderer.settings.bloom_strength = strength.clamp(0.0, 2.0);
    }
    fn set_exposure(&mut self, exposure: f32) {
        self.renderer.settings.exposure = exposure.clamp(0.1, 4.0);
    }
    fn set_camera_fov(&mut self, fov_deg: f32) {
        self.scene.camera.fov_y_rad = fov_deg.clamp(25.0, 115.0).to_radians();
    }
    fn send_impulse_rpc(&mut self, slot: usize, impulse: Vec3) {
        self.net.send_packet(&ReplicationPacket::ApplyImpulseRpc {
            entity_slot: slot as u32,
            impulse: impulse.to_array(),
        });
    }

    fn net_connect(&mut self, url: &str, room: &str) {
        self.net.connect(url, room);
    }

    fn net_get_peers(&self) -> (usize, bool) {
        (self.net.connected_peers(), self.net.is_connected())
    }

    fn net_activate_full_pos_rot(&mut self, slot: usize, enabled: bool, rate_hz: f32) {
        let mask = if enabled {
            NetEmitMask::POS_AND_ROT
        } else {
            NetEmitMask::NONE
        };
        self.net.set_entity_sync(slot as u32, mask, rate_hz);
    }

    fn net_set_entity_sync(
        &mut self,
        slot: usize,
        pos: bool,
        rot: bool,
        scale: bool,
        anim: bool,
        sprite: bool,
        material: bool,
        rate_hz: f32,
    ) {
        self.net.set_entity_sync_flags(
            slot as u32,
            pos,
            rot,
            scale,
            anim,
            sprite,
            material,
            rate_hz,
        );
    }

    fn net_emit_position(&mut self, slot: usize, pos: Vec3) {
        self.net.emit_position(slot as u32, pos.to_array());
    }

    fn net_emit_rotation(&mut self, slot: usize, euler_deg: Vec3) {
        let q = Quat::from_euler(
            EulerRot::XYZ,
            euler_deg.x.to_radians(),
            euler_deg.y.to_radians(),
            euler_deg.z.to_radians(),
        );
        self.net.emit_rotation(slot as u32, q.to_array());
    }

    fn net_emit_scale(&mut self, slot: usize, scale: Vec3) {
        self.net.emit_scale(slot as u32, scale.to_array());
    }

    fn net_emit_transform(&mut self, slot: usize, pos: Vec3, euler_deg: Vec3) {
        let q = Quat::from_euler(
            EulerRot::XYZ,
            euler_deg.x.to_radians(),
            euler_deg.y.to_radians(),
            euler_deg.z.to_radians(),
        );
        self.net
            .emit_transform(slot as u32, pos.to_array(), q.to_array());
    }

    fn net_emit_vertex_anim(
        &mut self,
        slot: usize,
        mode: u32,
        speed: f32,
        amp: f32,
        freq: f32,
        morph_weight: f32,
    ) {
        self.net
            .emit_vertex_anim(slot as u32, mode, speed, amp, freq, morph_weight);
    }

    fn net_emit_sprite_anim(
        &mut self,
        slot: usize,
        enabled: bool,
        start_frame: u32,
        frame_count: u32,
        fps: f32,
        flip_x: bool,
    ) {
        self.net
            .emit_sprite_anim(slot as u32, enabled, start_frame, frame_count, fps, flip_x);
    }

    fn net_emit_material(
        &mut self,
        slot: usize,
        color: Vec3,
        alpha: f32,
        metallic: f32,
        roughness: f32,
        emissive: Vec3,
    ) {
        self.net.emit_material(
            slot as u32,
            [
                color.x.clamp(0.0, 1.0),
                color.y.clamp(0.0, 1.0),
                color.z.clamp(0.0, 1.0),
                alpha.clamp(0.0, 1.0),
            ],
            metallic,
            roughness,
            [
                emissive.x.max(0.0),
                emissive.y.max(0.0),
                emissive.z.max(0.0),
            ],
        );
    }

    fn log_message(&mut self, label: &str, val: &str) {
        log::info!("[VisualScript] {label}: {val}");
    }
}

fn spawn_blocking_volumes_document(
    rhi: &mut dyn RhiDevice,
    renderer: &mut VoodooRenderer,
    scene: &mut Scene,
    physics: &mut PhysicsWorld,
    mesh_hull_points: &mut HashMap<MeshId, Vec<[f32; 3]>>,
    doc: &BlockingVolumesDocument,
) -> usize {
    let mut first_slot = 0usize;
    let mut first_set = false;

    for t in &doc.terrains {
        if let Some(old_t) = scene.find_entity_by_name(&t.name) {
            scene.despawn_entity(old_t);
        }
        let bucket = terrain_entry_to_geometry(t);
        let bounds = bucket.bounds;
        let pts: Vec<[f32; 3]> = bucket.vertices.iter().map(|v| v.position).collect();
        let mesh = renderer.geometry.push_geometry(&bucket);
        mesh_hull_points.insert(mesh, pts);

        let mat = renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: t.name.clone(),
                base_color: [0.18, 0.24, 0.22, 1.0],
                metallic: 0.08,
                roughness: 0.44,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let tr = Transform {
            translation: Vec3::from_array(t.position),
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                t.rotation_rad[0],
                t.rotation_rad[1],
                t.rotation_rad[2],
            ),
            scale: Vec3::ONE,
        };
        let eid = scene.spawn_entity(&t.name, tr, None);
        scene.attach_mesh(eid, mesh, mat, bounds);
        if !first_set {
            first_slot = scene.transforms.slot_of(eid).unwrap_or(0);
            first_set = true;
        }
    }

    for vol in &doc.volumes {
        if let Some(old_v) = scene.find_entity_by_name(&vol.name) {
            scene.despawn_entity(old_v);
        }
        let half = Vec3::from_array(vol.half_extents);
        let is_sphere = vol.physics.mesh_type.eq_ignore_ascii_case("Sphere");
        let bucket = if is_sphere {
            create_pbr_sphere(half.x.max(0.1), 20, 28)
        } else {
            create_box(half)
        };
        let bounds = bucket.bounds;
        let pts: Vec<[f32; 3]> = bucket.vertices.iter().map(|v| v.position).collect();
        let mesh = renderer.geometry.push_geometry(&bucket);
        mesh_hull_points.insert(mesh, pts);

        let alpha = if vol.is_blend { vol.blend_alpha } else { 1.0 };
        let mat = renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: vol.name.clone(),
                base_color: [
                    vol.ambient_color.r,
                    vol.ambient_color.g,
                    vol.ambient_color.b,
                    alpha,
                ],
                metallic: 0.18,
                roughness: 0.35,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: if vol.is_blend { 1.0 - alpha } else { 0.0 },
            },
        );
        let tr = Transform {
            translation: Vec3::from_array(vol.position),
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                vol.rotation_rad[0],
                vol.rotation_rad[1],
                vol.rotation_rad[2],
            ),
            scale: Vec3::from_array(vol.scale),
        };
        let eid = scene.spawn_entity(&vol.name, tr, None);
        scene.attach_mesh(eid, mesh, mat, bounds);

        if vol.physics.enabled {
            let shape = if is_sphere {
                BodyShape::Sphere {
                    radius: half.x.max(0.1),
                }
            } else {
                BodyShape::Box {
                    half_extents: half * Vec3::from_array(vol.scale),
                }
            };
            physics.add_body(
                eid,
                tr,
                BodyDesc {
                    shape,
                    motion: if vol.physics.mass > 0.0 {
                        MotionType::Dynamic
                    } else {
                        MotionType::Static
                    },
                    mass: vol.physics.mass.max(0.1),
                    restitution: 0.35,
                },
            );
        }
    }

    scene.update_transforms(0.0);
    first_slot
}

pub type AppTickHook = Box<dyn FnMut(&mut VoodooEditorApp, f32)>;
pub type AppGpuTickHook = Box<dyn FnMut(&mut VoodooEditorApp, &mut dyn RhiDevice, f32)>;
pub type AppHudHook = Box<dyn FnMut(&mut VoodooEditorApp, &egui::Context)>;

pub struct VoodooEditorApp {
    pub scene: Scene,
    pub physics: PhysicsWorld,
    pub renderer: VoodooRenderer,
    pub egui_ctx: egui::Context,
    pub egui_renderer: EguiRhiRenderer,
    pub script_vm: ScriptVm,
    pub node_canvas: NodeCanvasState,
    pub hierarchy: HierarchyUiState,
    pub assets: AssetRegistry,
    pub mesh_hull_points: HashMap<MeshId, Vec<[f32; 3]>>,
    pub mesh_buckets: HashMap<MeshId, GeometryBucket>,
    pub net: NetworkSession,
    pub imported_animations: Vec<(AnimationClip, Vec<EntityId>)>,
    pub keys: KeyboardState,
    pub camera_mode: CameraControlMode,
    pub fps: FpsControllerState,
    pub ortho_height: f32,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub camera_dist: f32,
    pub camera_target: Vec3,
    pub show_panels: bool,
    pub on_start_dispatched: bool,
    pub tick_hook: Option<AppTickHook>,
    pub gpu_tick_hook: Option<AppGpuTickHook>,
    pub hud_hook: Option<AppHudHook>,
}

impl VoodooEditorApp {
    pub fn new_blank(rhi: &mut dyn RhiDevice) -> Self {
        Self {
            scene: Scene::new(),
            physics: PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0)),
            renderer: VoodooRenderer::new(rhi),
            egui_ctx: egui::Context::default(),
            egui_renderer: EguiRhiRenderer::new(rhi),
            script_vm: ScriptVm::new(),
            node_canvas: NodeCanvasState::default(),
            hierarchy: HierarchyUiState::default(),
            assets: AssetRegistry::new(),
            mesh_hull_points: HashMap::new(),
            mesh_buckets: HashMap::new(),
            net: NetworkSession::new(),
            imported_animations: Vec::new(),
            keys: KeyboardState::default(),
            camera_mode: CameraControlMode::Orbit,
            fps: FpsControllerState::default(),
            ortho_height: 12.0,
            camera_yaw: 0.45,
            camera_pitch: -0.28,
            camera_dist: 13.5,
            camera_target: Vec3::new(0.0, 1.5, 0.0),
            show_panels: true,
            on_start_dispatched: false,
            tick_hook: None,
            gpu_tick_hook: None,
            hud_hook: None,
        }
    }

    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let mut app = Self::new_blank(rhi);

        let sphere_b = create_pbr_sphere(1.25, 32, 48);
        let box_b = create_box(Vec3::splat(0.75));
        let floor_b = create_plane(28.0, 16);

        let sphere_mesh = app.renderer.geometry.push_geometry(&sphere_b);
        let box_mesh = app.renderer.geometry.push_geometry(&box_b);
        let floor_mesh = app.renderer.geometry.push_geometry(&floor_b);

        app.mesh_hull_points.insert(
            sphere_mesh,
            sphere_b.vertices.iter().map(|v| v.position).collect(),
        );
        app.mesh_hull_points.insert(
            box_mesh,
            box_b.vertices.iter().map(|v| v.position).collect(),
        );
        app.mesh_hull_points.insert(
            floor_mesh,
            floor_b.vertices.iter().map(|v| v.position).collect(),
        );
        app.mesh_buckets.insert(sphere_mesh, sphere_b.clone());
        app.mesh_buckets.insert(box_mesh, box_b.clone());
        app.mesh_buckets.insert(floor_mesh, floor_b.clone());

        let chrome_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "PolishedChrome".into(),
                base_color: [0.88, 0.92, 0.98, 1.0],
                metallic: 0.95,
                roughness: 0.12,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let gold_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "BrushedGold".into(),
                base_color: [0.96, 0.76, 0.34, 1.0],
                metallic: 0.9,
                roughness: 0.24,
                emissive: [0.05, 0.02, 0.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let stone_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "DarkBasalt".into(),
                base_color: [0.16, 0.18, 0.22, 1.0],
                metallic: 0.08,
                roughness: 0.42,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let hero_tr = Transform::from_position(Vec3::new(0.0, 3.2, 0.0));
        let hero = app.scene.spawn_entity("HeroSphere", hero_tr, None);
        app.scene
            .attach_mesh(hero, sphere_mesh, chrome_mat, sphere_b.bounds);
        app.physics.add_body(
            hero,
            hero_tr,
            BodyDesc {
                shape: BodyShape::Sphere { radius: 1.25 },
                motion: MotionType::Dynamic,
                mass: 5.0,
                restitution: 0.65,
            },
        );

        for i in 0..4 {
            let angle = i as f32 * std::f32::consts::FRAC_PI_2;
            let tr = Transform::from_position(Vec3::new(
                angle.cos() * 4.5,
                2.5 + i as f32,
                angle.sin() * 4.5,
            ));
            let cube = app.scene.spawn_entity(format!("Monolith_{i}"), tr, None);
            app.scene
                .attach_mesh(cube, box_mesh, gold_mat, box_b.bounds);
            app.physics.add_body(
                cube,
                tr,
                BodyDesc {
                    shape: BodyShape::Box {
                        half_extents: Vec3::splat(0.75),
                    },
                    motion: MotionType::Dynamic,
                    mass: 2.0,
                    restitution: 0.45,
                },
            );
        }

        let ground_tr = Transform::from_position(Vec3::new(0.0, -0.2, 0.0));
        let ground = app.scene.spawn_entity("GroundStage", ground_tr, None);
        app.scene
            .attach_mesh(ground, floor_mesh, stone_mat, floor_b.bounds);

        app.hierarchy.selected_entity = Some(hero);
        app
    }

    pub fn import_glb(&mut self, rhi: &mut dyn RhiDevice, bytes: &[u8]) {
        let Ok(imported) = load_glb_bytes(bytes) else {
            return;
        };
        let mat_ids: Vec<_> = imported
            .materials
            .iter()
            .map(|m| self.renderer.push_material(rhi, m))
            .collect();
        let mesh_ids: Vec<_> = imported
            .meshes
            .iter()
            .map(|m| {
                let id = self.renderer.geometry.push_geometry(&m.geometry);
                self.mesh_hull_points.insert(
                    id,
                    m.geometry.vertices.iter().map(|v| v.position).collect(),
                );
                self.mesh_buckets.insert(id, m.geometry.clone());
                id
            })
            .collect();

        let mut node_entities: Vec<Option<EntityId>> = vec![None; imported.nodes.len()];
        for (idx, node) in imported.nodes.iter().enumerate() {
            let parent_eid = node
                .parent
                .and_then(|p| node_entities.get(p).copied().flatten());
            let eid = self.scene.spawn_entity(&node.name, node.transform, parent_eid);
            node_entities[idx] = Some(eid);
            for &mi in &node.mesh_indices {
                let mesh_id = mesh_ids[mi];
                let mat_id = mat_ids[imported.meshes[mi].material_index.min(mat_ids.len() - 1)];
                let bounds = imported.meshes[mi].geometry.bounds;
                self.scene.attach_mesh(eid, mesh_id, mat_id, bounds);
            }
        }
        let resolved_entities: Vec<EntityId> = node_entities
            .into_iter()
            .map(|e| e.unwrap_or_default())
            .collect();
        for l in imported.lights {
            self.scene.lights.insert(l);
        }
        for clip in imported.animations {
            self.imported_animations
                .push((clip, resolved_entities.clone()));
        }
    }

    pub fn update_and_render(
        &mut self,
        rhi: &mut dyn RhiDevice,
        dt: f32,
        raw_input: egui::RawInput,
    ) {
        if let Some(mut hook) = self.tick_hook.take() {
            hook(self, dt);
            self.tick_hook = Some(hook);
        }
        if let Some(mut ghook) = self.gpu_tick_hook.take() {
            ghook(self, rhi, dt);
            self.gpu_tick_hook = Some(ghook);
        }

        // Advance any imported .glb animation clips
        for (clip, node_entities) in &self.imported_animations {
            clip.sample(self.scene.time_sec, &mut self.scene.transforms, node_entities);
        }

        // 1. Physics & Visual Scripting VM tick
        let collisions = self.physics.step_and_sync(dt, &mut self.scene.transforms);
        let incoming_net = self.net.poll_packets();
        for pkt in &incoming_net {
            match pkt {
                ReplicationPacket::TransformSnapshot {
                    entity_slot,
                    pos,
                    rot,
                } => {
                    let slot = *entity_slot as usize;
                    if slot < self.scene.transforms.len() {
                        let eid = self.scene.transforms.entity_at_slot(slot);
                        if let Some(mut tr) = self.scene.transforms.local(eid) {
                            tr.translation = Vec3::from_array(*pos);
                            tr.rotation = Quat::from_array(*rot).normalize();
                            self.scene.transforms.set_local(eid, tr);
                        }
                    }
                }
                ReplicationPacket::PositionSync { entity_slot, pos } => {
                    let slot = *entity_slot as usize;
                    if slot < self.scene.transforms.len() {
                        let eid = self.scene.transforms.entity_at_slot(slot);
                        if let Some(mut tr) = self.scene.transforms.local(eid) {
                            tr.translation = Vec3::from_array(*pos);
                            self.scene.transforms.set_local(eid, tr);
                        }
                    }
                }
                ReplicationPacket::RotationSync { entity_slot, rot } => {
                    let slot = *entity_slot as usize;
                    if slot < self.scene.transforms.len() {
                        let eid = self.scene.transforms.entity_at_slot(slot);
                        if let Some(mut tr) = self.scene.transforms.local(eid) {
                            tr.rotation = Quat::from_array(*rot).normalize();
                            self.scene.transforms.set_local(eid, tr);
                        }
                    }
                }
                ReplicationPacket::ScaleSync { entity_slot, scale } => {
                    let slot = *entity_slot as usize;
                    if slot < self.scene.transforms.len() {
                        let eid = self.scene.transforms.entity_at_slot(slot);
                        if let Some(mut tr) = self.scene.transforms.local(eid) {
                            tr.scale = Vec3::from_array(*scale);
                            self.scene.transforms.set_local(eid, tr);
                        }
                    }
                }
                ReplicationPacket::VertexAnimSync {
                    entity_slot,
                    mode,
                    speed,
                    amplitude,
                    frequency,
                    morph_weight,
                } => {
                    let slot = *entity_slot as usize;
                    if slot < self.scene.transforms.len() {
                        let eid = self.scene.transforms.entity_at_slot(slot);
                        let parsed = match *mode {
                            1 => VertexAnimMode::Wave,
                            2 => VertexAnimMode::Tornado,
                            3 => VertexAnimMode::Pulse,
                            4 => VertexAnimMode::FlagFlutter,
                            5 => VertexAnimMode::MorphTarget,
                            _ => VertexAnimMode::None,
                        };
                        for inst in &mut self.scene.instances {
                            if inst.entity == eid {
                                inst.vertex_anim.mode = parsed;
                                inst.vertex_anim.speed = *speed;
                                inst.vertex_anim.amplitude = *amplitude;
                                inst.vertex_anim.frequency = *frequency;
                                inst.vertex_anim.morph_weight = morph_weight.clamp(0.0, 1.0);
                            }
                        }
                    }
                }
                ReplicationPacket::SpriteAnimSync {
                    entity_slot,
                    enabled,
                    start_frame,
                    frame_count,
                    fps,
                    flip_x,
                } => {
                    let slot = *entity_slot as usize;
                    if slot < self.scene.transforms.len() {
                        let eid = self.scene.transforms.entity_at_slot(slot);
                        for inst in &mut self.scene.instances {
                            if inst.entity == eid {
                                inst.sprite.enabled = *enabled;
                                inst.sprite.start_frame = *start_frame;
                                inst.sprite.frame_count = (*frame_count).max(1);
                                inst.sprite.fps = fps.max(0.0);
                                inst.sprite.flip_x = *flip_x;
                            }
                        }
                    }
                }
                ReplicationPacket::MaterialSync {
                    entity_slot,
                    base_color,
                    metallic,
                    roughness,
                    emissive,
                } => {
                    let slot = *entity_slot as usize;
                    if slot < self.scene.transforms.len() {
                        let eid = self.scene.transforms.entity_at_slot(slot);
                        if let Some(mat_id) = self
                            .scene
                            .instances
                            .iter()
                            .find(|i| i.entity == eid)
                            .map(|i| i.material)
                        {
                            self.renderer.update_material(
                                rhi,
                                mat_id,
                                *base_color,
                                *metallic,
                                *roughness,
                                *emissive,
                            );
                        }
                    }
                }
                ReplicationPacket::ApplyImpulseRpc {
                    entity_slot,
                    impulse,
                } => {
                    let slot = *entity_slot as usize;
                    if slot < self.scene.transforms.len() {
                        let eid = self.scene.transforms.entity_at_slot(slot);
                        self.physics.apply_impulse(eid, Vec3::from_array(*impulse));
                    }
                }
            }
        }

        if self.node_canvas.script_running {
            let mut host = AppScriptHost {
                scene: &mut self.scene,
                physics: &mut self.physics,
                renderer: &mut self.renderer,
                rhi,
                imported_animations: &mut self.imported_animations,
                mesh_hull_points: &mut self.mesh_hull_points,
                mesh_buckets: &mut self.mesh_buckets,
                assets: &self.assets,
                net: &mut self.net,
                camera_mode: &mut self.camera_mode,
                ortho_height: &mut self.ortho_height,
                dt,
            };
            if !self.on_start_dispatched {
                self.script_vm.execute(
                    &self.node_canvas.compiled_script,
                    EventKind::OnStart,
                    &mut host,
                );
                self.on_start_dispatched = true;
            }
            self.script_vm.execute(
                &self.node_canvas.compiled_script,
                EventKind::OnTick,
                &mut host,
            );
            if !collisions.is_empty() {
                self.script_vm.execute(
                    &self.node_canvas.compiled_script,
                    EventKind::OnCollision,
                    &mut host,
                );
            }
            if !incoming_net.is_empty() {
                self.script_vm.execute(
                    &self.node_canvas.compiled_script,
                    EventKind::OnNetEvent,
                    &mut host,
                );
            }
        }
        self.scene.update_transforms(dt);

        // 1b. Emit dirty per-channel deltas for synced network entities
        for (slot_u32, _) in self.net.tracked_slots() {
            let slot = slot_u32 as usize;
            if slot >= self.scene.transforms.len() {
                continue;
            }
            let eid = self.scene.transforms.entity_at_slot(slot);
            let Some(tr) = self.scene.transforms.local(eid) else {
                continue;
            };
            let inst_opt = self.scene.instances.iter().find(|i| i.entity == eid);
            let anim = inst_opt.map(|i| {
                (
                    i.vertex_anim.mode as u32,
                    i.vertex_anim.speed,
                    i.vertex_anim.amplitude,
                    i.vertex_anim.frequency,
                    i.vertex_anim.morph_weight,
                )
            });
            let sprite = inst_opt.map(|i| {
                (
                    i.sprite.enabled,
                    i.sprite.start_frame,
                    i.sprite.frame_count,
                    i.sprite.fps,
                    i.sprite.flip_x,
                )
            });
            let material = inst_opt.and_then(|i| self.renderer.material_snapshot(i.material));
            self.net.emit_tracked_deltas(
                slot_u32,
                dt,
                tr.translation.to_array(),
                tr.rotation.to_array(),
                tr.scale.to_array(),
                anim,
                sprite,
                material,
            );
        }

        // 2. Camera mode update (Orbit, FirstPerson, Ortho2D)
        let (w, h) = rhi.surface_size();
        self.scene.camera.aspect = w as f32 / h.max(1) as f32;
        match self.camera_mode {
            CameraControlMode::Orbit => {
                self.scene.camera.projection = ProjectionMode::Perspective;
                let dir = Vec3::new(
                    self.camera_pitch.cos() * self.camera_yaw.sin(),
                    self.camera_pitch.sin(),
                    self.camera_pitch.cos() * self.camera_yaw.cos(),
                )
                .normalize();
                self.scene.camera.position = self.camera_target - dir * self.camera_dist;
                self.scene.camera.forward = dir;
            }
            CameraControlMode::FirstPerson => {
                self.scene.camera.projection = ProjectionMode::Perspective;
                self.fps.step(dt, self.camera_yaw, &self.keys);
                let dir = Vec3::new(
                    self.camera_pitch.cos() * self.camera_yaw.sin(),
                    self.camera_pitch.sin(),
                    self.camera_pitch.cos() * self.camera_yaw.cos(),
                )
                .normalize();
                self.scene.camera.position = self.fps.eye_position();
                self.scene.camera.forward = dir;
            }
            CameraControlMode::Ortho2D => {
                self.scene.camera.projection = ProjectionMode::Orthographic;
                self.scene.camera.ortho_height = self.ortho_height;
                self.scene.camera.position =
                    self.camera_target + Vec3::new(0.0, 0.0, self.camera_dist.max(18.0));
                self.scene.camera.forward = Vec3::NEG_Z;
                self.scene.camera.up = Vec3::Y;
            }
        }

        // 3. Build pure-Rust egui UI
        let mut hud_hook = self.hud_hook.take();
        let full_output = self.egui_ctx.clone().run(raw_input, |ctx| {
            egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("VOODOO OF THE ENGINES");
                    ui.separator();
                    ui.checkbox(&mut self.show_panels, "Editor Panels");
                    ui.separator();
                    ui.label("Cam:");
                    if ui
                        .selectable_label(self.camera_mode == CameraControlMode::Orbit, "Orbit")
                        .clicked()
                    {
                        self.camera_mode = CameraControlMode::Orbit;
                    }
                    if ui
                        .selectable_label(self.camera_mode == CameraControlMode::FirstPerson, "FPS")
                        .clicked()
                    {
                        self.camera_mode = CameraControlMode::FirstPerson;
                    }
                    if ui
                        .selectable_label(self.camera_mode == CameraControlMode::Ortho2D, "Ortho2D")
                        .clicked()
                    {
                        self.camera_mode = CameraControlMode::Ortho2D;
                    }
                    ui.separator();
                    ui.label(format!("FPS: {:.0}", 1.0 / dt.max(0.001)));
                });
            });

            if self.show_panels {
                egui::SidePanel::left("hierarchy_panel")
                    .default_width(275.0)
                    .show(ctx, |ui| {
                        self.hierarchy.draw(
                            ui,
                            &mut self.scene,
                            &mut self.physics,
                            &mut self.net,
                        );
                    });

                egui::SidePanel::right("render_debug_panel")
                    .default_width(275.0)
                    .show(ctx, |ui| {
                        draw_render_debugger(
                            ui,
                            &mut self.renderer.settings,
                            &self.renderer.stats,
                        );
                    });

                egui::TopBottomPanel::bottom("node_graph_panel")
                    .default_height(285.0)
                    .resizable(true)
                    .show(ctx, |ui| {
                        self.node_canvas.draw(ui, &mut self.assets);
                    });
            }

            if let Some(ref mut h) = hud_hook {
                h(self, ctx);
            }
        });
        self.hud_hook = hud_hook;
        self.keys.clear_just_pressed();

        if self.hierarchy.pending_terrain_export {
            self.hierarchy.pending_terrain_export = false;
            let mut doc = build_blocking_volumes_document(
                self.hierarchy.terrain_preset,
                self.hierarchy.terrain_height_scale,
            );
            for (idx, inst) in self.scene.instances.iter().enumerate() {
                let Some(meta) = self.scene.entities.get(inst.entity) else {
                    continue;
                };
                if meta.name.contains("Terrain") || meta.name.contains("Ground") || meta.name == "Floor" {
                    continue;
                }
                let tr = self.scene.transforms.local(inst.entity).unwrap_or_default();
                let (rx, ry, rz) = tr.rotation.to_euler(EulerRot::XYZ);
                let r = inst.local_bounds.radius.max(0.5);
                doc.volumes.push(VolumeJson {
                    id: format!("vol_voodoo_{idx}"),
                    name: meta.name.clone(),
                    category: "solid".into(),
                    position: tr.translation.to_array(),
                    rotation_deg: [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()],
                    rotation_rad: [rx, ry, rz],
                    scale: tr.scale.to_array(),
                    half_extents: [r, r, r],
                    local_min: [-r, -r, -r],
                    local_max: [r, r, r],
                    ambient_color: RgbColorJson::default(),
                    is_blend: false,
                    blend_alpha: 0.5,
                    physics: VolumePhysicsJson::default(),
                });
            }
            doc.count = doc.volumes.len();
            match export_blocking_volumes_json(&doc) {
                Ok(json) => {
                    self.hierarchy.terrain_json = json;
                    self.hierarchy.terrain_status =
                        format!("Exported {} vols, {} terrains", doc.count, doc.terrain_count);
                }
                Err(e) => self.hierarchy.terrain_status = format!("Error: {e}"),
            }
        }

        if let Some(doc) = self.hierarchy.pending_terrain_spawn.take() {
            spawn_blocking_volumes_document(
                rhi,
                &mut self.renderer,
                &mut self.scene,
                &mut self.physics,
                &mut self.mesh_hull_points,
                &doc,
            );
        }

        // 4. Render 3D scene + egui overlay on single GPU command encoder
        let Ok(surface_view) = rhi.acquire_surface_view() else {
            return;
        };
        let mut encoder = rhi.create_command_encoder("VoodooFrame");
        self.renderer
            .render_frame(rhi, &self.scene, surface_view, encoder.as_mut());

        self.egui_renderer
            .update_textures(rhi, &full_output.textures_delta);
        let primitives = self
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        self.egui_renderer.render(
            rhi,
            encoder.as_mut(),
            surface_view,
            &primitives,
            [w, h],
            full_output.pixels_per_point,
        );

        rhi.submit_and_present(encoder, surface_view);
    }
}
