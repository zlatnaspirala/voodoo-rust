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

struct GpuLight {
    position_range: vec4<f32>,
    direction_kind: vec4<f32>,
    color_intensity: vec4<f32>,
    cone_shadow: vec4<f32>,
};

struct GpuCascade {
    light_view_proj: mat4x4<f32>,
    split_depth_bias: vec4<f32>,
};

struct ShadowUniforms {
    cascades: array<GpuCascade, 4>,
    sun_dir_softness: vec4<f32>,
    atlas_params: vec4<f32>,
};

struct ClusterMask {
    bits: vec4<u32>,
};

@group(0) @binding(0) var<uniform> cam: CameraUniforms;
@group(0) @binding(1) var<storage, read> instances: array<GpuInstance>;
@group(0) @binding(2) var<storage, read> visible_indices: array<u32>;
@group(0) @binding(3) var<storage, read> materials: array<GpuMaterial>;
@group(0) @binding(4) var<storage, read> lights: array<GpuLight>;
@group(0) @binding(5) var<storage, read> cluster_masks: array<ClusterMask>;
@group(0) @binding(6) var<uniform> shadow_u: ShadowUniforms;
@group(0) @binding(7) var csm_tex: texture_depth_2d_array;
@group(0) @binding(8) var csm_cmp_sampler: sampler_comparison;
@group(0) @binding(10) var contact_shadow_tex: texture_2d<f32>;
@group(0) @binding(11) var<storage, read> mega_verts_f32: array<f32>;
@group(0) @binding(12) var sprite_atlas_tex: texture_2d<f32>;
@group(0) @binding(13) var material_atlas_tex: texture_2d<f32>;
@group(0) @binding(14) var material_atlas_sampler: sampler;
@group(0) @binding(15) var video_texture: texture_2d<f32>;
@group(0) @binding(16) var video_sampler: sampler;
@group(0) @binding(17) var camera_target_texture: texture_2d<f32>;
@group(0) @binding(18) var camera_target_sampler: sampler;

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
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) mat_id: u32,
    @location(4) @interpolate(flat) inst_flags: u32,
    @location(5) world_tangent: vec4<f32>,
};

const PI: f32 = 3.14159265359;

const POISSON_16: array<vec2<f32>, 16> = array<vec2<f32>, 16>(
    vec2<f32>(-0.94201624, -0.39906216), vec2<f32>(0.94558609, -0.76890725),
    vec2<f32>(-0.09418410, -0.92938870), vec2<f32>(0.34495938, 0.29387760),
    vec2<f32>(-0.91588581, 0.45771432), vec2<f32>(-0.81544232, -0.87912464),
    vec2<f32>(-0.38277543, 0.27676845), vec2<f32>(0.97484398, 0.75648379),
    vec2<f32>(0.44323325, -0.97511554), vec2<f32>(0.53742981, -0.47373420),
    vec2<f32>(-0.26496911, -0.41893023), vec2<f32>(0.79197514, 0.19090188),
    vec2<f32>(-0.24188840, 0.99706507), vec2<f32>(-0.81409955, 0.91437590),
    vec2<f32>(0.19984126, 0.78641367), vec2<f32>(0.14383161, -0.14100790)
);

fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

fn material_uv(uv: vec2<f32>, rect: vec4<f32>, transform: vec4<f32>) -> vec2<f32> {
    let tiled = fract(uv * transform.xy + transform.zw);
    return rect.xy + tiled * rect.zw;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

fn parallax_uv(mat: GpuMaterial, uv: vec2<f32>, view_dir: vec3<f32>, world_normal: vec3<f32>, world_tangent: vec4<f32>) -> vec2<f32> {
    let displacement_uv = material_uv(uv, mat.displacement_uv, mat.uv_scale_offset);
    // Evaluate derivatives before the potentially non-uniform material flag branch.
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
    let offset = (view_ts.xy / view_ts.z) * ((height - 0.5) * 0.035);
    return uv - offset;
}

fn mapped_normal(mat: GpuMaterial, uv: vec2<f32>, world_normal: vec3<f32>, world_tangent: vec4<f32>) -> vec3<f32> {
    let normal_uv = material_uv(uv, mat.normal_uv, mat.uv_scale_offset);
    // Derivatives are evaluated before the potentially non-uniform texture flag branch.
    let normal_dx = dpdx(normal_uv);
    let normal_dy = dpdy(normal_uv);
    if (mat.texture_flags.y == 0u) {
        return normalize(world_normal);
    }
    var tangent_normal = textureSampleGrad(
        material_atlas_tex,
        material_atlas_sampler,
        normal_uv,
        normal_dx,
        normal_dy
    ).xyz * 2.0 - 1.0;
    if ((mat.extra_texture_flags.w & 1u) != 0u) {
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
    let denom = (n_dot_h * n_dot_h * (a2 - 1.0) + 1.0);
    return a2 / max(PI * denom * denom, 1e-6);
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    let g1 = n_dot_v / max(n_dot_v * (1.0 - k) + k, 1e-5);
    let g2 = n_dot_l / max(n_dot_l * (1.0 - k) + k, 1e-5);
    return g1 * g2;
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (1.0 - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn eval_pcss_csm(world_pos: vec3<f32>, n: vec3<f32>, view_z: f32, pixel: vec2<f32>) -> f32 {
    var cascade = 3;
    for (var c = 0; c < 4; c = c + 1) {
        if (-view_z <= shadow_u.cascades[c].split_depth_bias.x) {
            cascade = c;
            break;
        }
    }
    let l_dir = normalize(-shadow_u.sun_dir_softness.xyz);
    let ndotl = max(dot(n, l_dir), 0.0);
    let bias = shadow_u.cascades[cascade].split_depth_bias.y * (1.5 - ndotl);
    let sc = shadow_u.cascades[cascade].light_view_proj * vec4<f32>(world_pos + n * bias * 8.0, 1.0);
    let ndc = sc.xyz / max(sc.w, 1e-5);
    let uv = ndc.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }

    let angle = ign(pixel) * 6.2831853;
    let rot = mat2x2<f32>(vec2<f32>(cos(angle), -sin(angle)), vec2<f32>(sin(angle), cos(angle)));
    let search_radius = shadow_u.sun_dir_softness.w * 0.004;

    // Stage 1: Blocker Search. Depth textures use textureLoad for raw depth;
    // filtering samplers are not compatible with ordinary depth sampling.
    let shadow_dims = vec2<f32>(textureDimensions(csm_tex, 0));
    var blocker_sum = 0.0;
    var blockers = 0.0;
    for (var i = 0; i < 8; i = i + 1) {
        let off = rot * POISSON_16[i] * search_radius;
        let sample_uv = clamp(uv + off, vec2<f32>(0.0), vec2<f32>(1.0) - 1.0 / shadow_dims);
        let sample_coord = vec2<i32>(sample_uv * shadow_dims);
        let d = textureLoad(csm_tex, sample_coord, cascade, 0);
        if (d < ndc.z - bias) {
            blocker_sum += d;
            blockers += 1.0;
        }
    }
    if (blockers < 0.5) {
        return 1.0;
    }

    // Stage 2: Variable-penumbra PCF
    let avg_blocker = blocker_sum / blockers;
    let penumbra = clamp((ndc.z - avg_blocker) / max(avg_blocker, 1e-4), 0.05, 1.0);
    let filter_r = penumbra * shadow_u.sun_dir_softness.w * 0.006;

    var shadow = 0.0;
    for (var i = 0; i < 16; i = i + 1) {
        let off = rot * POISSON_16[i] * filter_r;
        shadow += textureSampleCompareLevel(csm_tex, csm_cmp_sampler, uv + off, cascade, ndc.z - bias);
    }
    return shadow / 16.0;
}

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let inst = instances[visible_indices[in.draw_instance]];
    var pos = in.position;
    var norm = in.normal;
    let mode = u32(inst.anim_mode_speed_amp_freq.x + 0.5);
    let speed = inst.anim_mode_speed_amp_freq.y;
    let amp = inst.anim_mode_speed_amp_freq.z;
    let freq = inst.anim_mode_speed_amp_freq.w;
    let t = cam.position_time.w;

    if (mode == 1u) {
        let phase = pos.x * freq + pos.z * (freq * 0.7) + t * speed;
        pos.y += sin(phase) * amp;
        norm = normalize(norm + vec3<f32>(-cos(phase) * amp * freq * 0.6, 0.0, -cos(phase) * amp * freq * 0.4));
    } else if (mode == 2u) {
        let h = clamp((pos.y + 1.5) * 0.5, 0.0, 2.5);
        let twist = sin(t * speed) * amp * 2.5 * h + pos.y * freq * 0.35;
        let c = cos(twist);
        let s = sin(twist);
        let pull = 1.0 + sin(t * speed * 1.4 + pos.y * freq) * amp * 0.25;
        pos = vec3<f32>((pos.x * c - pos.z * s) * pull, pos.y, (pos.x * s + pos.z * c) * pull);
        norm = normalize(vec3<f32>(norm.x * c - norm.z * s, norm.y, norm.x * s + norm.z * c));
    } else if (mode == 3u) {
        let p = 0.5 + 0.5 * sin(t * speed + length(pos) * freq);
        pos += norm * (p * amp);
    } else if (mode == 4u) {
        let anchor = clamp((pos.x + 1.0) * 0.5, 0.0, 1.0);
        let w = sin(pos.x * freq - t * speed) * cos(pos.y * freq * 0.6 + t * speed * 0.7);
        pos.z += w * amp * anchor;
    } else if (mode == 5u && inst.morph_weight_delta_pad.z > 0.5) {
        let target_vtx = u32(max(i32(in.vtx_idx) + i32(inst.morph_weight_delta_pad.y), 0));
        let base = target_vtx * 12u;
        let m_pos = vec3<f32>(mega_verts_f32[base], mega_verts_f32[base + 1u], mega_verts_f32[base + 2u]);
        let m_norm = vec3<f32>(mega_verts_f32[base + 3u], mega_verts_f32[base + 4u], mega_verts_f32[base + 5u]);
        let w = clamp(inst.morph_weight_delta_pad.x, 0.0, 1.0);
        pos = mix(pos, m_pos, w);
        norm = normalize(mix(norm, m_norm, w));
    }

    let world_pos = (inst.model * vec4<f32>(pos, 1.0)).xyz;
    var out: VsOut;
    out.clip_pos = cam.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.world_normal = normalize((inst.model * vec4<f32>(norm, 0.0)).xyz);
    out.world_tangent = vec4<f32>(
        normalize((inst.model * vec4<f32>(in.tangent.xyz, 0.0)).xyz),
        in.tangent.w
    );
    out.uv = select(
        in.uv,
        mix(inst.sprite_uv_rect.xy, inst.sprite_uv_rect.zw, in.uv),
        (inst.flags & 4u) != 0u
    );
    out.mat_id = inst.material_id;
    out.inst_flags = inst.flags;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let mat = materials[in.mat_id];
    let v = normalize(cam.position_time.xyz - in.world_pos);
    let material_coord = parallax_uv(mat, in.uv, v, in.world_normal, in.world_tangent);
    let base_uv = material_uv(material_coord, mat.base_color_uv, mat.uv_scale_offset);
    let orm_uv = material_uv(material_coord, mat.orm_uv, mat.uv_scale_offset);
    let roughness_uv = material_uv(material_coord, mat.roughness_uv, mat.uv_scale_offset);
    let metallic_uv = material_uv(material_coord, mat.metallic_uv, mat.uv_scale_offset);
    let ao_uv = material_uv(material_coord, mat.ao_uv, mat.uv_scale_offset);
    // Compute atlas gradients before any material-flag branches. Material IDs and flags
    // can vary between neighboring fragments, so implicit-derivative sampling is invalid.
    let base_dx = dpdx(base_uv);
    let base_dy = dpdy(base_uv);
    let video_uv = fract(material_coord * mat.uv_scale_offset.xy + mat.uv_scale_offset.zw);
    let video_dx = dpdx(video_uv);
    let video_dy = dpdy(video_uv);
    let orm_dx = dpdx(orm_uv);
    let orm_dy = dpdy(orm_uv);
    let roughness_dx = dpdx(roughness_uv);
    let roughness_dy = dpdy(roughness_uv);
    let metallic_dx = dpdx(metallic_uv);
    let metallic_dy = dpdy(metallic_uv);
    let ao_dx = dpdx(ao_uv);
    let ao_dy = dpdy(ao_uv);
    var albedo = mat.base_color.rgb;
    if (mat.texture_flags.x != 0u) {
        let base_sample = textureSampleGrad(material_atlas_tex, material_atlas_sampler,
            base_uv, base_dx, base_dy);
        albedo *= srgb_to_linear(base_sample.rgb);
    }
    if ((mat.extra_texture_flags.w & 2u) != 0u) {
        let video_sample = textureSampleGrad(video_texture, video_sampler,
            video_uv, video_dx, video_dy);
        albedo *= srgb_to_linear(video_sample.rgb);
    }
    if ((mat.extra_texture_flags.w & 4u) != 0u) {
        let camera_sample = textureSampleGrad(camera_target_texture, camera_target_sampler,
            video_uv, video_dx, video_dy);
        albedo *= camera_sample.rgb;
    }
    let n = mapped_normal(mat, material_coord, in.world_normal, in.world_tangent);
    var sprite_emissive = vec3<f32>(0.0);
    if ((in.inst_flags & 4u) != 0u) {
        let dims = vec2<f32>(textureDimensions(sprite_atlas_tex, 0));
        let tc = clamp(vec2<i32>(in.uv * dims), vec2<i32>(0), vec2<i32>(dims) - 1);
        let texel = textureLoad(sprite_atlas_tex, tc, 0);
        if (texel.a < 0.15) {
            discard;
        }
        albedo = texel.rgb * mat.base_color.rgb;
        sprite_emissive = albedo * 0.25;
    }
    var metallic = mat.metallic_roughness_trans_pad.x;
    var roughness = mat.metallic_roughness_trans_pad.y;
    var ao = 1.0;
    if (mat.extra_texture_flags.y != 0u) {
        let orm = textureSampleGrad(material_atlas_tex, material_atlas_sampler,
            orm_uv, orm_dx, orm_dy);
        ao *= orm.r;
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
    if (mat.extra_texture_flags.x != 0u) {
        ao *= textureSampleGrad(material_atlas_tex, material_atlas_sampler,
            ao_uv, ao_dx, ao_dy).r;
    }
    let roughness_clamped = clamp(roughness, 0.04, 1.0);
    metallic = clamp(metallic, 0.0, 1.0);
    roughness = roughness_clamped;
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);

    let view_z = (cam.view * vec4<f32>(in.world_pos, 1.0)).z;
    let screen_uv = in.clip_pos.xy / cam.screen_near_far.xy;
    let near = cam.screen_near_far.z;
    let far = cam.screen_near_far.w;
    let z_slice = u32(clamp(log(max(-view_z, near) / near) / log(far / near) * 24.0, 0.0, 23.0));
    let cx = u32(clamp(screen_uv.x * 16.0, 0.0, 15.0));
    let cy = u32(clamp(screen_uv.y * 9.0, 0.0, 8.0));
    let cluster_idx = cx + cy * 16u + z_slice * 144u;
    let mask = cluster_masks[cluster_idx].bits;

    let contact_coord = vec2<i32>(in.clip_pos.xy);
    let contact = textureLoad(contact_shadow_tex, contact_coord, 0).x;
    let csm_shadow = eval_pcss_csm(in.world_pos, n, view_z, in.clip_pos.xy);
    let dir_shadow = min(csm_shadow, mix(0.25, 1.0, contact));

    var lo = vec3<f32>(0.0);
    for (var word = 0u; word < 4u; word = word + 1u) {
        var bits = mask[word];
        while (bits != 0u) {
            let bit = countTrailingZeros(bits);
            bits &= (bits - 1u);
            let li = word * 32u + bit;
            let light = lights[li];
            let kind = u32(light.direction_kind.w + 0.5);

            var l_dir = normalize(-light.direction_kind.xyz);
            var atten = 1.0;
            if (kind != 0u) {
                let to_l = light.position_range.xyz - in.world_pos;
                let dist = length(to_l);
                l_dir = to_l / max(dist, 1e-4);
                let ratio = clamp(1.0 - pow(dist / max(light.position_range.w, 0.01), 4.0), 0.0, 1.0);
                atten = (ratio * ratio) / max(dist * dist + 0.05, 0.05);
                if (kind == 2u) {
                    let cos_a = dot(-l_dir, normalize(light.direction_kind.xyz));
                    atten *= clamp((cos_a - light.cone_shadow.y) / max(light.cone_shadow.x - light.cone_shadow.y, 0.001), 0.0, 1.0);
                }
            }

            let h = normalize(v + l_dir);
            let ndotl = max(dot(n, l_dir), 0.0);
            let ndotv = max(dot(n, v), 0.001);
            let ndoth = max(dot(n, h), 0.0);
            let d = distribution_ggx(ndoth, roughness);
            let g = geometry_smith(ndotv, ndotl, roughness);
            let f = fresnel_schlick(max(dot(h, v), 0.0), f0);
            let spec = (d * g * f) / max(4.0 * ndotv * ndotl, 0.001);
            let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
            let radiance = light.color_intensity.rgb * light.color_intensity.w * atten;
            let vis = select(1.0, dir_shadow, kind == 0u);
            lo += (kd * albedo / PI + spec) * radiance * ndotl * vis;
        }
    }

    // Procedural Sky Hemisphere IBL + Volumetric Aerial Perspective
    let sky_up = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient_ibl = mix(vec3<f32>(0.06, 0.07, 0.09), vec3<f32>(0.24, 0.34, 0.52), sky_up) * albedo * ao * (1.0 - metallic * 0.65);
    let is_ortho = cam.proj[3][3] > 0.5;
    let fog_dist = select(clamp((-view_z) / 140.0, 0.0, 1.0), 0.12, is_ortho);
    let fog_color = vec3<f32>(0.18, 0.25, 0.36);
    let color = mix(ambient_ibl + lo + mat.emissive_ior.rgb + sprite_emissive, fog_color, fog_dist * fog_dist * 0.45);
    return vec4<f32>(color, 1.0);
}
