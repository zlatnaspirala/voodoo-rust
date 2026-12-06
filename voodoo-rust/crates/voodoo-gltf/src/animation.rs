use glam::{Quat, Vec3};
use voodoo_core::{EntityId, TransformPool};

#[derive(Debug, Clone)]
pub enum AnimationValues {
    Translations(Vec<Vec3>),
    Rotations(Vec<Quat>),
    Scales(Vec<Vec3>),
}

#[derive(Debug, Clone)]
pub struct AnimationChannel {
    pub node_index: usize,
    pub timestamps: Vec<f32>,
    pub values: AnimationValues,
}

#[derive(Debug, Clone)]
pub struct AnimationClip {
    pub name: String,
    pub duration_sec: f32,
    pub channels: Vec<AnimationChannel>,
}

impl AnimationClip {
    /// Evaluates all channels at `time_sec` (looped over `duration_sec`) and updates
    /// matching node transforms in `TransformPool`.
    pub fn sample(
        &self,
        time_sec: f32,
        transforms: &mut TransformPool,
        node_entities: &[EntityId],
    ) {
        if self.duration_sec <= 1e-5 {
            return;
        }
        let t = time_sec.rem_euclid(self.duration_sec);

        for ch in &self.channels {
            let Some(&eid) = node_entities.get(ch.node_index) else {
                continue;
            };
            let Some(mut tr) = transforms.local(eid) else {
                continue;
            };
            if ch.timestamps.is_empty() {
                continue;
            }
            let (i0, i1, alpha) = find_keyframe_pair(&ch.timestamps, t);
            match &ch.values {
                AnimationValues::Translations(vals) if !vals.is_empty() => {
                    let a = vals[i0.min(vals.len() - 1)];
                    let b = vals[i1.min(vals.len() - 1)];
                    tr.translation = a.lerp(b, alpha);
                }
                AnimationValues::Rotations(vals) if !vals.is_empty() => {
                    let a = vals[i0.min(vals.len() - 1)];
                    let b = vals[i1.min(vals.len() - 1)];
                    tr.rotation = a.slerp(b, alpha).normalize();
                }
                AnimationValues::Scales(vals) if !vals.is_empty() => {
                    let a = vals[i0.min(vals.len() - 1)];
                    let b = vals[i1.min(vals.len() - 1)];
                    tr.scale = a.lerp(b, alpha);
                }
                _ => {}
            }
            transforms.set_local(eid, tr);
        }
    }
}

fn find_keyframe_pair(timestamps: &[f32], t: f32) -> (usize, usize, f32) {
    if timestamps.len() == 1 || t <= timestamps[0] {
        return (0, 0, 0.0);
    }
    let last = timestamps.len() - 1;
    if t >= timestamps[last] {
        return (last, last, 0.0);
    }
    for i in 0..last {
        let t0 = timestamps[i];
        let t1 = timestamps[i + 1];
        if t >= t0 && t <= t1 {
            let span = (t1 - t0).max(1e-6);
            return (i, i + 1, ((t - t0) / span).clamp(0.0, 1.0));
        }
    }
    (0, 0, 0.0)
}
