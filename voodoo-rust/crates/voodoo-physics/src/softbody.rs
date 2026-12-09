use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoftBodyKind {
    VolumetricGel,
    Cloth,
}

#[derive(Debug, Clone, Copy)]
pub struct SoftParticle {
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub vel: Vec3,
    pub rest_local: Vec3,
    pub inv_mass: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct DistanceConstraint {
    pub a: usize,
    pub b: usize,
    pub rest_len: f32,
    pub compliance: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct SphereObstacle {
    pub center: Vec3,
    pub radius: f32,
}

/// Real-time Extended Position Based Dynamics (XPBD) softbody & cloth solver.
/// Welds coincident mesh seams into unique physical particles, solves structural + bending +
/// volumetric pressure recovery constraints, handles floor & sphere obstacles, and recomputes
/// smooth vertex normals for direct GPU vertex-buffer streaming.
pub struct SoftBodyMesh {
    pub kind: SoftBodyKind,
    pub particles: Vec<SoftParticle>,
    pub vertex_to_particle: Vec<usize>,
    pub constraints: Vec<DistanceConstraint>,
    pub triangles: Vec<[usize; 3]>,
    pub compliance: f32,
    pub volume_stiffness: f32,
    pub damping: f32,
    pub floor_y: f32,
    pub restitution: f32,
    pub friction: f32,
    pub wind: Vec3,
    pub obstacles: Vec<SphereObstacle>,
    normal_scratch: Vec<Vec3>,
}

impl SoftBodyMesh {
    pub fn from_indexed_mesh(
        positions: &[[f32; 3]],
        indices: &[u32],
        world_offset: Vec3,
        kind: SoftBodyKind,
        compliance: f32,
    ) -> Self {
        let mut particles = Vec::new();
        let mut weld_map: HashMap<(i32, i32, i32), usize> = HashMap::new();
        let mut vertex_to_particle = Vec::with_capacity(positions.len());

        for p in positions {
            let key = (
                (p[0] * 2000.0).round() as i32,
                (p[1] * 2000.0).round() as i32,
                (p[2] * 2000.0).round() as i32,
            );
            let pid = *weld_map.entry(key).or_insert_with(|| {
                let id = particles.len();
                let local = Vec3::from_array(*p);
                let wpos = local + world_offset;
                particles.push(SoftParticle {
                    pos: wpos,
                    prev_pos: wpos,
                    vel: Vec3::ZERO,
                    rest_local: local,
                    inv_mass: 1.0,
                });
                id
            });
            vertex_to_particle.push(pid);
        }

        // Compute rest center of mass so rest_local is centered cleanly
        if !particles.is_empty() {
            let com = particles.iter().map(|p| p.rest_local).sum::<Vec3>() / particles.len() as f32;
            for p in &mut particles {
                p.rest_local -= com;
            }
        }

        let mut triangles = Vec::new();
        let mut edge_set: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); particles.len()];

        for tri in indices.chunks_exact(3) {
            let a = vertex_to_particle[tri[0] as usize];
            let b = vertex_to_particle[tri[1] as usize];
            let c = vertex_to_particle[tri[2] as usize];
            if a == b || b == c || c == a {
                continue;
            }
            triangles.push([a, b, c]);
            for &(u, v) in &[(a, b), (b, c), (c, a)] {
                let pair = if u < v { (u, v) } else { (v, u) };
                if edge_set.insert(pair) {
                    adj[pair.0].push(pair.1);
                    adj[pair.1].push(pair.0);
                }
            }
        }

        let mut constraints = Vec::with_capacity(edge_set.len() * 2);
        for &(a, b) in &edge_set {
            let rest_len = (particles[a].pos - particles[b].pos).length().max(1e-4);
            constraints.push(DistanceConstraint {
                a,
                b,
                rest_len,
                compliance,
            });
        }

        // 2-hop bending constraints prevent collapse/crease folding
        let mut bend_set: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (i, nbrs) in adj.iter().enumerate() {
            for &n1 in nbrs {
                for &n2 in &adj[n1] {
                    if n2 != i && !edge_set.contains(&(i.min(n2), i.max(n2))) {
                        let pair = (i.min(n2), i.max(n2));
                        if bend_set.insert(pair) {
                            let rest_len =
                                (particles[pair.0].pos - particles[pair.1].pos).length().max(1e-4);
                            constraints.push(DistanceConstraint {
                                a: pair.0,
                                b: pair.1,
                                rest_len,
                                compliance: compliance * 4.5,
                            });
                        }
                    }
                }
            }
        }

        // Internal cross-struts stabilize volumetric cubes/spheres under heavy bounce
        if kind == SoftBodyKind::VolumetricGel && particles.len() > 8 {
            let step = (particles.len() / 24).max(1);
            let half = particles.len() / 2;
            for i in (0..half).step_by(step) {
                let opp = (i + half) % particles.len();
                if i != opp {
                    let rest_len = (particles[i].pos - particles[opp].pos).length().max(1e-4);
                    constraints.push(DistanceConstraint {
                        a: i,
                        b: opp,
                        rest_len,
                        compliance: compliance * 1.8,
                    });
                }
            }
        }

        let particle_count = particles.len();
        Self {
            kind,
            particles,
            vertex_to_particle,
            constraints,
            triangles,
            compliance,
            volume_stiffness: match kind {
                SoftBodyKind::VolumetricGel => 0.14,
                SoftBodyKind::Cloth => 0.0,
            },
            damping: 0.35,
            floor_y: 0.02,
            restitution: 0.55,
            friction: 0.72,
            wind: Vec3::ZERO,
            obstacles: Vec::new(),
            normal_scratch: vec![Vec3::ZERO; particle_count],
        }
    }

    /// Pins particles near the top edge (useful for cloth banners & flags).
    pub fn pin_top_row(&mut self, tolerance: f32) {
        let max_y = self
            .particles
            .iter()
            .map(|p| p.pos.y)
            .fold(f32::MIN, f32::max);
        for p in &mut self.particles {
            if p.pos.y >= max_y - tolerance {
                p.inv_mass = 0.0;
                p.vel = Vec3::ZERO;
            }
        }
    }

    /// Pins selected corner particles at the highest Y coordinates.
    pub fn pin_top_corners(&mut self, x_span_ratio: f32) {
        let max_y = self
            .particles
            .iter()
            .map(|p| p.pos.y)
            .fold(f32::MIN, f32::max);
        let max_abs_x = self
            .particles
            .iter()
            .map(|p| p.rest_local.x.abs())
            .fold(0.0_f32, f32::max);
        let threshold_x = max_abs_x * x_span_ratio.clamp(0.0, 1.0);
        for p in &mut self.particles {
            if p.pos.y >= max_y - 0.05 && p.rest_local.x.abs() >= threshold_x {
                p.inv_mass = 0.0;
                p.vel = Vec3::ZERO;
            }
        }
    }

    pub fn set_compliance(&mut self, structural_compliance: f32) {
        self.compliance = structural_compliance.max(0.0);
        let count = self.constraints.len();
        for (i, c) in self.constraints.iter_mut().enumerate() {
            let ratio = if i * 2 < count { 1.0 } else { 3.2 };
            c.compliance = self.compliance * ratio;
        }
    }

    pub fn reset_drop(&mut self, world_offset: Vec3) {
        for p in &mut self.particles {
            if p.inv_mass > 0.0 {
                let target = p.rest_local + world_offset;
                p.pos = target;
                p.prev_pos = target;
                p.vel = Vec3::ZERO;
            }
        }
    }

    pub fn apply_poke_impulse(&mut self, origin: Vec3, radius: f32, impulse: Vec3) {
        let r2 = radius.max(0.1) * radius.max(0.1);
        for p in &mut self.particles {
            if p.inv_mass == 0.0 {
                continue;
            }
            let d2 = (p.pos - origin).length_squared();
            if d2 <= r2 {
                let falloff = 1.0 - (d2 / r2).sqrt();
                p.vel += impulse * falloff;
            }
        }
    }

    pub fn step(&mut self, dt: f32, gravity: Vec3) {
        if self.particles.is_empty() {
            return;
        }
        let substeps = 6;
        let clamped_dt = dt.clamp(1.0 / 240.0, 1.0 / 30.0);
        let sub_dt = clamped_dt / substeps as f32;
        let inv_dt2 = 1.0 / (sub_dt * sub_dt);

        for _ in 0..substeps {
            // 1. External forces & semi-implicit prediction
            for (idx, p) in self.particles.iter_mut().enumerate() {
                if p.inv_mass == 0.0 {
                    p.prev_pos = p.pos;
                    continue;
                }
                let flutter = if self.kind == SoftBodyKind::Cloth {
                    let phase = p.pos.x * 1.4 + p.pos.y * 0.9 + idx as f32 * 0.07;
                    self.wind * (0.7 + 0.5 * phase.sin())
                } else {
                    self.wind
                };
                p.vel += (gravity + flutter) * sub_dt;
                p.prev_pos = p.pos;
                p.pos += p.vel * sub_dt;
            }

            // 2. XPBD distance constraints (structural + bend + struts)
            for c in &self.constraints {
                let wa = self.particles[c.a].inv_mass;
                let wb = self.particles[c.b].inv_mass;
                let w_sum = wa + wb;
                if w_sum <= 1e-8 {
                    continue;
                }
                let pa = self.particles[c.a].pos;
                let pb = self.particles[c.b].pos;
                let delta = pa - pb;
                let len = delta.length();
                if len <= 1e-6 {
                    continue;
                }
                let err = len - c.rest_len;
                let alpha = c.compliance * inv_dt2;
                let corr = (-err / (w_sum + alpha)) * (delta / len);
                if wa > 0.0 {
                    self.particles[c.a].pos += corr * wa;
                }
                if wb > 0.0 {
                    self.particles[c.b].pos -= corr * wb;
                }
            }

            // 3. Soft volumetric shape recovery (squishy gel memory without rigid drift)
            if self.kind == SoftBodyKind::VolumetricGel && self.volume_stiffness > 0.0 {
                let mut com = Vec3::ZERO;
                let mut active = 0.0_f32;
                for p in &self.particles {
                    if p.inv_mass > 0.0 {
                        com += p.pos;
                        active += 1.0;
                    }
                }
                if active > 0.0 {
                    com /= active;
                    let blend = (self.volume_stiffness * 0.22).clamp(0.0, 0.35);
                    for p in &mut self.particles {
                        if p.inv_mass > 0.0 {
                            let goal = com + p.rest_local;
                            p.pos = p.pos.lerp(goal, blend);
                        }
                    }
                }
            }

            // 4. Floor & sphere obstacle collision projection
            for p in &mut self.particles {
                if p.inv_mass == 0.0 {
                    continue;
                }
                if p.pos.y < self.floor_y {
                    p.pos.y = self.floor_y;
                    let dx = p.pos.x - p.prev_pos.x;
                    let dz = p.pos.z - p.prev_pos.z;
                    p.pos.x = p.prev_pos.x + dx * (1.0 - self.friction).clamp(0.0, 1.0);
                    p.pos.z = p.prev_pos.z + dz * (1.0 - self.friction).clamp(0.0, 1.0);
                }
                for obs in &self.obstacles {
                    let diff = p.pos - obs.center;
                    let dist = diff.length();
                    if dist < obs.radius && dist > 1e-5 {
                        p.pos = obs.center + (diff / dist) * obs.radius;
                    }
                }
            }

            // 5. Velocity derivation & damping
            let damp = (1.0 - self.damping * sub_dt).clamp(0.85, 1.0);
            for p in &mut self.particles {
                if p.inv_mass == 0.0 {
                    continue;
                }
                let mut v = (p.pos - p.prev_pos) / sub_dt;
                if p.pos.y <= self.floor_y + 0.002 && p.vel.y < -0.5 {
                    v.y = (-p.vel.y * self.restitution).max(v.y);
                }
                p.vel = v * damp;
            }
        }
    }

    /// Recomputes smooth particle normals from deformed triangles and writes `[pos, normal]`
    /// for every original mesh vertex index.
    pub fn write_to_mesh(&mut self, mut write_vertex: impl FnMut(usize, [f32; 3], [f32; 3])) {
        self.normal_scratch.resize(self.particles.len(), Vec3::ZERO);
        self.normal_scratch.fill(Vec3::ZERO);
        for &[a, b, c] in &self.triangles {
            let pa = self.particles[a].pos;
            let pb = self.particles[b].pos;
            let pc = self.particles[c].pos;
            let face_n = (pb - pa).cross(pc - pa);
            self.normal_scratch[a] += face_n;
            self.normal_scratch[b] += face_n;
            self.normal_scratch[c] += face_n;
        }
        for n in &mut self.normal_scratch {
            let len = n.length();
            if len > 1e-6 {
                *n /= len;
            } else {
                *n = Vec3::Y;
            }
        }
        for (vi, &pid) in self.vertex_to_particle.iter().enumerate() {
            let p = self.particles[pid].pos;
            let n = self.normal_scratch[pid];
            write_vertex(vi, p.to_array(), n.to_array());
        }
    }
}
