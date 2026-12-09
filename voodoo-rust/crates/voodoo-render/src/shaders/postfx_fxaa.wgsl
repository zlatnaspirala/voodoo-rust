struct PostFxUniforms {
    screen_bloom_exposure_gamma: vec4<f32>,
    flags: vec4<u32>,
    motion_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> post: PostFxUniforms;
@group(0) @binding(1) var ldr_tex: texture_2d<f32>;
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

fn fxaa_luma(rgb: vec3<f32>) -> f32 {
    let perceptual = sqrt(max(rgb, vec3<f32>(0.0)));
    return dot(perceptual, vec3<f32>(0.299, 0.587, 0.114));
}

@fragment
fn fs_fxaa(in: VsOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / max(post.screen_bloom_exposure_gamma.xy, vec2<f32>(1.0));
    let rgbM = textureSampleLevel(ldr_tex, linear_sampler, in.uv, 0.0).rgb;

    if (post.flags.y == 0u || post.flags.w == 0u) {
        return vec4<f32>(rgbM, 1.0);
    }

    let lumaM = fxaa_luma(rgbM);
    let lumaN = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, in.uv + vec2<f32>(0.0, -texel.y), 0.0).rgb);
    let lumaS = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, in.uv + vec2<f32>(0.0,  texel.y), 0.0).rgb);
    let lumaW = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, in.uv + vec2<f32>(-texel.x, 0.0), 0.0).rgb);
    let lumaE = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, in.uv + vec2<f32>( texel.x, 0.0), 0.0).rgb);

    let rangeMin = min(lumaM, min(min(lumaN, lumaS), min(lumaW, lumaE)));
    let rangeMax = max(lumaM, max(max(lumaN, lumaS), max(lumaW, lumaE)));
    let lumaRange = rangeMax - rangeMin;

    // Early out on low-contrast interior pixels
    if (lumaRange < max(0.0312, rangeMax * 0.125)) {
        return vec4<f32>(rgbM, 1.0);
    }

    let lumaNW = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, in.uv + vec2<f32>(-texel.x, -texel.y), 0.0).rgb);
    let lumaNE = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, in.uv + vec2<f32>( texel.x, -texel.y), 0.0).rgb);
    let lumaSW = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, in.uv + vec2<f32>(-texel.x,  texel.y), 0.0).rgb);
    let lumaSE = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, in.uv + vec2<f32>( texel.x,  texel.y), 0.0).rgb);

    let lumaNS = lumaN + lumaS;
    let lumaWE = lumaW + lumaE;
    let subpixNSWE = lumaNS + lumaWE;
    let subpixNWSWNESE = (lumaNW + lumaNE) + (lumaSW + lumaSE);
    let subpixLumaAvg = (2.0 * subpixNSWE + subpixNWSWNESE) / 12.0;
    let subpixC = clamp(abs(subpixLumaAvg - lumaM) / lumaRange, 0.0, 1.0);
    let subpixT = (-2.0 * subpixC + 3.0) * subpixC * subpixC;
    let subpixOffset = subpixT * subpixT * 0.75;

    let edgeHorz = abs(-2.0 * lumaW + lumaNW + lumaSW)
                 + abs(-2.0 * lumaM + lumaN  + lumaS ) * 2.0
                 + abs(-2.0 * lumaE + lumaNE + lumaSE);
    let edgeVert = abs(-2.0 * lumaN + lumaNW + lumaNE)
                 + abs(-2.0 * lumaM + lumaW  + lumaE ) * 2.0
                 + abs(-2.0 * lumaS + lumaSW + lumaSE);
    let isHorz = edgeHorz >= edgeVert;

    let luma1 = select(lumaW, lumaN, isHorz);
    let luma2 = select(lumaE, lumaS, isHorz);
    let grad1 = luma1 - lumaM;
    let grad2 = luma2 - lumaM;
    let is1Steepest = abs(grad1) >= abs(grad2);
    let gradScaled = 0.25 * max(abs(grad1), abs(grad2));

    var stepLen = select(texel.x, texel.y, isHorz);
    var lumaLocalAvg = 0.0;
    if (is1Steepest) {
        stepLen = -stepLen;
        lumaLocalAvg = 0.5 * (luma1 + lumaM);
    } else {
        lumaLocalAvg = 0.5 * (luma2 + lumaM);
    }

    var currentUv = in.uv;
    var edgeOffset = vec2<f32>(0.0);
    if (isHorz) {
        currentUv.y += stepLen * 0.5;
        edgeOffset = vec2<f32>(texel.x, 0.0);
    } else {
        currentUv.x += stepLen * 0.5;
        edgeOffset = vec2<f32>(0.0, texel.y);
    }

    var uv1 = currentUv - edgeOffset;
    var uv2 = currentUv + edgeOffset;
    var lumaEnd1 = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, uv1, 0.0).rgb) - lumaLocalAvg;
    var lumaEnd2 = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, uv2, 0.0).rgb) - lumaLocalAvg;
    var reached1 = abs(lumaEnd1) >= gradScaled;
    var reached2 = abs(lumaEnd2) >= gradScaled;
    var reachedBoth = reached1 && reached2;

    if (!reached1) { uv1 -= edgeOffset; }
    if (!reached2) { uv2 += edgeOffset; }

    if (!reachedBoth) {
        for (var i = 0; i < 6; i = i + 1) {
            let stepMul = select(1.5, 2.0, i >= 2);
            if (!reached1) {
                lumaEnd1 = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, uv1, 0.0).rgb) - lumaLocalAvg;
                reached1 = abs(lumaEnd1) >= gradScaled;
            }
            if (!reached2) {
                lumaEnd2 = fxaa_luma(textureSampleLevel(ldr_tex, linear_sampler, uv2, 0.0).rgb) - lumaLocalAvg;
                reached2 = abs(lumaEnd2) >= gradScaled;
            }
            reachedBoth = reached1 && reached2;
            if (!reached1) { uv1 -= edgeOffset * stepMul; }
            if (!reached2) { uv2 += edgeOffset * stepMul; }
            if (reachedBoth) { break; }
        }
    }

    let dist1 = select(in.uv.y - uv1.y, in.uv.x - uv1.x, isHorz);
    let dist2 = select(uv2.y - in.uv.y, uv2.x - in.uv.x, isHorz);
    let isDir1 = dist1 < dist2;
    let distFinal = min(dist1, dist2);
    let edgeLength = dist1 + dist2;
    let pixelOffset = -distFinal / max(edgeLength, 1e-5) + 0.5;

    let isLumaCenterSmaller = lumaM < lumaLocalAvg;
    let endLuma = select(lumaEnd2, lumaEnd1, isDir1);
    let correctVariation = (endLuma < 0.0) != isLumaCenterSmaller;
    let edgeBlend = select(0.0, pixelOffset, correctVariation);
    let finalOffset = max(edgeBlend, subpixOffset);

    var finalUv = in.uv;
    if (isHorz) {
        finalUv.y += finalOffset * stepLen;
    } else {
        finalUv.x += finalOffset * stepLen;
    }

    let rgbFinal = textureSampleLevel(ldr_tex, linear_sampler, finalUv, 0.0).rgb;
    return vec4<f32>(rgbFinal, 1.0);
}
