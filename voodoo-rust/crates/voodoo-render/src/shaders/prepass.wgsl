struct CameraUniforms {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    frustum_planes: array<vec4<f32>, 6>,
    position_time: vec4<f32>,
    screen_near_far: vec4<f32>,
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

struct GpuMaterial {
    base_color: vec4<f32>,
    emissive_ior: vec4<f32>,
    metallic_roughness_trans_pad: vec4<f32>,
    base_color_uv: vec4<f32>,
    normal_uv: vec4<f32>,
    roughness_uv: vec4<f32>,
    metallic_uv: vec4<f32>,
    ao_uv: vec4<f32>,
    orm_uv: vec4<f32>,
    displacement_uv: vec4<f32>,
    uv_scale_offset: vec4<f32>,
    texture_flags: vec4<u32>,
    extra_texture_flags: vec4<u32>,
};

@group(0) @binding(0) var<uniform> cam: CameraUniforms;
@group(0) @binding(1) var<storage, read> instances: array<GpuInstance>;
@group(0) @binding(2) var<storage, read> visible_indices: array<u32>;
@group(0) @binding(3) var<storage, read> materials: array<GpuMaterial>;
@group(0) @binding(4) var<storage, read> mega_verts_f32: array<f32>;
@group(0) @binding(5) var sprite_atlas_tex: texture_2d<f32>;
@group(0) @binding(6) var material_atlas_tex: texture_2d<f32>;
@group(0) @binding(7) var material_atlas_sampler: sampler;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @builtin(vertex_index) vtx_idx: u32,
    @builtin(instance_index) draw_instance: u32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) curr_clip: vec4<f32>,
    @location(2) prev_clip: vec4<f32>,
    @location(3) @interpolate(flat) mat_id: u32,
    @location(4) @interpolate(flat) inst_flags: u32,
    @location(5) sprite_uv: vec2<f32>,
    @location(6) uv: vec2<f32>,
    @location(7) world_tangent: vec4<f32>,
    @location(8) world_pos: vec3<f32>,
};

struct DeformedVertex {
    pos: vec3<f32>,
    norm: vec3<f32>,
};

fn deform_vertex(pos_in: vec3<f32>, norm_in: vec3<f32>, vtx_idx: u32, inst: GpuInstance, t: f32) -> DeformedVertex {
    var pos = pos_in;
    var norm = norm_in;
    let mode = u32(inst.anim_mode_speed_amp_freq.x + 0.5);
    let speed = inst.anim_mode_speed_amp_freq.y;
    let amp = inst.anim_mode_speed_amp_freq.z;
    let freq = inst.anim_mode_speed_amp_freq.w;

    if (mode == 1u) {
        // Wave
        let phase = pos.x * freq + pos.z * (freq * 0.7) + t * speed;
        pos.y += sin(phase) * amp;
        norm = normalize(norm + vec3<f32>(-cos(phase) * amp * freq * 0.6, 0.0, -cos(phase) * amp * freq * 0.4));
    } else if (mode == 2u) {
        // Tornado vortex twist
        let h = clamp((pos.y + 1.5) * 0.5, 0.0, 2.5);
        let twist = sin(t * speed) * amp * 2.5 * h + pos.y * freq * 0.35;
        let c = cos(twist);
        let s = sin(twist);
        let pull = 1.0 + sin(t * speed * 1.4 + pos.y * freq) * amp * 0.25;
        pos = vec3<f32>((pos.x * c - pos.z * s) * pull, pos.y, (pos.x * s + pos.z * c) * pull);
        norm = normalize(vec3<f32>(norm.x * c - norm.z * s, norm.y, norm.x * s + norm.z * c));
    } else if (mode == 3u) {
        // Pulse
        let p = 0.5 + 0.5 * sin(t * speed + length(pos) * freq);
        pos += norm * (p * amp);
    } else if (mode == 4u) {
        // FlagFlutter
        let anchor = clamp((pos.x + 1.0) * 0.5, 0.0, 1.0);
        let w = sin(pos.x * freq - t * speed) * cos(pos.y * freq * 0.6 + t * speed * 0.7);
        pos.z += w * amp * anchor;
    } else if (mode == 5u && inst.morph_weight_delta_pad.z > 0.5) {
        // MorphTarget (morphTo)
        let target_vtx = u32(max(i32(vtx_idx) + i32(inst.morph_weight_delta_pad.y), 0));
        let base = target_vtx * 12u;
        let m_pos = vec3<f32>(mega_verts_f32[base], mega_verts_f32[base + 1u], mega_verts_f32[base + 2u]);
        let m_norm = vec3<f32>(mega_verts_f32[base + 3u], mega_verts_f32[base + 4u], mega_verts_f32[base + 5u]);
        let w = clamp(inst.morph_weight_delta_pad.x, 0.0, 1.0);
        pos = mix(pos, m_pos, w);
        norm = normalize(mix(norm, m_norm, w));
    }
    return DeformedVertex(pos, norm);
}

fn material_uv(uv: vec2<f32>, rect: vec4<f32>, transform: vec4<f32>) -> vec2<f32> {
    return rect.xy + fract(uv * transform.xy + transform.zw) * rect.zw;
}

fn parallax_uv(mat: GpuMaterial, uv: vec2<f32>, view_dir: vec3<f32>, world_normal: vec3<f32>, world_tangent: vec4<f32>) -> vec2<f32> {
    let displacement_uv = material_uv(uv, mat.displacement_uv, mat.uv_scale_offset);
    // Explicit gradients keep atlas sampling valid when the material flag varies per fragment.
    let displacement_dx = dpdx(displacement_uv);
    let displacement_dy = dpdy(displacement_uv);
    if (mat.extra_texture_flags.z == 0u) {
        return uv;
    }
    let n = normalize(world_normal);
    let t = normalize(world_tangent.xyz - n * dot(n, world_tangent.xyz));
    let b = normalize(cross(n, t)) * world_tangent.w;
    let view_ts = vec3<f32>(dot(view_dir, t), dot(view_dir, b), max(dot(view_dir, n), 0.15));
    let height = textureSampleGrad(material_atlas_tex, material_atlas_sampler,
        displacement_uv, displacement_dx, displacement_dy).r;
    return uv - (view_ts.xy / view_ts.z) * ((height - 0.5) * 0.035);
}

fn mapped_normal(mat: GpuMaterial, uv: vec2<f32>, world_normal: vec3<f32>, world_tangent: vec4<f32>) -> vec3<f32> {
    let normal_uv = material_uv(uv, mat.normal_uv, mat.uv_scale_offset);
    // Derivatives are evaluated before the potentially non-uniform texture flag branch.
    let normal_dx = dpdx(normal_uv);
    let normal_dy = dpdy(normal_uv);
    if (mat.texture_flags.y == 0u) {
        return normalize(world_normal);
    }
    var tangent_normal = textureSampleGrad(material_atlas_tex, material_atlas_sampler,
        normal_uv, normal_dx, normal_dy).xyz * 2.0 - 1.0;
    if ((mat.extra_texture_flags.w & 1u) != 0u) {
        tangent_normal.y = -tangent_normal.y;
    }
    let n = normalize(world_normal);
    let t = normalize(world_tangent.xyz - n * dot(n, world_tangent.xyz));
    let b = normalize(cross(n, t)) * world_tangent.w;
    return normalize(t * tangent_normal.x + b * tangent_normal.y + n * tangent_normal.z);
}

fn oct_encode(n_in: vec3<f32>) -> vec2<f32> {
    var n = n_in / (abs(n_in.x) + abs(n_in.y) + abs(n_in.z) + 1e-6);
    if (n.z < 0.0) {
        let sx = select(-1.0, 1.0, n.x >= 0.0);
        let sy = select(-1.0, 1.0, n.y >= 0.0);
        let ox = (1.0 - abs(n.y)) * sx;
        let oy = (1.0 - abs(n.x)) * sy;
        n.x = ox;
        n.y = oy;
    }
    return n.xy * 0.5 + 0.5;
}

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let inst_idx = visible_indices[in.draw_instance];
    let inst = instances[inst_idx];
    let def_curr = deform_vertex(in.position, in.normal, in.vtx_idx, inst, cam.position_time.w);
    let def_prev = deform_vertex(in.position, in.normal, in.vtx_idx, inst, max(cam.position_time.w - 0.016, 0.0));
    let world_pos = inst.model * vec4<f32>(def_curr.pos, 1.0);
    let prev_world = inst.prev_model * vec4<f32>(def_prev.pos, 1.0);
    let curr_clip = cam.view_proj * world_pos;
    let prev_clip = cam.prev_view_proj * prev_world;

    var out: VsOut;
    out.clip_pos = curr_clip;
    out.world_pos = world_pos.xyz;
    out.world_normal = normalize((inst.model * vec4<f32>(def_curr.norm, 0.0)).xyz);
    out.world_tangent = vec4<f32>(
        normalize((inst.model * vec4<f32>(in.tangent.xyz, 0.0)).xyz),
        in.tangent.w
    );
    out.uv = in.uv;
    out.curr_clip = curr_clip;
    out.prev_clip = prev_clip;
    out.mat_id = inst.material_id;
    out.inst_flags = inst.flags;
    out.sprite_uv = select(
        in.uv,
        mix(inst.sprite_uv_rect.xy, inst.sprite_uv_rect.zw, in.uv),
        (inst.flags & 4u) != 0u
    );
    return out;
}

struct FsOut {
    @location(0) normal_roughness: vec4<f32>,
    @location(1) motion_vectors: vec2<f32>,
};

@fragment
fn fs_main(in: VsOut) -> FsOut {
    if ((in.inst_flags & 4u) != 0u) {
        let dims = vec2<f32>(textureDimensions(sprite_atlas_tex, 0));
        let tc = clamp(vec2<i32>(in.sprite_uv * dims), vec2<i32>(0), vec2<i32>(dims) - 1);
        let alpha = textureLoad(sprite_atlas_tex, tc, 0).a;
        if (alpha < 0.15) {
            discard;
        }
    }

    let mat = materials[in.mat_id];
    let view_dir = normalize(cam.position_time.xyz - in.world_pos);
    let material_coord = parallax_uv(mat, in.uv, view_dir, in.world_normal, in.world_tangent);
    let mapped_n = mapped_normal(mat, material_coord, in.world_normal, in.world_tangent);
    let oct_n = oct_encode(mapped_n);

    // Compute explicit atlas gradients outside material-flag branches. Material IDs and
    // texture flags can differ between neighboring fragments, so implicit-derivative
    // textureSample() is not valid in those branches.
    let orm_uv = material_uv(material_coord, mat.orm_uv, mat.uv_scale_offset);
    let roughness_uv = material_uv(material_coord, mat.roughness_uv, mat.uv_scale_offset);
    let metallic_uv = material_uv(material_coord, mat.metallic_uv, mat.uv_scale_offset);
    let orm_dx = dpdx(orm_uv);
    let orm_dy = dpdy(orm_uv);
    let roughness_dx = dpdx(roughness_uv);
    let roughness_dy = dpdy(roughness_uv);
    let metallic_dx = dpdx(metallic_uv);
    let metallic_dy = dpdy(metallic_uv);

    var roughness = mat.metallic_roughness_trans_pad.y;
    var metallic = mat.metallic_roughness_trans_pad.x;
    if (mat.extra_texture_flags.y != 0u) {
        let orm = textureSampleGrad(material_atlas_tex, material_atlas_sampler,
            orm_uv, orm_dx, orm_dy);
        roughness *= orm.g;
        metallic *= orm.b;
    }
    if (mat.texture_flags.z != 0u) {
        roughness *= textureSampleGrad(material_atlas_tex, material_atlas_sampler,
            roughness_uv, roughness_dx, roughness_dy).r;
    }
    if (mat.texture_flags.w != 0u) {
        metallic *= textureSampleGrad(material_atlas_tex, material_atlas_sampler,
            metallic_uv, metallic_dx, metallic_dy).r;
    }
    roughness = clamp(roughness, 0.04, 1.0);
    metallic = clamp(metallic, 0.0, 1.0);
    let curr_ndc = in.curr_clip.xy / max(in.curr_clip.w, 1e-5);
    let prev_ndc = in.prev_clip.xy / max(in.prev_clip.w, 1e-5);
    let velocity = (curr_ndc - prev_ndc) * vec2<f32>(0.5, -0.5);

    var out: FsOut;
    out.normal_roughness = vec4<f32>(
        oct_n.x,
        oct_n.y,
        roughness,
        metallic
    );
    out.motion_vectors = velocity;
    return out;
}
