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

/// Spatial audio source settings stored on a scene entity.
/// The outer radius is the edge of the spherical sound area; outside it the source is silent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSourceData {
    pub enabled: bool,
    pub clip_path: Option<String>,
    pub volume: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub rolloff: f32,
    pub looping: bool,
}

impl Default for AudioSourceData {
    fn default() -> Self {
        Self {
            enabled: true,
            clip_path: None,
            volume: 1.0,
            inner_radius: 1.0,
            outer_radius: 12.0,
            rolloff: 1.0,
            looping: false,
        }
    }
}

impl AudioSourceData {
    /// Calculate spatial gain for a listener distance and uniform world-space area scale.
    /// Gain remains at full volume inside the inner radius, fades smoothly, then becomes zero.
    #[inline]
    pub fn attenuation_gain(&self, listener_distance: f32, world_scale: f32) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        let scale = if world_scale.is_finite() { world_scale.abs().max(0.001) } else { 1.0 };
        let inner_radius = if self.inner_radius.is_finite() { self.inner_radius.max(0.0) } else { 0.0 };
        let outer_radius = if self.outer_radius.is_finite() {
            self.outer_radius.max(inner_radius + 0.001)
        } else {
            inner_radius + 0.001
        };
        let inner = inner_radius * scale;
        let outer = outer_radius * scale;
        let distance = if listener_distance.is_finite() { listener_distance.max(0.0) } else { outer };
        if distance <= inner {
            return if self.volume.is_finite() { self.volume.max(0.0) } else { 0.0 };
        }
        if distance >= outer {
            return 0.0;
        }
        let t = ((distance - inner) / (outer - inner)).clamp(0.0, 1.0);
        let smooth_fade = 1.0 - t * t * (3.0 - 2.0 * t);
        let volume = if self.volume.is_finite() { self.volume.max(0.0) } else { 0.0 };
        let rolloff = if self.rolloff.is_finite() { self.rolloff.clamp(0.05, 8.0) } else { 1.0 };
        volume * smooth_fade.powf(rolloff)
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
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

/// Controls when an off-screen scene camera refreshes its render target.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum CameraUpdateMode {
    EveryFrame,
    Interval { seconds: f32 },
    Manual,
}

impl Default for CameraUpdateMode {
    fn default() -> Self { Self::EveryFrame }
}

/// Camera component attached to a scene entity. Position and orientation come from the
/// entity's world transform; projection and target settings are stored here.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneCameraData {
    /// Stable project-local target name consumed by the renderer target manager.
    pub target: String,
    /// Requested off-screen output resolution; zero dimensions are clamped to one.
    pub width: u32,
    pub height: u32,
    pub projection: ProjectionMode,
    pub fov_y_rad: f32,
    pub ortho_height: f32,
    /// 0 means derive aspect from the target dimensions.
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    pub enabled: bool,
    pub update_mode: CameraUpdateMode,
}

impl Default for SceneCameraData {
    fn default() -> Self {
        Self {
            target: "camera_main".into(),
            width: 512,
            height: 512,
            projection: ProjectionMode::Perspective,
            fov_y_rad: 60.0_f32.to_radians(),
            ortho_height: 12.0,
            aspect: 0.0,
            near: 0.1,
            far: 400.0,
            enabled: true,
            update_mode: CameraUpdateMode::EveryFrame,
        }
    }
}

impl SceneCameraData {
    /// Build a render camera from the owning entity's world transform.
    pub fn camera_state(&self, world: Mat4, target_width: u32, target_height: u32) -> CameraState {
        let (_, rotation, position) = world.to_scale_rotation_translation();
        let aspect = if self.aspect.is_finite() && self.aspect > 0.0 {
            self.aspect
        } else {
            target_width.max(1) as f32 / target_height.max(1) as f32
        };
        CameraState {
            position,
            forward: (rotation * Vec3::NEG_Z).normalize_or_zero(),
            up: (rotation * Vec3::Y).normalize_or_zero(),
            projection: self.projection,
            fov_y_rad: self.fov_y_rad.clamp(0.01, std::f32::consts::PI - 0.01),
            ortho_height: self.ortho_height.max(0.01),
            aspect,
            near: self.near.max(0.001),
            far: self.far.max(self.near + 0.01),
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
    /// Audio sources keyed by their owning scene entity. Editor preview stays editor-only.
    pub audio_sources: SecondaryMap<EntityId, AudioSourceData>,
    pub camera: CameraState,
    /// Additional scene cameras, keyed by their owning entity.
    pub scene_cameras: SecondaryMap<EntityId, SceneCameraData>,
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
            audio_sources: SecondaryMap::new(),
            camera: CameraState::default(),
            scene_cameras: SecondaryMap::new(),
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

    pub fn attach_scene_camera(&mut self, entity: EntityId, camera: SceneCameraData) -> bool {
        if !self.entities.contains_key(entity) {
            return false;
        }
        self.scene_cameras.insert(entity, camera);
        true
    }

    pub fn scene_camera(&self, entity: EntityId) -> Option<&SceneCameraData> {
        self.scene_cameras.get(entity)
    }

    pub fn scene_camera_mut(&mut self, entity: EntityId) -> Option<&mut SceneCameraData> {
        self.scene_cameras.get_mut(entity)
    }

    pub fn spawn_audio_source(
        &mut self,
        name: impl Into<String>,
        transform: Transform,
        parent: Option<EntityId>,
        audio: AudioSourceData,
    ) -> EntityId {
        let eid = self.spawn_entity(name, transform, parent);
        self.audio_sources.insert(eid, audio);
        eid
    }

    #[inline]
    pub fn audio_source(&self, id: EntityId) -> Option<&AudioSourceData> {
        self.audio_sources.get(id)
    }

    #[inline]
    pub fn audio_source_mut(&mut self, id: EntityId) -> Option<&mut AudioSourceData> {
        self.audio_sources.get_mut(id)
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
        self.audio_sources.remove(id);
        self.scene_cameras.remove(id);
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

#[cfg(test)]
mod audio_source_tests {
    use super::AudioSourceData;

    #[test]
    fn audio_is_full_inside_inner_radius_and_silent_outside_outer_radius() {
        let audio = AudioSourceData::default();
        assert!((audio.attenuation_gain(0.5, 1.0) - 1.0).abs() < 1e-6);
        assert_eq!(audio.attenuation_gain(12.0, 1.0), 0.0);
        assert_eq!(audio.attenuation_gain(20.0, 1.0), 0.0);
    }

    #[test]
    fn audio_area_scale_changes_the_real_attenuation_distance() {
        let audio = AudioSourceData::default();
        assert!(audio.attenuation_gain(18.0, 2.0) > 0.0);
        assert_eq!(audio.attenuation_gain(24.0, 2.0), 0.0);
        assert_eq!(audio.attenuation_gain(12.0, 0.5), 0.0);
    }

    #[test]
    fn disabled_audio_source_is_silent() {
        let audio = AudioSourceData { enabled: false, ..AudioSourceData::default() };
        assert_eq!(audio.attenuation_gain(0.0, 1.0), 0.0);
    }
}

#[cfg(test)]
mod scene_camera_tests {
    use super::*;
    use crate::transform::Transform;

    #[test]
    fn scene_camera_uses_entity_world_transform_and_target_aspect() {
        let data = SceneCameraData::default();
        let world = Mat4::from_rotation_translation(
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(3.0, 2.0, 1.0),
        );
        let camera = data.camera_state(world, 1280, 720);
        assert!((camera.position - Vec3::new(3.0, 2.0, 1.0)).length() < 1e-5);
        assert!((camera.forward - Vec3::NEG_X).length() < 1e-5);
        assert!((camera.aspect - (16.0 / 9.0)).abs() < 1e-5);
    }

    #[test]
    fn scene_camera_component_is_removed_with_its_entity() {
        let mut scene = Scene::new();
        let entity = scene.spawn_entity("Camera", Transform::default(), None);
        assert!(scene.attach_scene_camera(entity, SceneCameraData::default()));
        assert!(scene.scene_camera(entity).is_some());
        scene.despawn_entity(entity);
        assert!(scene.scene_camera(entity).is_none());
    }

    #[test]
    fn scene_camera_rejects_unknown_entity() {
        let mut scene = Scene::new();
        let entity = scene.entities.insert(EntityMeta {
            name: "removed".into(),
            active: true,
        });
        scene.entities.remove(entity);
        assert!(!scene.attach_scene_camera(entity, SceneCameraData::default()));
    }
}
