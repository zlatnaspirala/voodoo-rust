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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BvhChannel {
    Xpos,
    Ypos,
    Zpos,
    Xrot,
    Yrot,
    Zrot,
}

/// Parses an ASCII BVH motion capture file into joint names and an [`AnimationClip`].
pub fn parse_bvh_animation(
    name: &str,
    bvh_text: &str,
    speed: f32,
) -> Option<(Vec<String>, AnimationClip)> {
    let mut joint_names: Vec<String> = Vec::new();
    let mut joint_channels: Vec<(usize, Vec<BvhChannel>)> = Vec::new();
    let mut lines = bvh_text.lines();

    let mut frame_count: usize = 0;
    let mut frame_time: f32 = 1.0 / 30.0;
    let mut in_motion = false;
    let mut frame_samples: Vec<Vec<f32>> = Vec::new();

    for raw_line in &mut lines {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if !in_motion {
            if line == "MOTION" {
                in_motion = true;
                continue;
            }
            if let Some(rest) = line.strip_prefix("ROOT").or_else(|| line.strip_prefix("JOINT")) {
                let jname = rest.trim().to_string();
                if !jname.is_empty() {
                    joint_names.push(jname);
                }
            } else if line.starts_with("CHANNELS") && !joint_names.is_empty() {
                let mut parts = line.split_whitespace();
                let _kw = parts.next();
                let _count = parts.next();
                let mut chs = Vec::new();
                for tok in parts {
                    let ch = match tok {
                        "Xposition" => Some(BvhChannel::Xpos),
                        "Yposition" => Some(BvhChannel::Ypos),
                        "Zposition" => Some(BvhChannel::Zpos),
                        "Xrotation" => Some(BvhChannel::Xrot),
                        "Yrotation" => Some(BvhChannel::Yrot),
                        "Zrotation" => Some(BvhChannel::Zrot),
                        _ => None,
                    };
                    if let Some(c) = ch {
                        chs.push(c);
                    }
                }
                if !chs.is_empty() {
                    joint_channels.push((joint_names.len() - 1, chs));
                }
            }
        } else if let Some(rest) = line.strip_prefix("Frames:") {
            frame_count = rest.trim().parse::<usize>().unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("Frame Time:") {
            frame_time = rest.trim().parse::<f32>().unwrap_or(1.0 / 30.0).max(1e-4);
        } else {
            let nums: Vec<f32> = line
                .split_whitespace()
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            if !nums.is_empty() {
                frame_samples.push(nums);
            }
        }
    }

    if joint_channels.is_empty() || frame_samples.is_empty() {
        return None;
    }

    let total_frames = if frame_count > 0 {
        frame_samples.len().min(frame_count)
    } else {
        frame_samples.len()
    };
    let effective_dt = frame_time / speed.abs().max(0.05);
    let timestamps: Vec<f32> = (0..total_frames)
        .map(|i| i as f32 * effective_dt)
        .collect();
    let duration_sec = (total_frames.saturating_sub(1) as f32 * effective_dt).max(effective_dt);

    let mut channels = Vec::new();
    let mut offset = 0usize;

    for (joint_idx, ch_list) in &joint_channels {
        let ch_len = ch_list.len();
        let has_pos = ch_list.iter().any(|c| {
            matches!(c, BvhChannel::Xpos | BvhChannel::Ypos | BvhChannel::Zpos)
        });
        let has_rot = ch_list.iter().any(|c| {
            matches!(c, BvhChannel::Xrot | BvhChannel::Yrot | BvhChannel::Zrot)
        });

        let mut positions = if has_pos {
            Vec::with_capacity(total_frames)
        } else {
            Vec::new()
        };
        let mut rotations = if has_rot {
            Vec::with_capacity(total_frames)
        } else {
            Vec::new()
        };

        for frame in &frame_samples[..total_frames] {
            let mut pos = Vec3::ZERO;
            let mut rot = Quat::IDENTITY;
            for (ci, ch) in ch_list.iter().enumerate() {
                let val = frame.get(offset + ci).copied().unwrap_or(0.0);
                match ch {
                    BvhChannel::Xpos => pos.x = val,
                    BvhChannel::Ypos => pos.y = val,
                    BvhChannel::Zpos => pos.z = val,
                    BvhChannel::Xrot => rot *= Quat::from_rotation_x(val.to_radians()),
                    BvhChannel::Yrot => rot *= Quat::from_rotation_y(val.to_radians()),
                    BvhChannel::Zrot => rot *= Quat::from_rotation_z(val.to_radians()),
                }
            }
            if has_pos {
                positions.push(pos);
            }
            if has_rot {
                rotations.push(rot.normalize());
            }
        }

        if has_pos {
            channels.push(AnimationChannel {
                node_index: *joint_idx,
                timestamps: timestamps.clone(),
                values: AnimationValues::Translations(positions),
            });
        }
        if has_rot {
            channels.push(AnimationChannel {
                node_index: *joint_idx,
                timestamps: timestamps.clone(),
                values: AnimationValues::Rotations(rotations),
            });
        }

        offset += ch_len;
    }

    Some((
        joint_names,
        AnimationClip {
            name: name.to_string(),
            duration_sec,
            channels,
        },
    ))
}

