struct ScreenUniforms {
    screen_size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> u_screen: ScreenUniforms;
@group(0) @binding(1) var u_tex: texture_2d<f32>;
@group(0) @binding(2) var u_sampler: sampler;

struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color_u32: u32,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

fn srgb_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    let low = srgb / 12.92;
    let high = pow((srgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, srgb <= vec3<f32>(0.04045));
}

fn premul_srgb_to_linear(c: vec4<f32>) -> vec4<f32> {
    if c.a <= 0.0001 {
        return vec4<f32>(0.0);
    }
    let straight = clamp(c.rgb / c.a, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(srgb_to_linear(straight) * c.a, c.a);
}

fn unpack_rgba8(c: u32) -> vec4<f32> {
    let r = f32(c & 255u) / 255.0;
    let g = f32((c >> 8u) & 255u) / 255.0;
    let b = f32((c >> 16u) & 255u) / 255.0;
    let a = f32((c >> 24u) & 255u) / 255.0;
    return premul_srgb_to_linear(vec4<f32>(r, g, b, a));
}

@vertex
fn vs_egui(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = vec4<f32>(
        2.0 * in.pos.x / u_screen.screen_size.x - 1.0,
        1.0 - 2.0 * in.pos.y / u_screen.screen_size.y,
        0.0,
        1.0
    );
    out.uv = in.uv;
    out.color = unpack_rgba8(in.color_u32);
    return out;
}

@fragment
fn fs_egui(in: VsOut) -> @location(0) vec4<f32> {
    let tex = premul_srgb_to_linear(textureSample(u_tex, u_sampler, in.uv));
    return tex * in.color;
}
