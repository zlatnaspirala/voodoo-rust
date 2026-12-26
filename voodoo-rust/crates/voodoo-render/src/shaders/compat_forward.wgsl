struct CompatFrameUniforms {
    view_proj: mat4x4<f32>,
    cam_pos_time: vec4<f32>,
    sun_dir_intensity: vec4<f32>,
    sun_color_exposure: vec4<f32>,
    point_pos_range: vec4<f32>,
    point_color_intensity: vec4<f32>,
};

struct CompatDrawUniforms {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    emissive_metallic_pad: vec4<f32>,
    rough_flags_isortho: vec4<f32>,
    anim_mode_speed_amp_freq: vec4<f32>,
    sprite_uv_rect: vec4<f32>,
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

@group(0) @binding(0) var<uniform> frame: CompatFrameUniforms;
@group(0) @binding(1) var<uniform> inst: CompatDrawUniforms;
@group(0) @binding(2) var sprite_atlas_tex: texture_2d<f32>;
@group(0) @binding(3) var sprite_sampler: sampler;
@group(0) @binding(4) var material_atlas_tex: texture_2d<f32>;
@group(0) @binding(5) var material_sampler: sampler;
@group(0) @binding(6) var video_texture: texture_2d<f32>;
@group(0) @binding(7) var video_sampler: sampler;
@group(0) @binding(8) var camera_target_texture: texture_2d<f32>;
@group(0) @binding(9) var camera_target_sampler: sampler;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) sprite_flag: f32,
    @location(4) world_tangent: vec4<f32>,
};

const PI: f32 = 3.14159265359;

fn material_uv(uv: vec2<f32>, rect: vec4<f32>) -> vec2<f32> {
    return rect.xy + fract(uv * inst.uv_scale_offset.xy + inst.uv_scale_offset.zw) * rect.zw;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

fn parallax_uv(uv: vec2<f32>, view_dir: vec3<f32>, world_normal: vec3<f32>, world_tangent: vec4<f32>) -> vec2<f32> {
    if (inst.extra_texture_flags.z == 0u) {
        return uv;
    }
    let n = normalize(world_normal);
    let t = normalize(world_tangent.xyz - n * dot(n, world_tangent.xyz));
    let b = normalize(cross(n, t)) * world_tangent.w;
    let view_ts = vec3<f32>(dot(view_dir, t), dot(view_dir, b), max(dot(view_dir, n), 0.15));
    let height = textureSample(material_atlas_tex, material_sampler,
        material_uv(uv, inst.displacement_uv)).r;
    return uv - (view_ts.xy / view_ts.z) * ((height - 0.5) * 0.035);
}

fn mapped_normal(uv: vec2<f32>, world_normal: vec3<f32>, world_tangent: vec4<f32>) -> vec3<f32> {
    if (inst.texture_flags.y == 0u) {
        return normalize(world_normal);
    }
    var tangent_normal = textureSample(material_atlas_tex, material_sampler,
        material_uv(uv, inst.normal_uv)).xyz * 2.0 - 1.0;
    if ((inst.extra_texture_flags.w & 1u) != 0u) {
        tangent_normal.y = -tangent_normal.y;
    }
    let n = normalize(world_normal);
    let t = normalize(world_tangent.xyz - n * dot(n, world_tangent.xyz));
    let b = normalize(cross(n, t)) * world_tangent.w;
    return normalize(t * tangent_normal.x + b * tangent_normal.y + n * tangent_normal.z);
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 0.00001);
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    let g1 = n_dot_v / max(n_dot_v * (1.0 - k) + k, 0.0001);
    let g2 = n_dot_l / max(n_dot_l * (1.0 - k) + k, 0.0001);
    return g1 * g2;
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn agx_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var pos = in.position;
    var norm = in.normal;
    let mode = i32(inst.anim_mode_speed_amp_freq.x + 0.5);
    let speed = inst.anim_mode_speed_amp_freq.y;
    let amp = inst.anim_mode_speed_amp_freq.z;
    let freq = inst.anim_mode_speed_amp_freq.w;
    let t = frame.cam_pos_time.w;

    if (mode == 1) {
        let phase = pos.x * freq + pos.z * (freq * 0.7) + t * speed;
        pos.y = pos.y + sin(phase) * amp;
        norm = normalize(norm + vec3<f32>(-cos(phase) * amp * freq * 0.6, 0.0, -cos(phase) * amp * freq * 0.4));
    } else if (mode == 2) {
        let h = clamp((pos.y + 1.5) * 0.5, 0.0, 2.5);
        let twist = sin(t * speed) * amp * 2.5 * h + pos.y * freq * 0.35;
        let c = cos(twist);
        let s = sin(twist);
        let pull = 1.0 + sin(t * speed * 1.4 + pos.y * freq) * amp * 0.25;
        pos = vec3<f32>((pos.x * c - pos.z * s) * pull, pos.y, (pos.x * s + pos.z * c) * pull);
        norm = normalize(vec3<f32>(norm.x * c - norm.z * s, norm.y, norm.x * s + norm.z * c));
    } else if (mode == 3) {
        let p = 0.5 + 0.5 * sin(t * speed + length(pos) * freq);
        pos = pos + norm * (p * amp);
    } else if (mode == 4) {
        let anchor = clamp((pos.x + 1.0) * 0.5, 0.0, 1.0);
        let w = sin(pos.x * freq - t * speed) * cos(pos.y * freq * 0.6 + t * speed * 0.7);
        pos.z = pos.z + w * amp * anchor;
    }

    let wp = (inst.model * vec4<f32>(pos, 1.0)).xyz;
    var out: VsOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.world_normal = normalize((inst.model * vec4<f32>(norm, 0.0)).xyz);
    out.world_tangent = vec4<f32>(
        normalize((inst.model * vec4<f32>(in.tangent.xyz, 0.0)).xyz),
        in.tangent.w
    );
    let is_sprite = inst.rough_flags_isortho.y > 0.5;
    if (is_sprite) {
        out.uv = mix(inst.sprite_uv_rect.xy, inst.sprite_uv_rect.zw, in.uv);
        out.sprite_flag = 1.0;
    } else {
        out.uv = in.uv;
        out.sprite_flag = 0.0;
    }
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let v = normalize(frame.cam_pos_time.xyz - in.world_pos);
    let material_coord = parallax_uv(in.uv, v, in.world_normal, in.world_tangent);
    let n = mapped_normal(material_coord, in.world_normal, in.world_tangent);
    var albedo = inst.base_color.rgb;
    if (inst.texture_flags.x != 0u) {
        let texel = textureSample(material_atlas_tex, material_sampler,
            material_uv(material_coord, inst.base_color_uv));
        albedo *= srgb_to_linear(texel.rgb);
    }
    if ((inst.extra_texture_flags.w & 2u) != 0u) {
        let video_uv = fract(material_coord * inst.uv_scale_offset.xy + inst.uv_scale_offset.zw);
        let video_texel = textureSample(video_texture, video_sampler, video_uv);
        albedo *= srgb_to_linear(video_texel.rgb);
    }
    if ((inst.extra_texture_flags.w & 4u) != 0u) {
        let camera_uv = fract(in.uv * inst.uv_scale_offset.xy + inst.uv_scale_offset.zw);
        let camera_texel = textureSample(camera_target_texture, camera_target_sampler, camera_uv);
        albedo *= camera_texel.rgb;
    }
    var sprite_emissive = vec3<f32>(0.0);

    if (in.sprite_flag > 0.5) {
        let texel = textureSample(sprite_atlas_tex, sprite_sampler, in.uv);
        if (texel.a < 0.15) {
            discard;
        }
        albedo = texel.rgb * inst.base_color.rgb;
        sprite_emissive = albedo * 0.25;
    }

    var metallic = inst.emissive_metallic_pad.w;
    var roughness = inst.rough_flags_isortho.x;
    var ao = 1.0;
    if (inst.extra_texture_flags.y != 0u) {
        let orm = textureSample(material_atlas_tex, material_sampler,
            material_uv(material_coord, inst.orm_uv));
        ao *= orm.r;
        roughness *= orm.g;
        metallic *= orm.b;
    }
    if (inst.texture_flags.z != 0u) {
        roughness *= textureSample(material_atlas_tex, material_sampler,
            material_uv(material_coord, inst.roughness_uv)).r;
    }
    if (inst.texture_flags.w != 0u) {
        metallic *= textureSample(material_atlas_tex, material_sampler,
            material_uv(material_coord, inst.metallic_uv)).r;
    }
    if (inst.extra_texture_flags.x != 0u) {
        ao *= textureSample(material_atlas_tex, material_sampler,
            material_uv(material_coord, inst.ao_uv)).r;
    }
    metallic = clamp(metallic, 0.0, 1.0);
    roughness = clamp(roughness, 0.04, 1.0);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);

    // Primary directional sun light
    let sun_l = normalize(-frame.sun_dir_intensity.xyz);
    let sun_h = normalize(v + sun_l);
    let ndotl = max(dot(n, sun_l), 0.0);
    let ndotv = max(dot(n, v), 0.001);
    let ndoth = max(dot(n, sun_h), 0.0);
    let d = distribution_ggx(ndoth, roughness);
    let g = geometry_smith(ndotv, ndotl, roughness);
    let f = fresnel_schlick(max(dot(sun_h, v), 0.0), f0);
    let spec = (d * g * f) / max(4.0 * ndotv * ndotl, 0.001);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    var lo = (kd * albedo / PI + spec) * (frame.sun_color_exposure.rgb * frame.sun_dir_intensity.w) * ndotl;

    // Optional accent point light
    if (frame.point_color_intensity.w > 0.001) {
        let to_p = frame.point_pos_range.xyz - in.world_pos;
        let dist = length(to_p);
        let p_dir = to_p / max(dist, 0.001);
        let ratio = clamp(1.0 - pow(dist / max(frame.point_pos_range.w, 0.01), 4.0), 0.0, 1.0);
        let atten = (ratio * ratio) / max(dist * dist + 0.05, 0.05);
        let p_ndotl = max(dot(n, p_dir), 0.0);
        lo = lo + (albedo / PI) * (frame.point_color_intensity.rgb * frame.point_color_intensity.w * atten) * p_ndotl;
    }

    // Sky hemisphere ambient + aerial fog + AgX tonemap directly to surface
    let sky_up = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(vec3<f32>(0.07, 0.08, 0.11), vec3<f32>(0.26, 0.36, 0.55), sky_up) * albedo * ao * (1.0 - metallic * 0.65);
    let cam_dist = length(frame.cam_pos_time.xyz - in.world_pos);
    let fog_f = clamp(cam_dist / 140.0, 0.0, 1.0);
    let hdr = mix(ambient + lo + inst.emissive_metallic_pad.rgb + sprite_emissive, vec3<f32>(0.16, 0.22, 0.32), fog_f * fog_f * 0.38);
    let mapped = agx_tonemap(hdr * frame.sun_color_exposure.w);
    return vec4<f32>(mapped, 1.0);
}
