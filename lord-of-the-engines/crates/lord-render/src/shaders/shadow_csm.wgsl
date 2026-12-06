struct GpuCascade {
    light_view_proj: mat4x4<f32>,
    split_depth_bias: vec4<f32>,
};

struct ShadowUniforms {
    cascades: array<GpuCascade, 4>,
    sun_dir_softness: vec4<f32>,
    atlas_params: vec4<f32>,
};

struct CascadeIndex {
    index: u32,
    time_sec: f32,
    _pad1: u32,
    _pad2: u32,
};

struct GpuInstance {
    model: mat4x4<f32>,
    prev_model: mat4x4<f32>,
    world_sphere: vec4<f32>,
    anim_mode_speed_amp_freq: vec4<f32>,
    morph_weight_delta_pad: vec4<f32>,
    sprite_uv_rect: vec4<f32>,
    mesh_id: u32,
    material_id: u32,
    flags: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> shadow_u: ShadowUniforms;
@group(0) @binding(1) var<uniform> cascade_u: CascadeIndex;
@group(0) @binding(2) var<storage, read> instances: array<GpuInstance>;
@group(0) @binding(3) var<storage, read> visible_indices: array<u32>;
@group(0) @binding(4) var<storage, read> mega_verts_f32: array<f32>;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @builtin(vertex_index) vtx_idx: u32,
    @builtin(instance_index) draw_instance: u32,
};

@vertex
fn vs_shadow(in: VsIn) -> @builtin(position) vec4<f32> {
    let inst = instances[visible_indices[in.draw_instance]];
    var pos = in.position;
    let mode = u32(inst.anim_mode_speed_amp_freq.x + 0.5);
    let speed = inst.anim_mode_speed_amp_freq.y;
    let amp = inst.anim_mode_speed_amp_freq.z;
    let freq = inst.anim_mode_speed_amp_freq.w;
    let t = shadow_u.atlas_params.z;

    if (mode == 1u) {
        pos.y += sin(pos.x * freq + pos.z * (freq * 0.7) + t * speed) * amp;
    } else if (mode == 2u) {
        let h = clamp((pos.y + 1.5) * 0.5, 0.0, 2.5);
        let twist = sin(t * speed) * amp * 2.5 * h + pos.y * freq * 0.35;
        let c = cos(twist);
        let s = sin(twist);
        let pull = 1.0 + sin(t * speed * 1.4 + pos.y * freq) * amp * 0.25;
        pos = vec3<f32>((pos.x * c - pos.z * s) * pull, pos.y, (pos.x * s + pos.z * c) * pull);
    } else if (mode == 3u) {
        let p = 0.5 + 0.5 * sin(t * speed + length(pos) * freq);
        pos += in.normal * (p * amp);
    } else if (mode == 4u) {
        let anchor = clamp((pos.x + 1.0) * 0.5, 0.0, 1.0);
        let w = sin(pos.x * freq - t * speed) * cos(pos.y * freq * 0.6 + t * speed * 0.7);
        pos.z += w * amp * anchor;
    } else if (mode == 5u && inst.morph_weight_delta_pad.z > 0.5) {
        let target_vtx = u32(max(i32(in.vtx_idx) + i32(inst.morph_weight_delta_pad.y), 0));
        let base = target_vtx * 12u;
        let m_pos = vec3<f32>(mega_verts_f32[base], mega_verts_f32[base + 1u], mega_verts_f32[base + 2u]);
        pos = mix(pos, m_pos, clamp(inst.morph_weight_delta_pad.x, 0.0, 1.0));
    }

    let world_pos = inst.model * vec4<f32>(pos, 1.0);
    return shadow_u.cascades[cascade_u.index].light_view_proj * world_pos;
}
