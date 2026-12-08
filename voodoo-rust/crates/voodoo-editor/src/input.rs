use glam::Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ControllerKind {
    #[default]
    Orbit,
    FirstPerson,
    ThirdPerson,
    FlyMachine,
    Platformer2D,
    Ortho2D,
    Cinematic,
}

pub type CameraControlMode = ControllerKind;

impl ControllerKind {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "firstperson" | "fps" => Self::FirstPerson,
            "thirdperson" => Self::ThirdPerson,
            "flymachine" | "fly" => Self::FlyMachine,
            "platformer2d" | "platformer" => Self::Platformer2D,
            "ortho2d" | "ortho" => Self::Ortho2D,
            "cinematic" => Self::Cinematic,
            _ => Self::Orbit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum CameraPathInterpolation {
    Linear,
    #[default]
    CatmullRom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum CameraPathLoopMode {
    #[default]
    Once,
    Loop,
    PingPong,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CameraPathKeyframe {
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub fov_deg: f32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CinematicCameraPath {
    pub keyframes: Vec<CameraPathKeyframe>,
    pub duration_sec: f32,
    pub interpolation: CameraPathInterpolation,
    pub loop_mode: CameraPathLoopMode,
}

impl Default for CinematicCameraPath {
    fn default() -> Self {
        Self {
            keyframes: Vec::new(),
            duration_sec: 8.0,
            interpolation: CameraPathInterpolation::CatmullRom,
            loop_mode: CameraPathLoopMode::Once,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CinematicControllerState {
    pub path: CinematicCameraPath,
    pub elapsed_sec: f32,
    pub playing: bool,
}

impl CinematicControllerState {
    pub fn add_current_pose(&mut self, position: Vec3, forward: Vec3, fov_rad: f32) {
        let direction = forward.normalize_or_zero();
        self.path.keyframes.push(CameraPathKeyframe {
            position: position.to_array(),
            look_at: (position + direction * 10.0).to_array(),
            fov_deg: fov_rad.to_degrees().clamp(10.0, 120.0),
        });
    }

    pub fn play(&mut self) {
        self.elapsed_sec = 0.0;
        self.playing = self.path.keyframes.len() >= 2;
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.elapsed_sec = 0.0;
    }

    pub fn sample_step(&mut self, dt: f32) -> Option<(Vec3, Vec3, f32)> {
        let keys = &self.path.keyframes;
        if keys.len() < 2 {
            return None;
        }
        let duration = self.path.duration_sec.max(0.01);
        if self.playing {
            self.elapsed_sec += dt.max(0.0);
        }
        let mut progress = self.elapsed_sec / duration;
        match self.path.loop_mode {
            CameraPathLoopMode::Once => {
                progress = progress.clamp(0.0, 1.0);
                if self.elapsed_sec >= duration {
                    self.playing = false;
                }
            }
            CameraPathLoopMode::Loop => progress = progress.rem_euclid(1.0),
            CameraPathLoopMode::PingPong => {
                let cycle = progress.floor() as i32;
                let local = progress.fract();
                progress = if cycle.rem_euclid(2) == 0 { local } else { 1.0 - local };
            }
        }
        let segment = progress * (keys.len() - 1) as f32;
        let index = (segment.floor() as usize).min(keys.len() - 2);
        let t = (segment - index as f32).clamp(0.0, 1.0);
        let p0 = Vec3::from_array(keys[index.saturating_sub(1)].position);
        let p1 = Vec3::from_array(keys[index].position);
        let p2 = Vec3::from_array(keys[index + 1].position);
        let p3 = Vec3::from_array(keys[(index + 2).min(keys.len() - 1)].position);
        let l0 = Vec3::from_array(keys[index.saturating_sub(1)].look_at);
        let l1 = Vec3::from_array(keys[index].look_at);
        let l2 = Vec3::from_array(keys[index + 1].look_at);
        let l3 = Vec3::from_array(keys[(index + 2).min(keys.len() - 1)].look_at);
        let (position, target) = match self.path.interpolation {
            CameraPathInterpolation::Linear => (p1.lerp(p2, t), l1.lerp(l2, t)),
            CameraPathInterpolation::CatmullRom => (
                catmull_rom(p0, p1, p2, p3, t),
                catmull_rom(l0, l1, l2, l3, t),
            ),
        };
        let fov = keys[index].fov_deg
            + (keys[index + 1].fov_deg - keys[index].fov_deg) * t;
        Some((position, (target - position).normalize_or_zero(), fov))
    }
}

fn catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

#[derive(Debug, Clone)]
pub struct OrbitControllerState {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
}

impl Default for OrbitControllerState {
    fn default() -> Self {
        Self {
            yaw: 0.45,
            pitch: -0.28,
            distance: 13.5,
            target: Vec3::new(0.0, 1.5, 0.0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ControllerRuntime {
    pub active: ControllerKind,
    pub orbit: OrbitControllerState,
    pub fps: FpsControllerState,
    pub cinematic: CinematicControllerState,
    pub ortho_height: f32,
}

impl Default for ControllerRuntime {
    fn default() -> Self {
        Self {
            active: ControllerKind::Orbit,
            orbit: OrbitControllerState::default(),
            fps: FpsControllerState::default(),
            cinematic: CinematicControllerState::default(),
            ortho_height: 12.0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct KeyboardState {
    pub w: bool,
    pub a: bool,
    pub s: bool,
    pub d: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub space: bool,
    pub shift: bool,
    pub e: bool,
    pub f: bool,
    pub r: bool,
    pub escape: bool,
    pub just_e: bool,
    pub just_f: bool,
    pub just_r: bool,
    pub just_space: bool,
}

impl KeyboardState {
    pub fn set_code(&mut self, code: &str, pressed: bool) {
        match code {
            "KeyW" => self.w = pressed,
            "KeyA" => self.a = pressed,
            "KeyS" => self.s = pressed,
            "KeyD" => self.d = pressed,
            "ArrowUp" => self.up = pressed,
            "ArrowDown" => self.down = pressed,
            "ArrowLeft" => self.left = pressed,
            "ArrowRight" => self.right = pressed,
            "Space" | "Enter" | "NumpadEnter" => {
                if pressed && !self.space {
                    self.just_space = true;
                }
                self.space = pressed;
            }
            "Escape" => self.escape = pressed,
            "ShiftLeft" | "ShiftRight" => self.shift = pressed,
            "KeyE" => {
                if pressed && !self.e {
                    self.just_e = true;
                }
                self.e = pressed;
            }
            "KeyF" => {
                if pressed && !self.f {
                    self.just_f = true;
                }
                self.f = pressed;
            }
            "KeyR" => {
                if pressed && !self.r {
                    self.just_r = true;
                }
                self.r = pressed;
            }
            _ => {}
        }
    }

    pub fn move_x(&self) -> f32 {
        let pos = if self.d || self.right { 1.0 } else { 0.0 };
        let neg = if self.a || self.left { 1.0 } else { 0.0 };
        pos - neg
    }

    pub fn move_z(&self) -> f32 {
        let fwd = if self.w || self.up { 1.0 } else { 0.0 };
        let back = if self.s || self.down { 1.0 } else { 0.0 };
        fwd - back
    }

    pub fn clear_just_pressed(&mut self) {
        self.just_e = false;
        self.just_f = false;
        self.just_r = false;
        self.just_space = false;
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FpsPlatformBox {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Debug, Clone)]
pub struct FpsControllerState {
    pub feet_pos: Vec3,
    pub vel: Vec3,
    pub eye_height: f32,
    pub radius: f32,
    pub walk_speed: f32,
    pub sprint_mult: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub grounded: bool,
    pub bob_phase: f32,
    pub arena_half_extent: f32,
    pub platforms: Vec<FpsPlatformBox>,
}

impl Default for FpsControllerState {
    fn default() -> Self {
        Self {
            feet_pos: Vec3::new(0.0, 0.0, 9.0),
            vel: Vec3::ZERO,
            eye_height: 1.72,
            radius: 0.45,
            walk_speed: 6.2,
            sprint_mult: 1.65,
            jump_speed: 8.0,
            gravity: -21.0,
            grounded: true,
            bob_phase: 0.0,
            arena_half_extent: 22.0,
            platforms: Vec::new(),
        }
    }
}

impl FpsControllerState {
    pub fn eye_position(&self) -> Vec3 {
        let bob = if self.grounded {
            self.bob_phase.sin() * 0.055
        } else {
            0.0
        };
        self.feet_pos + Vec3::new(0.0, self.eye_height + bob, 0.0)
    }

    pub fn step(&mut self, dt: f32, yaw: f32, keys: &KeyboardState) {
        let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos()).normalize_or_zero();
        let right = fwd.cross(Vec3::Y).normalize_or_zero();

        let mx = keys.move_x();
        let mz = keys.move_z();
        let wish_dir = (fwd * mz + right * mx).normalize_or_zero();
        let speed = self.walk_speed * if keys.shift { self.sprint_mult } else { 1.0 };

        // Responsive ground / air horizontal velocity
        let target_h = wish_dir * speed;
        let accel = if self.grounded { 18.0 } else { 5.5 };
        let blend = (accel * dt).clamp(0.0, 1.0);
        self.vel.x += (target_h.x - self.vel.x) * blend;
        self.vel.z += (target_h.z - self.vel.z) * blend;

        if self.grounded && keys.space {
            self.vel.y = self.jump_speed;
            self.grounded = false;
        }
        self.vel.y += self.gravity * dt;

        // Horizontal integration + platform/wall pushout
        let prev_feet_y = self.feet_pos.y;
        self.feet_pos.x += self.vel.x * dt;
        self.feet_pos.z += self.vel.z * dt;

        for p in &self.platforms {
            let inside_y =
                self.feet_pos.y + self.eye_height > p.min.y + 0.05 && prev_feet_y < p.max.y - 0.18;
            if inside_y {
                let min_x = p.min.x - self.radius;
                let max_x = p.max.x + self.radius;
                let min_z = p.min.z - self.radius;
                let max_z = p.max.z + self.radius;
                if self.feet_pos.x > min_x
                    && self.feet_pos.x < max_x
                    && self.feet_pos.z > min_z
                    && self.feet_pos.z < max_z
                {
                    let dx_min = (self.feet_pos.x - min_x).abs();
                    let dx_max = (max_x - self.feet_pos.x).abs();
                    let dz_min = (self.feet_pos.z - min_z).abs();
                    let dz_max = (max_z - self.feet_pos.z).abs();
                    let m = dx_min.min(dx_max).min(dz_min).min(dz_max);
                    if m == dx_min {
                        self.feet_pos.x = min_x;
                    } else if m == dx_max {
                        self.feet_pos.x = max_x;
                    } else if m == dz_min {
                        self.feet_pos.z = min_z;
                    } else {
                        self.feet_pos.z = max_z;
                    }
                }
            }
        }

        let lim = self.arena_half_extent.max(2.0);
        self.feet_pos.x = self.feet_pos.x.clamp(-lim, lim);
        self.feet_pos.z = self.feet_pos.z.clamp(-lim, lim);

        // Vertical integration & walkable platform landing
        self.feet_pos.y += self.vel.y * dt;
        let mut support_y = 0.0_f32;
        for p in &self.platforms {
            if self.feet_pos.x >= p.min.x - self.radius
                && self.feet_pos.x <= p.max.x + self.radius
                && self.feet_pos.z >= p.min.z - self.radius
                && self.feet_pos.z <= p.max.z + self.radius
                && prev_feet_y >= p.max.y - 0.25
            {
                support_y = support_y.max(p.max.y);
            }
        }
        if self.feet_pos.y <= support_y {
            self.feet_pos.y = support_y;
            self.vel.y = 0.0;
            self.grounded = true;
        } else {
            self.grounded = false;
        }

        let horiz_speed = (self.vel.x * self.vel.x + self.vel.z * self.vel.z).sqrt();
        if self.grounded && horiz_speed > 0.4 {
            self.bob_phase += dt * horiz_speed * 2.1;
        } else {
            self.bob_phase *= (1.0 - 10.0 * dt).max(0.0);
        }
    }
}
