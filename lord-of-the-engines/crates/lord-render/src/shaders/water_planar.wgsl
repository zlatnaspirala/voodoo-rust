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

struct WaterUniforms {
    plane_height_size_scale_speed: vec4<f32>,
    shallow_color_dist: vec4<f32>,
    deep_color_enabled: vec4<f32>,
};

@group(0) @binding(0) var<uniform> cam: CameraUniforms;
@group(0) @binding(1) var<uniform> water: WaterUniforms;
@group(0) @binding(2) var planar_refl_tex: texture_2d<f32>;
@group(0) @binding(3) var water_sampler: sampler;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
};

@vertex
fn vs_water(@builtin(vertex_index) vid: u32) -> VsOut {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0)
    );
    let p = corners[vid] * water.plane_height_size_scale_speed.y;
    let world_pos = vec3<f32>(p.x, water.plane_height_size_scale_speed.x, p.y);
    var out: VsOut;
    out.clip_pos = cam.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    return out;
}

@fragment
fn fs_water(in: VsOut) -> @location(0) vec4<f32> {
    let t = cam.position_time.w * water.plane_height_size_scale_speed.w;
    let sc = water.plane_height_size_scale_speed.z;
    let w1 = sin(in.world_pos.x * sc * 3.1 + t * 1.4) * cos(in.world_pos.z * sc * 2.7 - t * 1.1);
    let w2 = cos(in.world_pos.x * sc * 6.4 - t * 2.1) * sin(in.world_pos.z * sc * 5.8 + t * 1.7);
    let n = normalize(vec3<f32>((w1 + w2) * 0.14, 1.0, (w2 - w1) * 0.14));

    let v = normalize(cam.position_time.xyz - in.world_pos);
    let fresnel = 0.02 + 0.98 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    let screen_uv = in.clip_pos.xy / cam.screen_near_far.xy;
    let refl_uv = clamp(vec2<f32>(screen_uv.x, 1.0 - screen_uv.y) + n.xz * water.shallow_color_dist.w, vec2<f32>(0.01), vec2<f32>(0.99));
    let refl = textureSample(planar_refl_tex, water_sampler, refl_uv).rgb;

    let base_water = mix(water.deep_color_enabled.rgb, water.shallow_color_dist.rgb, 0.35);
    let sun_h = normalize(v + normalize(vec3<f32>(0.45, 0.82, 0.35)));
    let sun_spec = pow(max(dot(n, sun_h), 0.0), 220.0) * 2.4;
    let final_col = mix(base_water, refl, fresnel) + vec3<f32>(1.0, 0.95, 0.86) * sun_spec;
    return vec4<f32>(final_col, 0.88);
}
