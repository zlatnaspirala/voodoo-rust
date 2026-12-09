struct PostFxUniforms {
    screen_bloom_exposure_gamma: vec4<f32>,
    flags: vec4<u32>,
    motion_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> post: PostFxUniforms;
@group(0) @binding(1) var hdr_tex: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;
@group(0) @binding(3) var motion_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32(vid >> 1u) * 4 - 1);
    var out: VsOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn agx_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_postfx(in: VsOut) -> @location(0) vec4<f32> {
    if (post.flags.w == 0u) {
        let raw = textureSampleLevel(hdr_tex, linear_sampler, in.uv, 0.0).rgb;
        return vec4<f32>(clamp(raw, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    }

    let texel = 1.0 / post.screen_bloom_exposure_gamma.xy;
    var hdr = textureSampleLevel(hdr_tex, linear_sampler, in.uv, 0.0).rgb;

    // Per-object & camera velocity-driven HDR motion blur
    if (post.flags.z != 0u && post.motion_params.x > 0.001) {
        let dims_i = vec2<i32>(post.screen_bloom_exposure_gamma.xy);
        let max_coord = max(dims_i - vec2<i32>(1), vec2<i32>(0));
        let tc = clamp(vec2<i32>(in.pos.xy), vec2<i32>(0), max_coord);
        var vel = textureLoad(motion_tex, tc, 0).xy;

        let dilate = 3;
        let v0 = textureLoad(motion_tex, clamp(tc + vec2<i32>(-dilate, -dilate), vec2<i32>(0), max_coord), 0).xy;
        let v1 = textureLoad(motion_tex, clamp(tc + vec2<i32>( dilate, -dilate), vec2<i32>(0), max_coord), 0).xy;
        let v2 = textureLoad(motion_tex, clamp(tc + vec2<i32>(-dilate,  dilate), vec2<i32>(0), max_coord), 0).xy;
        let v3 = textureLoad(motion_tex, clamp(tc + vec2<i32>( dilate,  dilate), vec2<i32>(0), max_coord), 0).xy;
        if (dot(v0, v0) > dot(vel, vel)) { vel = v0; }
        if (dot(v1, v1) > dot(vel, vel)) { vel = v1; }
        if (dot(v2, v2) > dot(vel, vel)) { vel = v2; }
        if (dot(v3, v3) > dot(vel, vel)) { vel = v3; }

        vel *= post.motion_params.x;
        let speed = length(vel);
        let max_blur = 0.045;
        if (speed > 0.0004) {
            if (speed > max_blur) {
                vel = vel * (max_blur / speed);
            }
            var accum = hdr;
            let taps = 8;
            for (var i = 1; i < taps; i = i + 1) {
                let t = f32(i) / f32(taps - 1) - 0.5;
                let sample_uv = clamp(in.uv + vel * t, vec2<f32>(0.001), vec2<f32>(0.999));
                accum += textureSampleLevel(hdr_tex, linear_sampler, sample_uv, 0.0).rgb;
            }
            hdr = accum / f32(taps);
        }
    }

    // Dual-tap Kawase bloom approximation around bright highlights
    if (post.flags.x != 0u) {
        let offsets = array<vec2<f32>, 4>(
            vec2<f32>(-2.0, -2.0), vec2<f32>(2.0, -2.0),
            vec2<f32>(-2.0, 2.0), vec2<f32>(2.0, 2.0)
        );
        var bloom = vec3<f32>(0.0);
        for (var i = 0; i < 4; i = i + 1) {
            let s = textureSampleLevel(hdr_tex, linear_sampler, in.uv + offsets[i] * texel, 0.0).rgb;
            let lum = dot(s, vec3<f32>(0.2126, 0.7152, 0.0722));
            bloom += s * max(lum - 0.85, 0.0);
        }
        hdr += (bloom * 0.25) * post.screen_bloom_exposure_gamma.z;
    }

    let exposed = hdr * post.screen_bloom_exposure_gamma.w;
    let mapped = agx_tonemap(exposed);
    return vec4<f32>(mapped, 1.0);
}
