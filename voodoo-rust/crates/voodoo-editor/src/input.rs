use glam::Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraControlMode {
    #[default]
    Orbit,
    FirstPerson,
    ThirdPerson,
    FlyMachine,
    Platformer2D,
    Ortho2D,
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
