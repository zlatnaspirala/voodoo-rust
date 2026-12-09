use crate::bounds::BoundingSphere;
use crate::id::{EntityId, LightId, MaterialId, MeshId, ProbeId, SplatId};
use crate::kinematic::KinematicCustomSystem;
use crate::splat::SplatInstanceData;
use crate::transform::{Transform, TransformPool};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use slotmap::{SecondaryMap, SlotMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightKind {
    Directional = 0,
    Point = 1,
    Spot = 2,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LightData {
    pub kind: LightKind,
    pub position: Vec3,
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub range: f32,
    pub inner_cone_cos: f32,
    pub outer_cone_cos: f32,
    pub casts_shadows: bool,
    pub volumetric_scattering: f32,
}

impl Default for LightData {
    fn default() -> Self {
        Self {
            kind: LightKind::Directional,
            position: Vec3::new(0.0, 20.0, 0.0),
            direction: Vec3::new(-0.45, -0.82, -0.35).normalize(),
            color: Vec3::new(1.0, 0.96, 0.90),
            intensity: 4.5,
            range: 50.0,
            inner_cone_cos: 0.92,
            outer_cone_cos: 0.80,
            casts_shadows: true,
            volumetric_scattering: 0.35,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ReflectionProbeData {
    pub position: Vec3,
    pub box_extents: Vec3,
    pub intensity: f32,
    pub parallax_corrected: bool,
}

impl Default for ReflectionProbeData {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 2.5, 0.0),
            box_extents: Vec3::splat(25.0),
            intensity: 1.0,
            parallax_corrected: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WaterPlaneData {
    pub height: f32,
    pub size: f32,
    pub wave_scale: f32,
    pub wave_speed: f32,
    pub distortion: f32,
    pub shallow_color: Vec3,
    pub deep_color: Vec3,
    pub enabled: bool,
}

impl Default for WaterPlaneData {
    fn default() -> Self {
        Self {
            height: 0.0,
            size: 120.0,
            wave_scale: 0.28,
            wave_speed: 1.25,
            distortion: 0.045,
            shallow_color: Vec3::new(0.07, 0.34, 0.38),
            deep_color: Vec3::new(0.01, 0.08, 0.14),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VertexAnimMode {
    None = 0,
    Wave = 1,
    Tornado = 2,
    Pulse = 3,
    FlagFlutter = 4,
    MorphTarget = 5,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VertexAnimParams {
    pub mode: VertexAnimMode,
    pub speed: f32,
    pub amplitude: f32,
    pub frequency: f32,
    pub morph_weight: f32,
    pub morph_base_vertex: i32,
}

impl Default for VertexAnimParams {
    fn default() -> Self {
        Self {
            mode: VertexAnimMode::None,
            speed: 2.0,
            amplitude: 0.25,
            frequency: 2.5,
            morph_weight: 0.0,
            morph_base_vertex: -1,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpriteSheetAnim {
    pub enabled: bool,
    pub cols: u32,
    pub rows: u32,
    pub start_frame: u32,
    pub frame_count: u32,
    pub fps: f32,
    pub flip_x: bool,
    pub billboard_y: bool,
}

impl Default for SpriteSheetAnim {
    fn default() -> Self {
        Self {
            enabled: false,
            cols: 8,
            rows: 4,
            start_frame: 0,
            frame_count: 1,
            fps: 10.0,
            flip_x: false,
            billboard_y: false,
        }
    }
}

impl SpriteSheetAnim {
    /// Returns `[u_min, v_min, u_max, v_max]` UV sub-rectangle at `time_sec`.
    pub fn uv_rect(&self, time_sec: f32) -> [f32; 4] {
        if !self.enabled {
            return [0.0, 0.0, 1.0, 1.0];
        }
        let cols = self.cols.max(1);
        let rows = self.rows.max(1);
        let count = self.frame_count.max(1);
        let frame_off = if self.fps > 0.0 {
            ((time_sec.max(0.0) * self.fps).floor() as u32) % count
        } else {
            0
        };
        let frame = self.start_frame + frame_off;
        let col = frame % cols;
        let row = (frame / cols) % rows;
        let cw = 1.0 / cols as f32;
        let ch = 1.0 / rows as f32;
        let u0 = col as f32 * cw;
        let v0 = row as f32 * ch;
        let u1 = u0 + cw;
        let v1 = v0 + ch;
        if self.flip_x {
            [u1, v0, u0, v1]
        } else {
            [u0, v0, u1, v1]
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MeshInstanceData {
    pub entity: EntityId,
    pub mesh: MeshId,
    pub material: MaterialId,
    pub local_bounds: BoundingSphere,
    pub cast_shadows: bool,
    pub visible: bool,
    pub vertex_anim: VertexAnimParams,
    pub sprite: SpriteSheetAnim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectionMode {
    Perspective = 0,
    Orthographic = 1,
}

#[derive(Debug, Clone, Copy)]
pub struct CameraState {
    pub position: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub projection: ProjectionMode,
    pub fov_y_rad: f32,
    pub ortho_height: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 4.5, 12.0),
            forward: Vec3::new(0.0, -0.25, -1.0).normalize(),
            up: Vec3::Y,
            projection: ProjectionMode::Perspective,
            fov_y_rad: 60.0_f32.to_radians(),
            ortho_height: 12.0,
            aspect: 16.0 / 9.0,
            near: 0.1,
            far: 400.0,
        }
    }
}

impl CameraState {
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_to_rh(self.position, self.forward, self.up)
    }

    pub fn proj_matrix(&self) -> Mat4 {
        let aspect = self.aspect.max(0.01);
        match self.projection {
            ProjectionMode::Perspective => {
                Mat4::perspective_rh(self.fov_y_rad, aspect, self.near, self.far)
            }
            ProjectionMode::Orthographic => {
                let half_h = (self.ortho_height * 0.5).max(0.1);
                let half_w = half_h * aspect;
                Mat4::orthographic_rh(-half_w, half_w, -half_h, half_h, self.near, self.far)
            }
        }
    }

    pub fn view_proj(&self) -> Mat4 {
        self.proj_matrix() * self.view_matrix()
    }
}

#[derive(Debug, Clone)]
pub struct EntityMeta {
    pub name: String,
    pub active: bool,
}

/// Flat Scene container holding entities, SoA transforms, lightweight non-physics AABB
/// kinematic colliders (`kinematic`), render instances, lights, and probes.
pub struct Scene {
    pub entities: SlotMap<EntityId, EntityMeta>,
    pub transforms: TransformPool,
    /// Core non-physics custom AABB collision & slide solver (not Jolt/Ammo rigid-body physics).
    pub kinematic: KinematicCustomSystem,
    pub instances: Vec<MeshInstanceData>,
    pub splat_instances: Vec<SplatInstanceData>,
    pub lights: SlotMap<LightId, LightData>,
    pub probes: SlotMap<ProbeId, ReflectionProbeData>,
    pub water: Option<WaterPlaneData>,
    pub water_entity: Option<EntityId>,
    pub light_entities: SecondaryMap<EntityId, LightId>,
    pub light_stashed_intensity: SecondaryMap<EntityId, f32>,
    pub camera: CameraState,
    pub time_sec: f32,
    pub instances_dirty: bool,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

fn direction_to_quat(dir: Vec3) -> Quat {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return Quat::IDENTITY;
    }
    if d.dot(Vec3::NEG_Z) < -0.9999 {
        return Quat::from_rotation_y(std::f32::consts::PI);
    }
    Quat::from_rotation_arc(Vec3::NEG_Z, d)
}

impl Scene {
    pub fn new() -> Self {
        let mut scene = Self {
            entities: SlotMap::with_key(),
            transforms: TransformPool::new(),
            kinematic: KinematicCustomSystem::new(),
            instances: Vec::new(),
            splat_instances: Vec::new(),
            lights: SlotMap::with_key(),
            probes: SlotMap::with_key(),
            water: None,
            water_entity: None,
            light_entities: SecondaryMap::new(),
            light_stashed_intensity: SecondaryMap::new(),
            camera: CameraState::default(),
            time_sec: 0.0,
            instances_dirty: true,
        };
        scene.lights.insert(LightData::default());
        scene.probes.insert(ReflectionProbeData::default());
        scene
    }

    pub fn spawn_entity(
        &mut self,
        name: impl Into<String>,
        transform: Transform,
        parent: Option<EntityId>,
    ) -> EntityId {
        let id = self.entities.insert(EntityMeta {
            name: name.into(),
            active: true,
        });
        self.transforms.insert(id, transform, parent);
        self.instances_dirty = true;
        id
    }

    #[inline]
    pub fn parent(&self, id: EntityId) -> Option<EntityId> {
        self.transforms.parent(id)
    }

    pub fn set_parent(&mut self, id: EntityId, parent: Option<EntityId>) {
        self.transforms.set_parent(id, parent);
        self.instances_dirty = true;
    }

    pub fn children_of(&self, id: EntityId) -> Vec<EntityId> {
        self.transforms.children(id)
    }

    pub fn spawn_water_plane(&mut self, data: WaterPlaneData) -> EntityId {
        if let Some(eid) = self.water_entity {
            if let Some(meta) = self.entities.get_mut(eid) {
                meta.active = data.enabled;
                if let Some(mut tr) = self.transforms.local(eid) {
                    tr.translation.y = data.height;
                    self.transforms.set_local(eid, tr);
                }
                self.water = Some(data);
                return eid;
            }
        }
        let eid = self.spawn_entity(
            "PlanarWater",
            Transform::from_position(Vec3::new(0.0, data.height, 0.0)),
            None,
        );
        if let Some(meta) = self.entities.get_mut(eid) {
            meta.active = data.enabled;
        }
        self.water_entity = Some(eid);
        self.water = Some(data);
        eid
    }

    pub fn ensure_water_plane(&mut self) -> EntityId {
        if let Some(eid) = self.water_entity {
            if self.entities.contains_key(eid) {
                if self.water.is_none() {
                    self.water = Some(WaterPlaneData::default());
                }
                return eid;
            }
        }
        let data = self.water.unwrap_or_default();
        self.spawn_water_plane(data)
    }

    pub fn spawn_light(&mut self, name: impl Into<String>, light: LightData) -> EntityId {
        let tr = Transform {
            translation: light.position,
            rotation: direction_to_quat(light.direction),
            scale: Vec3::ONE,
        };
        let eid = self.spawn_entity(name, tr, None);
        let lid = self.lights.insert(light);
        self.light_entities.insert(eid, lid);
        eid
    }

    pub fn light_of_entity(&self, id: EntityId) -> Option<LightId> {
        self.light_entities.get(id).copied()
    }

    pub fn light_mut(&mut self, id: EntityId) -> Option<&mut LightData> {
        let lid = *self.light_entities.get(id)?;
        self.lights.get_mut(lid)
    }

    pub fn attach_mesh(
        &mut self,
        entity: EntityId,
        mesh: MeshId,
        material: MaterialId,
        local_bounds: BoundingSphere,
    ) {
        self.instances.push(MeshInstanceData {
            entity,
            mesh,
            material,
            local_bounds,
            cast_shadows: true,
            visible: true,
            vertex_anim: VertexAnimParams::default(),
            sprite: SpriteSheetAnim::default(),
        });
        self.instances_dirty = true;
    }

    pub fn attach_sprite(
        &mut self,
        entity: EntityId,
        mesh: MeshId,
        material: MaterialId,
        local_bounds: BoundingSphere,
        sprite: SpriteSheetAnim,
    ) {
        self.instances.push(MeshInstanceData {
            entity,
            mesh,
            material,
            local_bounds,
            cast_shadows: true,
            visible: true,
            vertex_anim: VertexAnimParams::default(),
            sprite,
        });
        self.instances_dirty = true;
    }

    pub fn attach_splat(
        &mut self,
        entity: EntityId,
        splat: SplatId,
        local_bounds: BoundingSphere,
    ) {
        self.splat_instances.push(SplatInstanceData {
            entity,
            splat,
            local_bounds,
            visible: true,
            splat_scale: 1.0,
            opacity_scale: 1.0,
        });
        self.instances_dirty = true;
    }

    pub fn despawn_entity(&mut self, id: EntityId) {
        self.entities.remove(id);
        self.transforms.remove(id);
        self.kinematic.remove_by_entity(id);
        self.instances.retain(|inst| inst.entity != id);
        self.splat_instances.retain(|inst| inst.entity != id);
        if self.water_entity == Some(id) {
            self.water_entity = None;
            self.water = None;
        }
        if let Some(lid) = self.light_entities.remove(id) {
            self.lights.remove(lid);
        }
        self.light_stashed_intensity.remove(id);
        self.instances_dirty = true;
    }

    pub fn find_entity_by_name(&self, name: &str) -> Option<EntityId> {
        self.entities
            .iter()
            .find_map(|(id, meta)| (meta.name == name).then_some(id))
    }

    pub fn update_transforms(&mut self, dt: f32) {
        self.time_sec += dt;
        self.transforms.propagate();
        if let (Some(eid), Some(water)) = (self.water_entity, self.water.as_mut()) {
            if let Some(meta) = self.entities.get(eid) {
                water.enabled = meta.active;
            }
            if let Some(tr) = self.transforms.local(eid) {
                water.height = tr.translation.y;
            }
        }
        for (eid, &lid) in &self.light_entities {
            if let (Some(meta), Some(tr), Some(light)) = (
                self.entities.get(eid),
                self.transforms.local(eid),
                self.lights.get_mut(lid),
            ) {
                light.position = tr.translation;
                let dir = (tr.rotation * Vec3::NEG_Z).normalize_or_zero();
                if dir.length_squared() > 1e-6 {
                    light.direction = dir;
                }
                if !meta.active {
                    if light.intensity > 0.0 {
                        self.light_stashed_intensity.insert(eid, light.intensity);
                        light.intensity = 0.0;
                    }
                } else if let Some(saved) = self.light_stashed_intensity.remove(eid) {
                    if light.intensity <= 0.0 {
                        light.intensity = saved;
                    }
                }
            }
        }
    }
}
