@group(0) @binding(0) var src_depth: texture_2d<f32>;
@group(0) @binding(1) var dst_hiz: texture_storage_2d<rg32float, write>;

@compute @workgroup_size(8, 8, 1)
fn cs_from_depth(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dst_dims = textureDimensions(dst_hiz);
    if (gid.x >= dst_dims.x || gid.y >= dst_dims.y) {
        return;
    }
    let src_dims = textureDimensions(src_depth, 0);
    let p = gid.xy * 2u;
    let p0 = min(p + vec2<u32>(0u, 0u), src_dims - 1u);
    let p1 = min(p + vec2<u32>(1u, 0u), src_dims - 1u);
    let p2 = min(p + vec2<u32>(0u, 1u), src_dims - 1u);
    let p3 = min(p + vec2<u32>(1u, 1u), src_dims - 1u);

    let d0 = textureLoad(src_depth, p0, 0).x;
    let d1 = textureLoad(src_depth, p1, 0).x;
    let d2 = textureLoad(src_depth, p2, 0).x;
    let d3 = textureLoad(src_depth, p3, 0).x;

    let min_d = min(min(d0, d1), min(d2, d3));
    let max_d = max(max(d0, d1), max(d2, d3));
    textureStore(dst_hiz, gid.xy, vec4<f32>(min_d, max_d, 0.0, 0.0));
}

@group(0) @binding(0) var src_hiz: texture_2d<f32>;
@group(0) @binding(1) var dst_hiz_mip: texture_storage_2d<rg32float, write>;

@compute @workgroup_size(8, 8, 1)
fn cs_downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dst_dims = textureDimensions(dst_hiz_mip);
    if (gid.x >= dst_dims.x || gid.y >= dst_dims.y) {
        return;
    }
    let src_dims = textureDimensions(src_hiz, 0);
    let p = gid.xy * 2u;
    let h0 = textureLoad(src_hiz, min(p + vec2<u32>(0u, 0u), src_dims - 1u), 0).xy;
    let h1 = textureLoad(src_hiz, min(p + vec2<u32>(1u, 0u), src_dims - 1u), 0).xy;
    let h2 = textureLoad(src_hiz, min(p + vec2<u32>(0u, 1u), src_dims - 1u), 0).xy;
    let h3 = textureLoad(src_hiz, min(p + vec2<u32>(1u, 1u), src_dims - 1u), 0).xy;

    let min_d = min(min(h0.x, h1.x), min(h2.x, h3.x));
    let max_d = max(max(h0.y, h1.y), max(h2.y, h3.y));
    textureStore(dst_hiz_mip, gid.xy, vec4<f32>(min_d, max_d, 0.0, 0.0));
}
