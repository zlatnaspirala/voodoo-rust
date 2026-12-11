//! Runtime-side application of replicated gameplay state.
//!
//! This module deliberately has no editor, windowing, or graphics-backend
//! dependency. GPU material updates are handed back to the caller so the
//! runtime can apply the same network packets on any platform.

use glam::{Quat, Vec3};
use voodoo_core::{MaterialId, Scene, VertexAnimMode};
use voodoo_net::ReplicationPacket;
use voodoo_physics::PhysicsWorld;

/// Applies authoritative replication packets to gameplay state.
///
/// Material changes are forwarded through `update_material` because the
/// renderer needs a live RHI device, which is owned by the platform layer.
pub fn apply_replication_packets(
    scene: &mut Scene,
    physics: &mut PhysicsWorld,
    packets: &[ReplicationPacket],
    mut update_material: impl FnMut(MaterialId, [f32; 4], f32, f32, [f32; 3]),
) {
    for packet in packets {
        match packet {
            ReplicationPacket::TransformSnapshot { entity_slot, pos, rot } => {
                let slot = *entity_slot as usize;
                if slot < scene.transforms.len() {
                    let entity = scene.transforms.entity_at_slot(slot);
                    if let Some(mut transform) = scene.transforms.local(entity) {
                        transform.translation = Vec3::from_array(*pos);
                        transform.rotation = Quat::from_array(*rot).normalize();
                        scene.transforms.set_local(entity, transform);
                    }
                }
            }
            ReplicationPacket::PositionSync { entity_slot, pos } => {
                let slot = *entity_slot as usize;
                if slot < scene.transforms.len() {
                    let entity = scene.transforms.entity_at_slot(slot);
                    if let Some(mut transform) = scene.transforms.local(entity) {
                        transform.translation = Vec3::from_array(*pos);
                        scene.transforms.set_local(entity, transform);
                    }
                }
            }
            ReplicationPacket::RotationSync { entity_slot, rot } => {
                let slot = *entity_slot as usize;
                if slot < scene.transforms.len() {
                    let entity = scene.transforms.entity_at_slot(slot);
                    if let Some(mut transform) = scene.transforms.local(entity) {
                        transform.rotation = Quat::from_array(*rot).normalize();
                        scene.transforms.set_local(entity, transform);
                    }
                }
            }
            ReplicationPacket::ScaleSync { entity_slot, scale } => {
                let slot = *entity_slot as usize;
                if slot < scene.transforms.len() {
                    let entity = scene.transforms.entity_at_slot(slot);
                    if let Some(mut transform) = scene.transforms.local(entity) {
                        transform.scale = Vec3::from_array(*scale);
                        scene.transforms.set_local(entity, transform);
                    }
                }
            }
            ReplicationPacket::VertexAnimSync {
                entity_slot, mode, speed, amplitude, frequency, morph_weight,
            } => {
                let slot = *entity_slot as usize;
                if slot < scene.transforms.len() {
                    let entity = scene.transforms.entity_at_slot(slot);
                    let parsed = match *mode {
                        1 => VertexAnimMode::Wave,
                        2 => VertexAnimMode::Tornado,
                        3 => VertexAnimMode::Pulse,
                        4 => VertexAnimMode::FlagFlutter,
                        5 => VertexAnimMode::MorphTarget,
                        _ => VertexAnimMode::None,
                    };
                    for instance in &mut scene.instances {
                        if instance.entity == entity {
                            instance.vertex_anim.mode = parsed;
                            instance.vertex_anim.speed = *speed;
                            instance.vertex_anim.amplitude = *amplitude;
                            instance.vertex_anim.frequency = *frequency;
                            instance.vertex_anim.morph_weight = morph_weight.clamp(0.0, 1.0);
                        }
                    }
                }
            }
            ReplicationPacket::SpriteAnimSync {
                entity_slot, enabled, start_frame, frame_count, fps, flip_x,
            } => {
                let slot = *entity_slot as usize;
                if slot < scene.transforms.len() {
                    let entity = scene.transforms.entity_at_slot(slot);
                    for instance in &mut scene.instances {
                        if instance.entity == entity {
                            instance.sprite.enabled = *enabled;
                            instance.sprite.start_frame = *start_frame;
                            instance.sprite.frame_count = (*frame_count).max(1);
                            instance.sprite.fps = fps.max(0.0);
                            instance.sprite.flip_x = *flip_x;
                        }
                    }
                }
            }
            ReplicationPacket::MaterialSync {
                entity_slot, base_color, metallic, roughness, emissive,
            } => {
                let slot = *entity_slot as usize;
                if slot < scene.transforms.len() {
                    let entity = scene.transforms.entity_at_slot(slot);
                    if let Some(material_id) = scene.instances.iter()
                        .find(|instance| instance.entity == entity)
                        .map(|instance| instance.material)
                    {
                        update_material(
                            material_id, *base_color, *metallic, *roughness, *emissive,
                        );
                    }
                }
            }
            ReplicationPacket::ApplyImpulseRpc { entity_slot, impulse } => {
                let slot = *entity_slot as usize;
                if slot < scene.transforms.len() {
                    let entity = scene.transforms.entity_at_slot(slot);
                    physics.apply_impulse(entity, Vec3::from_array(*impulse));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voodoo_core::Transform;

    #[test]
    fn applies_transform_snapshot_and_component_deltas() {
        let mut scene = Scene::new();
        let entity = scene.spawn_entity("remote-player", Transform::default(), None);
        let mut physics = PhysicsWorld::new(Vec3::ZERO);
        let packets = [
            ReplicationPacket::TransformSnapshot {
                entity_slot: 0,
                pos: [3.0, 4.0, 5.0],
                rot: [0.0, 0.0, 0.0, 1.0],
            },
            ReplicationPacket::ScaleSync {
                entity_slot: 0,
                scale: [2.0, 3.0, 4.0],
            },
        ];

        apply_replication_packets(&mut scene, &mut physics, &packets, |_, _, _, _, _| {
            panic!("no material update expected");
        });

        let transform = scene.transforms.local(entity).expect("entity transform");
        assert_eq!(transform.translation, Vec3::new(3.0, 4.0, 5.0));
        assert_eq!(transform.scale, Vec3::new(2.0, 3.0, 4.0));
    }
}
