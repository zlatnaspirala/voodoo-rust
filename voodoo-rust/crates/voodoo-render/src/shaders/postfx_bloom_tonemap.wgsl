struct PostFxUniforms {
    screen_bloom_exposure_gamma: vec4<f32>,
    flags: vec4<u32>,
};

@group(0) @binding(0) var<uniform> post: PostFxUniforms;
@group(0) @binding(1) var hdr_tex: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;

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
    let texel = 1.0 / post.screen_bloom_exposure_gamma.xy;
    var hdr = textureSample(hdr_tex, linear_sampler, in.uv).rgb;

    // Dual-tap Kawase bloom approximation around bright highlights
    if (post.flags.x != 0u) {
        let offsets = array<vec2<f32>, 4>(
            vec2<f32>(-2.0, -2.0), vec2<f32>(2.0, -2.0),
            vec2<f32>(-2.0, 2.0), vec2<f32>(2.0, 2.0)
        );
        var bloom = vec3<f32>(0.0);
        for (var i = 0; i < 4; i = i + 1) {
            let s = textureSample(hdr_tex, linear_sampler, in.uv + offsets[i] * texel).rgb;
            let lum = dot(s, vec3<f32>(0.2126, 0.7152, 0.0722));
            bloom += s * max(lum - 0.85, 0.0);
        }
        hdr += (bloom * 0.25) * post.screen_bloom_exposure_gamma.z;
    }

    let exposed = hdr * post.screen_bloom_exposure_gamma.w;
    let mapped = agx_tonemap(exposed);
    return vec4<f32>(mapped, 1.0);
}
