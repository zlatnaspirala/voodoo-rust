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

struct GpuCascade {
    light_view_proj: mat4x4<f32>,
    split_depth_bias: vec4<f32>,
};

struct ShadowUniforms {
    cascades: array<GpuCascade, 4>,
    sun_dir_softness: vec4<f32>,
    atlas_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> cam: CameraUniforms;
@group(0) @binding(1) var<uniform> shadow_u: ShadowUniforms;
@group(0) @binding(2) var depth_tex: texture_2d<f32>;
@group(0) @binding(3) var contact_out: texture_storage_2d<r32float, write>;

fn reconstruct_world(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, depth, 1.0);
    let w = cam.inv_view_proj * ndc;
    return w.xyz / max(w.w, 1e-5);
}

fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

@compute @workgroup_size(8, 8, 1)
fn cs_contact_shadows(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(contact_out);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let uv = (vec2<f32>(gid.xy) + 0.5) / vec2<f32>(dims);
    let depth = textureLoad(depth_tex, gid.xy, 0).x;
    if (depth >= 0.9999) {
        textureStore(contact_out, gid.xy, vec4<f32>(1.0, 0.0, 0.0, 0.0));
        return;
    }

    let world_pos = reconstruct_world(uv, depth);
    let light_dir = normalize(-shadow_u.sun_dir_softness.xyz);
    let max_dist = 0.65;
    let steps = 12u;
    let step_len = max_dist / f32(steps);
    let jitter = ign(vec2<f32>(gid.xy));

    var occlusion = 1.0;
    for (var i = 1u; i <= steps; i = i + 1u) {
        let t = (f32(i) + jitter * 0.5) * step_len;
        let sample_world = world_pos + light_dir * t;
        let clip = cam.view_proj * vec4<f32>(sample_world, 1.0);
        if (clip.w <= 0.001) {
            continue;
        }
        let ndc = clip.xyz / clip.w;
        let s_uv = ndc.xy * vec2<f32>(0.5, -0.5) + 0.5;
        if (s_uv.x < 0.0 || s_uv.x > 1.0 || s_uv.y < 0.0 || s_uv.y > 1.0) {
            break;
        }
        let s_coord = clamp(vec2<i32>(s_uv * vec2<f32>(dims)), vec2<i32>(0), vec2<i32>(dims) - 1);
        let scene_d = textureLoad(depth_tex, s_coord, 0).x;
        let delta = ndc.z - scene_d;
        if (delta > 0.00015 && delta < 0.015) {
            occlusion = 0.0;
            break;
        }
    }

    textureStore(contact_out, gid.xy, vec4<f32>(occlusion, 0.0, 0.0, 0.0));
}
