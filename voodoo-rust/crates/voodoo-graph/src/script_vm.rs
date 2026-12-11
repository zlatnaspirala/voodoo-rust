use crate::script_bytecode::{CompiledProgram, EventKind, OpCode, Value};
use glam::{Vec2, Vec3, Vec4};

fn parse_components(text: &str, expected: usize) -> Option<Vec<f32>> {
    let trimmed = text.trim().trim_start_matches('(').trim_end_matches(')')
        .trim_start_matches('[').trim_end_matches(']');
    let parts: Vec<&str> = trimmed.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|part| !part.is_empty()).collect();
    if parts.len() != expected { return None; }
    parts.into_iter().map(|part| part.parse::<f32>().ok().filter(|v| v.is_finite())).collect()
}

pub trait EngineScriptHost {
    fn time_sec(&self) -> f32;
    fn delta_time(&self) -> f32;

    // Scene Object & Transform Getters
    fn get_scene_object(&self, _name: &str) -> (usize, bool) {
        (0, false)
    }
    fn get_entity_count(&self) -> usize {
        0
    }
    fn get_position(&self, _slot: usize) -> Vec3 {
        Vec3::ZERO
    }
    fn get_rotation_euler(&self, _slot: usize) -> (Vec3, Vec3) {
        (Vec3::ZERO, Vec3::ZERO)
    }
    fn get_scale(&self, _slot: usize) -> Vec3 {
        Vec3::ONE
    }
    fn get_camera_position(&self) -> Vec3 {
        Vec3::ZERO
    }
    fn get_sun_intensity(&self) -> f32 {
        4.5
    }
    fn get_pointer_hit(&self) -> (usize, Vec3, f32, bool) {
        (0, Vec3::ZERO, 0.0, false)
    }

    // Transform Actions (Position, Rotation, Scale)
    fn set_position(&mut self, _slot: usize, _pos: Vec3) {}
    fn translate_entity(&mut self, _slot: usize, _delta: Vec3) {}
    fn rotate_entity(&mut self, slot: usize, axis: Vec3, angle_rad: f32);
    fn set_rotation_euler(&mut self, _slot: usize, _deg: Vec3) {}
    fn rotate_euler(&mut self, _slot: usize, _delta_deg: Vec3) {}
    fn look_at(&mut self, _slot: usize, _target: Vec3) {}
    fn set_scale(&mut self, _slot: usize, _scale: Vec3) {}
    fn scale_entity(&mut self, _slot: usize, _factor: Vec3) {}
    fn add_scale(&mut self, _slot: usize, _delta: Vec3) {}
    fn despawn_entity(&mut self, _slot: usize) {}

    // Mesh, Assets Folder (.glb / blocking-volumes-v1), Lights & Probes
    #[allow(clippy::too_many_arguments)]
    fn add_mesh(
        &mut self,
        _name: &str,
        _source: &str,
        _pos: Vec3,
        _rot_deg: Vec3,
        _scale: Vec3,
        _color: Vec3,
        _metallic: f32,
        _roughness: f32,
    ) -> usize {
        0
    }
    fn add_glb(
        &mut self,
        _asset_path: &str,
        _name: &str,
        _pos: Vec3,
        _rot_deg: Vec3,
        _scale: Vec3,
    ) -> usize {
        0
    }
    fn add_ply_splat(
        &mut self,
        _asset_path: &str,
        _name: &str,
        _pos: Vec3,
        _rot_deg: Vec3,
        _scale: Vec3,
        _splat_scale: f32,
    ) -> usize {
        0
    }
    fn set_splat_scale(&mut self, _slot: usize, _splat_scale: f32, _opacity_scale: f32) {}
    fn add_json_terrain(
        &mut self,
        _asset_path: &str,
        _pos: Vec3,
        _convex_hull_collider: bool,
    ) -> usize {
        0
    }
    #[allow(clippy::too_many_arguments)]
    fn add_volumetric_light(
        &mut self,
        _kind: u32,
        _pos: Vec3,
        _dir: Vec3,
        _color: Vec3,
        _intensity: f32,
        _range: f32,
        _scattering: f32,
        _casts_shadows: bool,
    ) {
    }
    fn add_reflection_probe(
        &mut self,
        _pos: Vec3,
        _extents: Vec3,
        _intensity: f32,
        _parallax_corrected: bool,
    ) {
    }

    // Vertex Animation, Morph & Jolt Physics
    fn set_vertex_anim(&mut self, _slot: usize, _mode: u32, _speed: f32, _amp: f32, _freq: f32) {}
    fn set_morph_weight(&mut self, _slot: usize, _weight: f32) {}
    fn apply_impulse(&mut self, slot: usize, impulse: Vec3);
    fn add_convex_hull_collider(
        &mut self,
        _slot: usize,
        _motion: u32,
        _mass: f32,
        _restitution: f32,
    ) {
    }
    fn physics_switch_to_kinematic(&mut self, _slot: usize) {}
    fn physics_switch_to_rigidbody(&mut self, _slot: usize) {}
    fn physics_switch_to_static(&mut self, _slot: usize) {}
    fn physics_move_kinematic(&mut self, _slot: usize, _pos: Vec3, _euler_deg: Vec3) {}
    fn physics_get_motion(&self, _slot: usize) -> (u32, bool, bool) {
        (0, false, false)
    }

    // Core Non-Physics Custom AABB Collision (KinematicCustomSystem)
    fn add_kinematic_box(&mut self, _slot: usize, _role: u32, _half_extents: Vec3) {}
    fn kinematic_move_and_slide(&mut self, _slot: usize, _delta: Vec3) -> (bool, bool) {
        (false, false)
    }
    fn kinematic_raycast(&self, _origin: Vec3, _dir: Vec3, _max_dist: f32) -> (bool, f32, Vec3) {
        (false, 0.0, Vec3::ZERO)
    }
    fn kinematic_overlap_check(
        &self,
        _center: Vec3,
        _half_extents: Vec3,
        _mask: u32,
    ) -> (bool, usize) {
        (false, 0)
    }

    // Material, MorphTo & Ortho 2D SpriteSheet
    #[allow(clippy::too_many_arguments)]
    fn set_material(
        &mut self,
        _slot: usize,
        _color: Vec3,
        _alpha: f32,
        _metallic: f32,
        _roughness: f32,
        _emissive: Vec3,
    ) {
    }
    fn attach_morph_target(&mut self, _slot: usize, _target_shape: &str) {}
    fn set_camera_mode(&mut self, _mode: u32, _ortho_height: f32) {}
    fn switch_controller(&mut self, _name: &str) {}
    #[allow(clippy::too_many_arguments)]
    fn set_sprite_anim(
        &mut self,
        _slot: usize,
        _enabled: bool,
        _cols: u32,
        _rows: u32,
        _start_frame: u32,
        _frame_count: u32,
        _fps: f32,
        _flip_x: bool,
        _billboard_y: bool,
    ) {
    }
    fn set_texture(&mut self, _slot: usize, _asset_path: &str, _cols: u32, _rows: u32) {}
    fn load_bvh_anim(
        &mut self,
        _slot: usize,
        _asset_path: &str,
        _speed: f32,
        _looping: bool,
    ) -> f32 {
        0.0
    }

    // Render Features, Lighting, Water & Camera
    fn set_hiz_enabled(&mut self, _enabled: bool) {}
    fn set_ssr_enabled(&mut self, _enabled: bool) {}
    fn set_contact_shadows_enabled(&mut self, _enabled: bool) {}
    fn set_bloom_enabled(&mut self, _enabled: bool, _strength: f32) {}
    fn set_planar_water(&mut self, _enabled: bool, _height: f32, _speed: f32) {}
    fn set_cull_meshlet64(&mut self, _meshlet64: bool) {}
    fn set_sun_intensity(&mut self, intensity: f32);
    fn set_pcss_softness(&mut self, _softness: f32) {}
    fn set_water_height(&mut self, _height: f32) {}
    fn set_water_wave_speed(&mut self, _speed: f32) {}
    fn set_bloom_strength(&mut self, _strength: f32) {}
    fn set_exposure(&mut self, _exposure: f32) {}
    fn set_post_processing_enabled(&mut self, _enabled: bool) {}
    fn set_fxaa_enabled(&mut self, _enabled: bool) {}
    fn set_motion_blur_enabled(&mut self, _enabled: bool, _strength: f32) {}
    fn set_motion_blur_strength(&mut self, _strength: f32) {}
    fn configure_post_processing(
        &mut self,
        _enabled: bool,
        _bloom: bool,
        _fxaa: bool,
        _motion_blur: bool,
    ) {
    }
    fn set_camera_fov(&mut self, _fov_deg: f32) {}

    // Multiplayer Granular Replication & RPCs
    fn send_impulse_rpc(&mut self, _slot: usize, _impulse: Vec3) {}
    fn net_connect(&mut self, _url: &str, _room: &str) {}
    fn fetch_url(&mut self, _method: &str, _url: &str, _body: &str, _content_type: &str) {}
    fn get_http_response(&self) -> (u16, String, bool, bool) {
        (0, String::new(), false, false)
    }
    fn net_get_peers(&self) -> (usize, bool) {
        (0, false)
    }
    fn net_activate_full_pos_rot(&mut self, _slot: usize, _enabled: bool, _rate_hz: f32) {}
    #[allow(clippy::too_many_arguments)]
    fn net_set_entity_sync(
        &mut self,
        _slot: usize,
        _pos: bool,
        _rot: bool,
        _scale: bool,
        _anim: bool,
        _sprite: bool,
        _material: bool,
        _rate_hz: f32,
    ) {
    }
    fn net_emit_position(&mut self, _slot: usize, _pos: Vec3) {}
    fn net_emit_rotation(&mut self, _slot: usize, _euler_deg: Vec3) {}
    fn net_emit_scale(&mut self, _slot: usize, _scale: Vec3) {}
    fn net_emit_transform(&mut self, _slot: usize, _pos: Vec3, _euler_deg: Vec3) {}
    fn net_emit_vertex_anim(
        &mut self,
        _slot: usize,
        _mode: u32,
        _speed: f32,
        _amp: f32,
        _freq: f32,
        _morph_weight: f32,
    ) {
    }
    fn net_emit_sprite_anim(
        &mut self,
        _slot: usize,
        _enabled: bool,
        _start_frame: u32,
        _frame_count: u32,
        _fps: f32,
        _flip_x: bool,
    ) {
    }
    #[allow(clippy::too_many_arguments)]
    fn net_emit_material(
        &mut self,
        _slot: usize,
        _color: Vec3,
        _alpha: f32,
        _metallic: f32,
        _roughness: f32,
        _emissive: Vec3,
    ) {
    }

    // App & Game UI Operations
    fn get_last_ui_event(&self) -> (String, bool) {
        (String::new(), false)
    }
    fn get_last_ui_event_ex(&self) -> (String, bool, f32, u8) {
        let (name, checked) = self.get_last_ui_event();
        (name, checked, if checked { 1.0 } else { 0.0 }, 1)
    }
    fn ui_get_text(&self, _name: &str) -> String {
        String::new()
    }
    fn ui_set_text(&mut self, _name: &str, _text: &str) {}
    fn ui_get_switch(&self, _name: &str) -> bool {
        false
    }
    fn ui_set_switch(&mut self, _name: &str, _val: bool) {}
    fn ui_get_slider(&self, _name: &str) -> f32 {
        0.0
    }
    fn ui_set_slider(&mut self, _name: &str, _val: f32) {}
    fn ui_get_visible(&self, _name: &str) -> bool {
        true
    }
    fn ui_set_visible(&mut self, _name: &str, _visible: bool) {}
    fn ui_get_position(&self, _name: &str) -> (f32, f32, f32, f32) {
        (0.0, 0.0, 100.0, 40.0)
    }
    fn ui_set_position(&mut self, _name: &str, _x: f32, _y: f32, _w: f32, _h: f32) {}
    fn ui_get_font(&self, _name: &str) -> (f32, Vec3) {
        (14.0, Vec3::ONE)
    }
    fn ui_set_font(&mut self, _name: &str, _font_size: f32, _color: Vec3) {}
    fn ui_set_color(&mut self, _name: &str, _bg_color: Vec3, _border_color: Vec3) {}

    fn log_message(&mut self, _label: &str, _val: &str) {}
}

pub struct ScriptVm {
    registers: Vec<Value>,
}

impl Default for ScriptVm {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptVm {
    pub fn new() -> Self {
        Self {
            registers: vec![Value::default(); 64],
        }
    }

    pub fn execute(
        &mut self,
        program: &CompiledProgram,
        event: EventKind,
        host: &mut dyn EngineScriptHost,
    ) {
        let ops = match event {
            EventKind::OnStart => &program.on_start,
            EventKind::OnTick => &program.on_tick,
            EventKind::OnCollision => &program.on_collision,
            EventKind::OnNetEvent => &program.on_net_event,
            EventKind::OnRayHit => &program.on_ray_hit,
            EventKind::OnHover => &program.on_hover,
            EventKind::LoadedInScene => &program.loaded_in_scene,
            EventKind::OnUiClick => &program.on_ui_click,
        };
        if ops.is_empty() {
            return;
        }
        if self.registers.len() < program.register_count {
            self.registers.resize(program.register_count, Value::default());
        }

        let mut ip = 0;
        let mut guard = 0_usize;
        while ip < ops.len() && guard < 8192 {
            guard += 1;
            match &ops[ip] {
                OpCode::LoadConst { dst, val } => self.registers[*dst as usize] = val.clone(),
                OpCode::LoadTime { dst } => {
                    self.registers[*dst as usize] = Value::Float(host.time_sec());
                }
                OpCode::LoadDeltaTime { dst } => {
                    self.registers[*dst as usize] = Value::Float(host.delta_time());
                }
                OpCode::GetSceneObject {
                    dst_slot,
                    dst_found,
                    name_reg,
                } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let (slot, found) = host.get_scene_object(&name);
                    self.registers[*dst_slot as usize] = Value::Float(slot as f32);
                    self.registers[*dst_found as usize] = Value::Bool(found);
                }
                OpCode::GetEntityCount { dst } => {
                    self.registers[*dst as usize] = Value::Float(host.get_entity_count() as f32);
                }
                OpCode::GetPosition { dst, slot_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    self.registers[*dst as usize] = Value::Vec3(host.get_position(slot));
                }
                OpCode::GetRotationEuler {
                    dst_deg,
                    dst_rad,
                    slot_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let (deg, rad) = host.get_rotation_euler(slot);
                    self.registers[*dst_deg as usize] = Value::Vec3(deg);
                    self.registers[*dst_rad as usize] = Value::Vec3(rad);
                }
                OpCode::GetScale { dst, slot_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    self.registers[*dst as usize] = Value::Vec3(host.get_scale(slot));
                }
                OpCode::GetCameraPosition { dst } => {
                    self.registers[*dst as usize] = Value::Vec3(host.get_camera_position());
                }
                OpCode::GetSunIntensity { dst } => {
                    self.registers[*dst as usize] = Value::Float(host.get_sun_intensity());
                }
                OpCode::GetPointerHit {
                    dst_entity,
                    dst_position,
                    dst_distance,
                    dst_is_enter,
                } => {
                    let (entity, position, distance, is_enter) = host.get_pointer_hit();
                    self.registers[*dst_entity as usize] = Value::Float(entity as f32);
                    self.registers[*dst_position as usize] = Value::Vec3(position);
                    self.registers[*dst_distance as usize] = Value::Float(distance);
                    self.registers[*dst_is_enter as usize] = Value::Bool(is_enter);
                }
                OpCode::Add { dst, a, b } => {
                    let va = &self.registers[*a as usize];
                    let vb = &self.registers[*b as usize];
                    self.registers[*dst as usize] = match (va, vb) {
                        (Value::Vec3(x), Value::Vec3(y)) => Value::Vec3(*x + *y),
                        _ => Value::Float(va.as_f32() + vb.as_f32()),
                    };
                }
                OpCode::Sub { dst, a, b } => {
                    let va = &self.registers[*a as usize];
                    let vb = &self.registers[*b as usize];
                    self.registers[*dst as usize] = match (va, vb) {
                        (Value::Vec3(x), Value::Vec3(y)) => Value::Vec3(*x - *y),
                        _ => Value::Float(va.as_f32() - vb.as_f32()),
                    };
                }
                OpCode::Mul { dst, a, b } => {
                    let va = &self.registers[*a as usize];
                    let vb = &self.registers[*b as usize];
                    self.registers[*dst as usize] = match (va, vb) {
                        (Value::Vec3(v), Value::Float(s)) | (Value::Float(s), Value::Vec3(v)) => {
                            Value::Vec3(*v * *s)
                        }
                        (Value::Vec3(x), Value::Vec3(y)) => Value::Vec3(*x * *y),
                        _ => Value::Float(va.as_f32() * vb.as_f32()),
                    };
                }
                OpCode::Div { dst, a, b } => {
                    let va = self.registers[*a as usize].as_f32();
                    let vb = self.registers[*b as usize].as_f32();
                    self.registers[*dst as usize] =
                        Value::Float(if vb.abs() > 1e-6 { va / vb } else { 0.0 });
                }
                OpCode::Sin { dst, src } => {
                    let x = self.registers[*src as usize].as_f32();
                    self.registers[*dst as usize] = Value::Float(x.sin());
                }
                OpCode::Cos { dst, src } => {
                    let x = self.registers[*src as usize].as_f32();
                    self.registers[*dst as usize] = Value::Float(x.cos());
                }
                OpCode::Abs { dst, src } => {
                    let x = self.registers[*src as usize].as_f32();
                    self.registers[*dst as usize] = Value::Float(x.abs());
                }
                OpCode::Min { dst, a, b } => {
                    let va = self.registers[*a as usize].as_f32();
                    let vb = self.registers[*b as usize].as_f32();
                    self.registers[*dst as usize] = Value::Float(va.min(vb));
                }
                OpCode::Max { dst, a, b } => {
                    let va = self.registers[*a as usize].as_f32();
                    let vb = self.registers[*b as usize].as_f32();
                    self.registers[*dst as usize] = Value::Float(va.max(vb));
                }
                OpCode::Clamp { dst, x, min, max } => {
                    let vx = self.registers[*x as usize].as_f32();
                    let lo = self.registers[*min as usize].as_f32();
                    let hi = self.registers[*max as usize].as_f32();
                    self.registers[*dst as usize] = Value::Float(vx.clamp(lo.min(hi), lo.max(hi)));
                }
                OpCode::Lerp { dst, a, b, t } => {
                    let va = self.registers[*a as usize].as_f32();
                    let vb = self.registers[*b as usize].as_f32();
                    let vt = self.registers[*t as usize].as_f32().clamp(0.0, 1.0);
                    self.registers[*dst as usize] = Value::Float(va + (vb - va) * vt);
                }
                OpCode::ComposeVec3 { dst, x, y, z } => {
                    let vx = self.registers[*x as usize].as_f32();
                    let vy = self.registers[*y as usize].as_f32();
                    let vz = self.registers[*z as usize].as_f32();
                    self.registers[*dst as usize] = Value::Vec3(Vec3::new(vx, vy, vz));
                }
                OpCode::SplitVec3 {
                    dst_x,
                    dst_y,
                    dst_z,
                    src,
                } => {
                    let v = self.registers[*src as usize].as_vec3();
                    self.registers[*dst_x as usize] = Value::Float(v.x);
                    self.registers[*dst_y as usize] = Value::Float(v.y);
                    self.registers[*dst_z as usize] = Value::Float(v.z);
                }
                OpCode::Dot { dst, a, b } => {
                    let va = self.registers[*a as usize].as_vec3();
                    let vb = self.registers[*b as usize].as_vec3();
                    self.registers[*dst as usize] = Value::Float(va.dot(vb));
                }
                OpCode::Cross { dst, a, b } => {
                    let va = self.registers[*a as usize].as_vec3();
                    let vb = self.registers[*b as usize].as_vec3();
                    self.registers[*dst as usize] = Value::Vec3(va.cross(vb));
                }
                OpCode::Normalize { dst, src } => {
                    let v = self.registers[*src as usize].as_vec3();
                    self.registers[*dst as usize] = Value::Vec3(v.normalize_or_zero());
                }
                OpCode::Length { dst, src } => {
                    let v = self.registers[*src as usize].as_vec3();
                    self.registers[*dst as usize] = Value::Float(v.length());
                }
                OpCode::Distance { dst, a, b } => {
                    let va = self.registers[*a as usize].as_vec3();
                    let vb = self.registers[*b as usize].as_vec3();
                    self.registers[*dst as usize] = Value::Float(va.distance(vb));
                }
                OpCode::CmpGt { dst, a, b } => {
                    let cond =
                        self.registers[*a as usize].as_f32() > self.registers[*b as usize].as_f32();
                    self.registers[*dst as usize] = Value::Bool(cond);
                }
                OpCode::CmpLt { dst, a, b } => {
                    let cond =
                        self.registers[*a as usize].as_f32() < self.registers[*b as usize].as_f32();
                    self.registers[*dst as usize] = Value::Bool(cond);
                }
                OpCode::CmpEq { dst, a, b } => {
                    let cond = match (&self.registers[*a as usize], &self.registers[*b as usize]) {
                        (Value::Str(sa), Value::Str(sb)) => sa.trim().eq_ignore_ascii_case(sb.trim()),
                        (Value::Bool(ba), Value::Bool(bb)) => ba == bb,
                        _ => (self.registers[*a as usize].as_f32()
                            - self.registers[*b as usize].as_f32())
                        .abs()
                            < 1e-4,
                    };
                    self.registers[*dst as usize] = Value::Bool(cond);
                }
                OpCode::And { dst, a, b } => {
                    let c =
                        self.registers[*a as usize].as_bool() && self.registers[*b as usize].as_bool();
                    self.registers[*dst as usize] = Value::Bool(c);
                }
                OpCode::Or { dst, a, b } => {
                    let c =
                        self.registers[*a as usize].as_bool() || self.registers[*b as usize].as_bool();
                    self.registers[*dst as usize] = Value::Bool(c);
                }
                OpCode::Not { dst, src } => {
                    let c = !self.registers[*src as usize].as_bool();
                    self.registers[*dst as usize] = Value::Bool(c);
                }
                OpCode::JumpIfFalse { cond, target_ip } => {
                    if !self.registers[*cond as usize].as_bool() {
                        ip = *target_ip;
                        continue;
                    }
                }
                OpCode::Jump { target_ip } => {
                    ip = *target_ip;
                    continue;
                }
                OpCode::SetPosition { slot_reg, pos_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    host.set_position(slot, pos);
                }
                OpCode::TranslateEntity {
                    slot_reg,
                    delta_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let delta = self.registers[*delta_reg as usize].as_vec3();
                    host.translate_entity(slot, delta);
                }
                OpCode::RotateEntity {
                    slot_reg,
                    axis_reg,
                    angle_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let axis = self.registers[*axis_reg as usize].as_vec3();
                    let angle = self.registers[*angle_reg as usize].as_f32();
                    host.rotate_entity(slot, axis, angle);
                }
                OpCode::SetRotationEuler { slot_reg, deg_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let deg = self.registers[*deg_reg as usize].as_vec3();
                    host.set_rotation_euler(slot, deg);
                }
                OpCode::RotateEuler {
                    slot_reg,
                    delta_deg_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let delta_deg = self.registers[*delta_deg_reg as usize].as_vec3();
                    host.rotate_euler(slot, delta_deg);
                }
                OpCode::LookAt {
                    slot_reg,
                    target_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let target = self.registers[*target_reg as usize].as_vec3();
                    host.look_at(slot, target);
                }
                OpCode::SetScale {
                    slot_reg,
                    scale_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let scale = self.registers[*scale_reg as usize].as_vec3();
                    host.set_scale(slot, scale);
                }
                OpCode::ScaleEntity {
                    slot_reg,
                    factor_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let factor = self.registers[*factor_reg as usize].as_vec3();
                    host.scale_entity(slot, factor);
                }
                OpCode::AddScale {
                    slot_reg,
                    delta_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let delta = self.registers[*delta_reg as usize].as_vec3();
                    host.add_scale(slot, delta);
                }
                OpCode::DespawnEntity { slot_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    host.despawn_entity(slot);
                }
                OpCode::AddMesh {
                    dst_slot,
                    name_reg,
                    source_reg,
                    pos_reg,
                    rot_deg_reg,
                    scale_reg,
                    color_reg,
                    metallic_reg,
                    roughness_reg,
                } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let source = self.registers[*source_reg as usize].as_str();
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    let rot_deg = self.registers[*rot_deg_reg as usize].as_vec3();
                    let scale = self.registers[*scale_reg as usize].as_vec3();
                    let color = self.registers[*color_reg as usize].as_vec3();
                    let metallic = self.registers[*metallic_reg as usize].as_f32();
                    let roughness = self.registers[*roughness_reg as usize].as_f32();
                    let slot = host.add_mesh(
                        &name, &source, pos, rot_deg, scale, color, metallic, roughness,
                    );
                    self.registers[*dst_slot as usize] = Value::Float(slot as f32);
                }
                OpCode::AddGlb {
                    dst_slot,
                    path_reg,
                    name_reg,
                    pos_reg,
                    rot_deg_reg,
                    scale_reg,
                } => {
                    let path = self.registers[*path_reg as usize].as_str();
                    let name = self.registers[*name_reg as usize].as_str();
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    let rot_deg = self.registers[*rot_deg_reg as usize].as_vec3();
                    let scale = self.registers[*scale_reg as usize].as_vec3();
                    let slot = host.add_glb(&path, &name, pos, rot_deg, scale);
                    self.registers[*dst_slot as usize] = Value::Float(slot as f32);
                }
                OpCode::AddPlySplat {
                    dst_slot,
                    path_reg,
                    name_reg,
                    pos_reg,
                    rot_deg_reg,
                    scale_reg,
                    splat_scale_reg,
                } => {
                    let path = self.registers[*path_reg as usize].as_str();
                    let name = self.registers[*name_reg as usize].as_str();
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    let rot_deg = self.registers[*rot_deg_reg as usize].as_vec3();
                    let scale = self.registers[*scale_reg as usize].as_vec3();
                    let splat_scale = self.registers[*splat_scale_reg as usize].as_f32();
                    let slot = host.add_ply_splat(&path, &name, pos, rot_deg, scale, splat_scale);
                    self.registers[*dst_slot as usize] = Value::Float(slot as f32);
                }
                OpCode::SetSplatScale {
                    slot_reg,
                    splat_scale_reg,
                    opacity_scale_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let splat_scale = self.registers[*splat_scale_reg as usize].as_f32();
                    let opacity_scale = self.registers[*opacity_scale_reg as usize].as_f32();
                    host.set_splat_scale(slot, splat_scale, opacity_scale);
                }
                OpCode::AddJsonTerrain {
                    dst_slot,
                    path_reg,
                    pos_reg,
                    convex_hull_reg,
                } => {
                    let path = self.registers[*path_reg as usize].as_str();
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    let hull = self.registers[*convex_hull_reg as usize].as_bool();
                    let slot = host.add_json_terrain(&path, pos, hull);
                    self.registers[*dst_slot as usize] = Value::Float(slot as f32);
                }
                OpCode::AddVolumetricLight {
                    kind_reg,
                    pos_reg,
                    dir_reg,
                    color_reg,
                    intensity_reg,
                    range_reg,
                    scatter_reg,
                    shadows_reg,
                } => {
                    let kind = self.registers[*kind_reg as usize].as_usize() as u32;
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    let dir = self.registers[*dir_reg as usize].as_vec3();
                    let color = self.registers[*color_reg as usize].as_vec3();
                    let intensity = self.registers[*intensity_reg as usize].as_f32();
                    let range = self.registers[*range_reg as usize].as_f32();
                    let scatter = self.registers[*scatter_reg as usize].as_f32();
                    let shadows = self.registers[*shadows_reg as usize].as_bool();
                    host.add_volumetric_light(
                        kind, pos, dir, color, intensity, range, scatter, shadows,
                    );
                }
                OpCode::AddReflectionProbe {
                    pos_reg,
                    extents_reg,
                    intensity_reg,
                    parallax_reg,
                } => {
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    let extents = self.registers[*extents_reg as usize].as_vec3();
                    let intensity = self.registers[*intensity_reg as usize].as_f32();
                    let parallax = self.registers[*parallax_reg as usize].as_bool();
                    host.add_reflection_probe(pos, extents, intensity, parallax);
                }
                OpCode::SetVertexAnim {
                    slot_reg,
                    mode_reg,
                    speed_reg,
                    amp_reg,
                    freq_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let mode = self.registers[*mode_reg as usize].as_usize() as u32;
                    let speed = self.registers[*speed_reg as usize].as_f32();
                    let amp = self.registers[*amp_reg as usize].as_f32();
                    let freq = self.registers[*freq_reg as usize].as_f32();
                    host.set_vertex_anim(slot, mode, speed, amp, freq);
                }
                OpCode::SetMorphWeight {
                    slot_reg,
                    weight_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let w = self.registers[*weight_reg as usize].as_f32();
                    host.set_morph_weight(slot, w);
                }
                OpCode::ApplyImpulse {
                    slot_reg,
                    impulse_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let imp = self.registers[*impulse_reg as usize].as_vec3();
                    host.apply_impulse(slot, imp);
                }
                OpCode::AddConvexHullCollider {
                    slot_reg,
                    motion_reg,
                    mass_reg,
                    restitution_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let motion = self.registers[*motion_reg as usize].as_usize() as u32;
                    let mass = self.registers[*mass_reg as usize].as_f32();
                    let rest = self.registers[*restitution_reg as usize].as_f32();
                    host.add_convex_hull_collider(slot, motion, mass, rest);
                }
                OpCode::PhysicsSwitchToKinematic { slot_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    host.physics_switch_to_kinematic(slot);
                }
                OpCode::PhysicsSwitchToRigidbody { slot_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    host.physics_switch_to_rigidbody(slot);
                }
                OpCode::PhysicsSwitchToStatic { slot_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    host.physics_switch_to_static(slot);
                }
                OpCode::PhysicsMoveKinematic {
                    slot_reg,
                    pos_reg,
                    euler_deg_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    let euler_deg = self.registers[*euler_deg_reg as usize].as_vec3();
                    host.physics_move_kinematic(slot, pos, euler_deg);
                }
                OpCode::PhysicsGetMotion {
                    dst_motion,
                    dst_is_kinematic,
                    dst_is_rigidbody,
                    slot_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let (m, is_kin, is_rb) = host.physics_get_motion(slot);
                    self.registers[*dst_motion as usize] = Value::Float(m as f32);
                    self.registers[*dst_is_kinematic as usize] = Value::Bool(is_kin);
                    self.registers[*dst_is_rigidbody as usize] = Value::Bool(is_rb);
                }
                OpCode::AddKinematicBox {
                    slot_reg,
                    role_reg,
                    half_extents_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let role = self.registers[*role_reg as usize].as_usize() as u32;
                    let half = self.registers[*half_extents_reg as usize].as_vec3();
                    host.add_kinematic_box(slot, role, half);
                }
                OpCode::KinematicMoveAndSlide {
                    dst_grounded,
                    dst_hit_wall,
                    slot_reg,
                    delta_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let delta = self.registers[*delta_reg as usize].as_vec3();
                    let (grounded, hit_wall) = host.kinematic_move_and_slide(slot, delta);
                    self.registers[*dst_grounded as usize] = Value::Bool(grounded);
                    self.registers[*dst_hit_wall as usize] = Value::Bool(hit_wall);
                }
                OpCode::KinematicRaycast {
                    dst_hit,
                    dst_dist,
                    dst_point,
                    origin_reg,
                    dir_reg,
                    max_dist_reg,
                } => {
                    let origin = self.registers[*origin_reg as usize].as_vec3();
                    let dir = self.registers[*dir_reg as usize].as_vec3();
                    let max_dist = self.registers[*max_dist_reg as usize].as_f32();
                    let (hit, dist, point) = host.kinematic_raycast(origin, dir, max_dist);
                    self.registers[*dst_hit as usize] = Value::Bool(hit);
                    self.registers[*dst_dist as usize] = Value::Float(dist);
                    self.registers[*dst_point as usize] = Value::Vec3(point);
                }
                OpCode::KinematicOverlapCheck {
                    dst_hit,
                    dst_count,
                    center_reg,
                    half_extents_reg,
                    mask_reg,
                } => {
                    let center = self.registers[*center_reg as usize].as_vec3();
                    let half = self.registers[*half_extents_reg as usize].as_vec3();
                    let mask = self.registers[*mask_reg as usize].as_usize() as u32;
                    let (hit, count) = host.kinematic_overlap_check(center, half, mask);
                    self.registers[*dst_hit as usize] = Value::Bool(hit);
                    self.registers[*dst_count as usize] = Value::Float(count as f32);
                }
                OpCode::SetMaterial {
                    slot_reg,
                    color_reg,
                    alpha_reg,
                    metallic_reg,
                    roughness_reg,
                    emissive_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let color = self.registers[*color_reg as usize].as_vec3();
                    let alpha = self.registers[*alpha_reg as usize].as_f32();
                    let metallic = self.registers[*metallic_reg as usize].as_f32();
                    let roughness = self.registers[*roughness_reg as usize].as_f32();
                    let emissive = self.registers[*emissive_reg as usize].as_vec3();
                    host.set_material(slot, color, alpha, metallic, roughness, emissive);
                }
                OpCode::AttachMorphTarget {
                    slot_reg,
                    target_shape_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let shape = self.registers[*target_shape_reg as usize].as_str();
                    host.attach_morph_target(slot, &shape);
                }
                OpCode::SetCameraMode {
                    mode_reg,
                    ortho_height_reg,
                } => {
                    let mode = self.registers[*mode_reg as usize].as_usize() as u32;
                    let ortho_h = self.registers[*ortho_height_reg as usize].as_f32();
                    host.set_camera_mode(mode, ortho_h);
                }
                OpCode::SwitchController { controller_reg } => {
                    let name = self.registers[*controller_reg as usize].as_str();
                    host.switch_controller(&name);
                }
                OpCode::SetSpriteAnim {
                    slot_reg,
                    enabled_reg,
                    cols_reg,
                    rows_reg,
                    start_frame_reg,
                    frame_count_reg,
                    fps_reg,
                    flip_x_reg,
                    billboard_y_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let enabled = self.registers[*enabled_reg as usize].as_bool();
                    let cols = self.registers[*cols_reg as usize].as_usize() as u32;
                    let rows = self.registers[*rows_reg as usize].as_usize() as u32;
                    let start_frame = self.registers[*start_frame_reg as usize].as_usize() as u32;
                    let frame_count = self.registers[*frame_count_reg as usize].as_usize() as u32;
                    let fps = self.registers[*fps_reg as usize].as_f32();
                    let flip_x = self.registers[*flip_x_reg as usize].as_bool();
                    let billboard_y = self.registers[*billboard_y_reg as usize].as_bool();
                    host.set_sprite_anim(
                        slot,
                        enabled,
                        cols,
                        rows,
                        start_frame,
                        frame_count,
                        fps,
                        flip_x,
                        billboard_y,
                    );
                }
                OpCode::SetTexture {
                    slot_reg,
                    path_reg,
                    cols_reg,
                    rows_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let asset_path = self.registers[*path_reg as usize].as_str();
                    let cols = self.registers[*cols_reg as usize].as_usize() as u32;
                    let rows = self.registers[*rows_reg as usize].as_usize() as u32;
                    host.set_texture(slot, &asset_path, cols, rows);
                }
                OpCode::LoadBvhAnim {
                    dst_duration,
                    slot_reg,
                    path_reg,
                    speed_reg,
                    looping_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let asset_path = self.registers[*path_reg as usize].as_str();
                    let speed = self.registers[*speed_reg as usize].as_f32();
                    let looping = self.registers[*looping_reg as usize].as_bool();
                    let dur = host.load_bvh_anim(slot, &asset_path, speed, looping);
                    self.registers[*dst_duration as usize] = Value::Float(dur);
                }
                OpCode::AddHZB { enabled_reg } => {
                    host.set_hiz_enabled(self.registers[*enabled_reg as usize].as_bool());
                }
                OpCode::AddBloom {
                    enabled_reg,
                    strength_reg,
                } => {
                    let en = self.registers[*enabled_reg as usize].as_bool();
                    let strength = self.registers[*strength_reg as usize].as_f32();
                    host.set_bloom_enabled(en, strength);
                }
                OpCode::AddSSR { enabled_reg } => {
                    host.set_ssr_enabled(self.registers[*enabled_reg as usize].as_bool());
                }
                OpCode::AddContactShadows { enabled_reg } => {
                    host.set_contact_shadows_enabled(
                        self.registers[*enabled_reg as usize].as_bool(),
                    );
                }
                OpCode::AddPlanarWater {
                    enabled_reg,
                    height_reg,
                    speed_reg,
                } => {
                    let en = self.registers[*enabled_reg as usize].as_bool();
                    let h = self.registers[*height_reg as usize].as_f32();
                    let s = self.registers[*speed_reg as usize].as_f32();
                    host.set_planar_water(en, h, s);
                }
                OpCode::SetCullMode { meshlet64_reg } => {
                    host.set_cull_meshlet64(self.registers[*meshlet64_reg as usize].as_bool());
                }
                OpCode::SetLightIntensity { intensity_reg } => {
                    host.set_sun_intensity(self.registers[*intensity_reg as usize].as_f32());
                }
                OpCode::SetPcssSoftness { softness_reg } => {
                    host.set_pcss_softness(self.registers[*softness_reg as usize].as_f32());
                }
                OpCode::SetWaterHeight { height_reg } => {
                    host.set_water_height(self.registers[*height_reg as usize].as_f32());
                }
                OpCode::SetWaterWaveSpeed { speed_reg } => {
                    host.set_water_wave_speed(self.registers[*speed_reg as usize].as_f32());
                }
                OpCode::SetBloomStrength { strength_reg } => {
                    host.set_bloom_strength(self.registers[*strength_reg as usize].as_f32());
                }
                OpCode::SetExposure { exposure_reg } => {
                    host.set_exposure(self.registers[*exposure_reg as usize].as_f32());
                }
                OpCode::SetPostProcessing { enabled_reg } => {
                    host.set_post_processing_enabled(
                        self.registers[*enabled_reg as usize].as_bool(),
                    );
                }
                OpCode::AddFXAA { enabled_reg } => {
                    host.set_fxaa_enabled(self.registers[*enabled_reg as usize].as_bool());
                }
                OpCode::AddMotionBlur {
                    enabled_reg,
                    strength_reg,
                } => {
                    let en = self.registers[*enabled_reg as usize].as_bool();
                    let strength = self.registers[*strength_reg as usize].as_f32();
                    host.set_motion_blur_enabled(en, strength);
                }
                OpCode::SetMotionBlurStrength { strength_reg } => {
                    host.set_motion_blur_strength(
                        self.registers[*strength_reg as usize].as_f32(),
                    );
                }
                OpCode::ConfigurePostProcessing {
                    enabled_reg,
                    bloom_reg,
                    fxaa_reg,
                    motion_blur_reg,
                } => {
                    let en = self.registers[*enabled_reg as usize].as_bool();
                    let bloom = self.registers[*bloom_reg as usize].as_bool();
                    let fxaa = self.registers[*fxaa_reg as usize].as_bool();
                    let motion_blur = self.registers[*motion_blur_reg as usize].as_bool();
                    host.configure_post_processing(en, bloom, fxaa, motion_blur);
                }
                OpCode::SetCameraFov { fov_deg_reg } => {
                    host.set_camera_fov(self.registers[*fov_deg_reg as usize].as_f32());
                }
                OpCode::SendImpulseRpc {
                    slot_reg,
                    impulse_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let imp = self.registers[*impulse_reg as usize].as_vec3();
                    host.send_impulse_rpc(slot, imp);
                }
                OpCode::NetConnect { url_reg, room_reg } => {
                    let url = self.registers[*url_reg as usize].as_str();
                    let room = self.registers[*room_reg as usize].as_str();
                    host.net_connect(&url, &room);
                }
                OpCode::FetchUrl {
                    method_reg,
                    url_reg,
                    body_reg,
                    content_type_reg,
                } => {
                    let method = self.registers[*method_reg as usize].as_str();
                    let url = self.registers[*url_reg as usize].as_str();
                    let body = self.registers[*body_reg as usize].as_str();
                    let content_type = self.registers[*content_type_reg as usize].as_str();
                    host.fetch_url(&method, &url, &body, &content_type);
                }
                OpCode::GetHttpResponse {
                    dst_status,
                    dst_body,
                    dst_success,
                    dst_completed,
                } => {
                    let (status, body, success, completed) = host.get_http_response();
                    self.registers[*dst_status as usize] = Value::Float(status as f32);
                    self.registers[*dst_body as usize] = Value::Str(body);
                    self.registers[*dst_success as usize] = Value::Bool(success);
                    self.registers[*dst_completed as usize] = Value::Bool(completed);
                }
                OpCode::NetGetPeers {
                    dst_peers,
                    dst_connected,
                } => {
                    let (peers, connected) = host.net_get_peers();
                    self.registers[*dst_peers as usize] = Value::Float(peers as f32);
                    self.registers[*dst_connected as usize] = Value::Bool(connected);
                }
                OpCode::NetActivateFullPosRot {
                    slot_reg,
                    enabled_reg,
                    rate_hz_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let enabled = self.registers[*enabled_reg as usize].as_bool();
                    let rate_hz = self.registers[*rate_hz_reg as usize].as_f32();
                    host.net_activate_full_pos_rot(slot, enabled, rate_hz);
                }
                OpCode::NetSetEntitySync {
                    slot_reg,
                    pos_reg,
                    rot_reg,
                    scale_reg,
                    anim_reg,
                    sprite_reg,
                    material_reg,
                    rate_hz_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let pos = self.registers[*pos_reg as usize].as_bool();
                    let rot = self.registers[*rot_reg as usize].as_bool();
                    let scale = self.registers[*scale_reg as usize].as_bool();
                    let anim = self.registers[*anim_reg as usize].as_bool();
                    let sprite = self.registers[*sprite_reg as usize].as_bool();
                    let material = self.registers[*material_reg as usize].as_bool();
                    let rate_hz = self.registers[*rate_hz_reg as usize].as_f32();
                    host.net_set_entity_sync(
                        slot, pos, rot, scale, anim, sprite, material, rate_hz,
                    );
                }
                OpCode::NetEmitPosition { slot_reg, pos_reg } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    host.net_emit_position(slot, pos);
                }
                OpCode::NetEmitRotation {
                    slot_reg,
                    euler_deg_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let deg = self.registers[*euler_deg_reg as usize].as_vec3();
                    host.net_emit_rotation(slot, deg);
                }
                OpCode::NetEmitScale {
                    slot_reg,
                    scale_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let scale = self.registers[*scale_reg as usize].as_vec3();
                    host.net_emit_scale(slot, scale);
                }
                OpCode::NetEmitTransform {
                    slot_reg,
                    pos_reg,
                    euler_deg_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let pos = self.registers[*pos_reg as usize].as_vec3();
                    let deg = self.registers[*euler_deg_reg as usize].as_vec3();
                    host.net_emit_transform(slot, pos, deg);
                }
                OpCode::NetEmitVertexAnim {
                    slot_reg,
                    mode_reg,
                    speed_reg,
                    amp_reg,
                    freq_reg,
                    morph_weight_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let mode = self.registers[*mode_reg as usize].as_usize() as u32;
                    let speed = self.registers[*speed_reg as usize].as_f32();
                    let amp = self.registers[*amp_reg as usize].as_f32();
                    let freq = self.registers[*freq_reg as usize].as_f32();
                    let weight = self.registers[*morph_weight_reg as usize].as_f32();
                    host.net_emit_vertex_anim(slot, mode, speed, amp, freq, weight);
                }
                OpCode::NetEmitSpriteAnim {
                    slot_reg,
                    enabled_reg,
                    start_frame_reg,
                    frame_count_reg,
                    fps_reg,
                    flip_x_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let enabled = self.registers[*enabled_reg as usize].as_bool();
                    let start = self.registers[*start_frame_reg as usize].as_usize() as u32;
                    let count = self.registers[*frame_count_reg as usize].as_usize() as u32;
                    let fps = self.registers[*fps_reg as usize].as_f32();
                    let flip_x = self.registers[*flip_x_reg as usize].as_bool();
                    host.net_emit_sprite_anim(slot, enabled, start, count, fps, flip_x);
                }
                OpCode::NetEmitMaterial {
                    slot_reg,
                    color_reg,
                    alpha_reg,
                    metallic_reg,
                    roughness_reg,
                    emissive_reg,
                } => {
                    let slot = self.registers[*slot_reg as usize].as_usize();
                    let color = self.registers[*color_reg as usize].as_vec3();
                    let alpha = self.registers[*alpha_reg as usize].as_f32();
                    let metallic = self.registers[*metallic_reg as usize].as_f32();
                    let roughness = self.registers[*roughness_reg as usize].as_f32();
                    let emissive = self.registers[*emissive_reg as usize].as_vec3();
                    host.net_emit_material(slot, color, alpha, metallic, roughness, emissive);
                }
                OpCode::StringEqual { dst, a, b } => {
                    self.registers[*dst as usize] = Value::Bool(self.registers[*a as usize].as_str() == self.registers[*b as usize].as_str());
                }
                OpCode::StringStartsWith { dst, text, prefix } => {
                    self.registers[*dst as usize] = Value::Bool(self.registers[*text as usize].as_str().starts_with(&self.registers[*prefix as usize].as_str()));
                }
                OpCode::StringReplace { dst, text, find, replacement } => {
                    let source = self.registers[*text as usize].as_str();
                    let needle = self.registers[*find as usize].as_str();
                    let replacement = self.registers[*replacement as usize].as_str();
                    self.registers[*dst as usize] = Value::Str(if needle.is_empty() { source } else { source.replace(&needle, &replacement) });
                }
                OpCode::StringToNumber { dst, success, src } => {
                    let text = self.registers[*src as usize].as_str();
                    match text.trim().parse::<f32>().ok().filter(|v| v.is_finite()) {
                        Some(value) => {
                            self.registers[*dst as usize] = Value::Float(value);
                            self.registers[*success as usize] = Value::Bool(true);
                        }
                        None => {
                            self.registers[*dst as usize] = Value::Float(0.0);
                            self.registers[*success as usize] = Value::Bool(false);
                        }
                    }
                }
                OpCode::NumberToString { dst, src, decimals } => {
                    let value = self.registers[*src as usize].as_f32();
                    let precision = self.registers[*decimals as usize].as_f32().round().clamp(0.0, 9.0) as usize;
                    self.registers[*dst as usize] = Value::Str(format!("{value:.precision$}"));
                }
                OpCode::StringToBool { dst, success, src } => {
                    let text = self.registers[*src as usize].as_str();
                    let parsed = match text.trim().to_ascii_lowercase().as_str() {
                        "true" | "1" | "yes" | "on" => Some(true),
                        "false" | "0" | "no" | "off" => Some(false),
                        _ => None,
                    };
                    self.registers[*dst as usize] = Value::Bool(parsed.unwrap_or(false));
                    self.registers[*success as usize] = Value::Bool(parsed.is_some());
                }
                OpCode::BoolToString { dst, src } => {
                    let value = self.registers[*src as usize].as_bool();
                    self.registers[*dst as usize] = Value::Str(value.to_string());
                }
                OpCode::NumberToBool { dst, src } => {
                    let value = self.registers[*src as usize].as_f32();
                    self.registers[*dst as usize] = Value::Bool(value != 0.0);
                }
                OpCode::BoolToNumber { dst, src } => {
                    let value = self.registers[*src as usize].as_bool();
                    self.registers[*dst as usize] = Value::Float(if value { 1.0 } else { 0.0 });
                }
                OpCode::StringToVec2 { dst, success, src } => {
                    let text = self.registers[*src as usize].as_str();
                    let parsed = parse_components(&text, 2);
                    self.registers[*dst as usize] = parsed.as_ref().map(|v| Value::Vec2(Vec2::new(v[0], v[1]))).unwrap_or(Value::Vec2(Vec2::ZERO));
                    self.registers[*success as usize] = Value::Bool(parsed.is_some());
                }
                OpCode::StringToVec3 { dst, success, src } => {
                    let text = self.registers[*src as usize].as_str();
                    let parsed = parse_components(&text, 3);
                    self.registers[*dst as usize] = parsed.as_ref().map(|v| Value::Vec3(Vec3::new(v[0], v[1], v[2]))).unwrap_or(Value::Vec3(Vec3::ZERO));
                    self.registers[*success as usize] = Value::Bool(parsed.is_some());
                }
                OpCode::StringToVec4 { dst, success, src } => {
                    let text = self.registers[*src as usize].as_str();
                    let parsed = parse_components(&text, 4);
                    self.registers[*dst as usize] = parsed.as_ref().map(|v| Value::Vec4(Vec4::new(v[0], v[1], v[2], v[3]))).unwrap_or(Value::Vec4(Vec4::ZERO));
                    self.registers[*success as usize] = Value::Bool(parsed.is_some());
                }
                OpCode::Vec2ToString { dst, src } => {
                    let value = self.registers[*src as usize].as_vec2();
                    self.registers[*dst as usize] = Value::Str(format!("{}, {}", value.x, value.y));
                }
                OpCode::Vec3ToString { dst, src } => {
                    let value = self.registers[*src as usize].as_vec3();
                    self.registers[*dst as usize] = Value::Str(format!("{}, {}, {}", value.x, value.y, value.z));
                }
                OpCode::Vec4ToString { dst, src } => {
                    let value = self.registers[*src as usize].as_vec4();
                    self.registers[*dst as usize] = Value::Str(format!("{}, {}, {}, {}", value.x, value.y, value.z, value.w));
                }
                OpCode::PrintLog { msg_reg, val_reg } => {
                    let label = self.registers[*msg_reg as usize].as_str();
                    let val = self.registers[*val_reg as usize].as_str();
                    host.log_message(&label, &val);
                }
                OpCode::GetLastUiEvent { dst_name, dst_checked } => {
                    let (name, checked) = host.get_last_ui_event();
                    self.registers[*dst_name as usize] = Value::Str(name);
                    self.registers[*dst_checked as usize] = Value::Bool(checked);
                }
                OpCode::GetLastUiEventEx {
                    dst_name,
                    dst_checked,
                    dst_value,
                    dst_kind,
                } => {
                    let (name, checked, value, kind) = host.get_last_ui_event_ex();
                    self.registers[*dst_name as usize] = Value::Str(name);
                    self.registers[*dst_checked as usize] = Value::Bool(checked);
                    self.registers[*dst_value as usize] = Value::Float(value);
                    self.registers[*dst_kind as usize] = Value::Float(kind as f32);
                }
                OpCode::UiEventMatch {
                    dst_matched,
                    expected_name_reg,
                    kind_filter,
                } => {
                    let (name, _checked, _value, kind) = host.get_last_ui_event_ex();
                    let expected = self.registers[*expected_name_reg as usize].as_str();
                    let expected_trimmed = expected.trim();
                    let name_matches = !name.trim().is_empty()
                        && (expected_trimmed.is_empty()
                            || expected_trimmed == "*"
                            || name.trim().eq_ignore_ascii_case(expected_trimmed));
                    let kind_matches = match *kind_filter {
                        0 => kind == 1 || kind == 2 || kind == 3,
                        1 => kind == 1 || kind == 2,
                        2 => kind == 2,
                        3 => kind == 3,
                        other => kind == other,
                    };
                    self.registers[*dst_matched as usize] =
                        Value::Bool(name_matches && kind_matches);
                }
                OpCode::UiSetText { name_reg, text_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let text = self.registers[*text_reg as usize].as_str();
                    host.ui_set_text(&name, &text);
                }
                OpCode::UiGetText { dst, name_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    self.registers[*dst as usize] = Value::Str(host.ui_get_text(&name));
                }
                OpCode::UiSetSwitch { name_reg, val_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let val = self.registers[*val_reg as usize].as_bool();
                    host.ui_set_switch(&name, val);
                }
                OpCode::UiGetSwitch { dst, name_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    self.registers[*dst as usize] = Value::Bool(host.ui_get_switch(&name));
                }
                OpCode::UiSetSlider { name_reg, val_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let val = self.registers[*val_reg as usize].as_f32();
                    host.ui_set_slider(&name, val);
                }
                OpCode::UiGetSlider { dst, name_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    self.registers[*dst as usize] = Value::Float(host.ui_get_slider(&name));
                }
                OpCode::UiSetVisible { name_reg, val_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let val = self.registers[*val_reg as usize].as_bool();
                    host.ui_set_visible(&name, val);
                }
                OpCode::UiGetVisible { dst, name_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    self.registers[*dst as usize] = Value::Bool(host.ui_get_visible(&name));
                }
                OpCode::UiSetPosition { name_reg, x_reg, y_reg, w_reg, h_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let x = self.registers[*x_reg as usize].as_f32();
                    let y = self.registers[*y_reg as usize].as_f32();
                    let w = self.registers[*w_reg as usize].as_f32();
                    let h = self.registers[*h_reg as usize].as_f32();
                    host.ui_set_position(&name, x, y, w, h);
                }
                OpCode::UiGetPosition { dst_x, dst_y, dst_w, dst_h, name_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let (x, y, w, h) = host.ui_get_position(&name);
                    self.registers[*dst_x as usize] = Value::Float(x);
                    self.registers[*dst_y as usize] = Value::Float(y);
                    self.registers[*dst_w as usize] = Value::Float(w);
                    self.registers[*dst_h as usize] = Value::Float(h);
                }
                OpCode::UiSetFont { name_reg, size_reg, color_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let size = self.registers[*size_reg as usize].as_f32();
                    let color = self.registers[*color_reg as usize].as_vec3();
                    host.ui_set_font(&name, size, color);
                }
                OpCode::UiGetFont { dst_size, dst_color, name_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let (size, color) = host.ui_get_font(&name);
                    self.registers[*dst_size as usize] = Value::Float(size);
                    self.registers[*dst_color as usize] = Value::Vec3(color);
                }
                OpCode::UiSetColor { name_reg, bg_reg, border_reg } => {
                    let name = self.registers[*name_reg as usize].as_str();
                    let bg = self.registers[*bg_reg as usize].as_vec3();
                    let border = self.registers[*border_reg as usize].as_vec3();
                    host.ui_set_color(&name, bg, border);
                }
                OpCode::Halt => break,
            }
            ip += 1;
        }
    }
}
