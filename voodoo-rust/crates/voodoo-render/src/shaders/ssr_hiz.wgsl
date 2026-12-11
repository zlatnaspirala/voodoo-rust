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

struct GpuProbe {
    position_intensity: vec4<f32>,
    box_extents_parallax: vec4<f32>,
};

@group(0) @binding(0) var<uniform> cam: CameraUniforms;
@group(0) @binding(1) var<storage, read> probes: array<GpuProbe>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var hiz_tex: texture_2d<f32>;
@group(0) @binding(4) var normal_rough_tex: texture_2d<f32>;
@group(0) @binding(5) var motion_tex: texture_2d<f32>;
@group(0) @binding(6) var scene_hdr: texture_2d<f32>;
@group(0) @binding(7) var history_ssr: texture_2d<f32>;
@group(0) @binding(8) var ssr_out: texture_storage_2d<rgba16float, write>;

fn oct_decode(e_in: vec2<f32>) -> vec3<f32> {
    let e = e_in * 2.0 - 1.0;
    var v = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    if (v.z < 0.0) {
        let sx = select(-1.0, 1.0, v.x >= 0.0);
        let sy = select(-1.0, 1.0, v.y >= 0.0);
        let vx = (1.0 - abs(v.y)) * sx;
        let vy = (1.0 - abs(v.x)) * sy;
        v.x = vx;
        v.y = vy;
    }
    return normalize(v);
}

fn reconstruct_world(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, depth, 1.0);
    let w = cam.inv_view_proj * ndc;
    return w.xyz / max(w.w, 1e-5);
}

fn eval_parallax_probe(world_pos: vec3<f32>, refl: vec3<f32>, roughness: f32) -> vec3<f32> {
    let probe = probes[0];
    let center = probe.position_intensity.xyz;
    let ext = probe.box_extents_parallax.xyz;
    var dir = refl;
    if (probe.box_extents_parallax.w > 0.5) {
        let bmax = center + ext;
        let bmin = center - ext;
        let t1 = (bmax - world_pos) / max(abs(refl), vec3<f32>(1e-4)) * sign(refl);
        let t2 = (bmin - world_pos) / max(abs(refl), vec3<f32>(1e-4)) * sign(refl);
        let tmax = max(t1, t2);
        let d = min(min(tmax.x, tmax.y), tmax.z);
        dir = normalize((world_pos + refl * d) - center);
    }
    let sky = mix(vec3<f32>(0.08, 0.11, 0.16), vec3<f32>(0.36, 0.55, 0.85), clamp(dir.y * 0.5 + 0.5, 0.0, 1.0));
    return sky * probe.position_intensity.w * (1.0 - roughness * 0.55);
}

@compute @workgroup_size(8, 8, 1)
fn cs_ssr_hiz(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(ssr_out);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let coord = vec2<i32>(gid.xy);
    let uv = (vec2<f32>(gid.xy) + 0.5) / vec2<f32>(dims);
    let hdr = textureLoad(scene_hdr, coord, 0).rgb;
    let depth = textureLoad(depth_tex, coord, 0);

    if (depth >= 0.9999) {
        textureStore(ssr_out, coord, vec4<f32>(hdr, 1.0));
        return;
    }

    let nr = textureLoad(normal_rough_tex, coord, 0);
    let n = oct_decode(nr.xy);
    let roughness = nr.z;
    let metallic = nr.w;
    let world_pos = reconstruct_world(uv, depth);
    let v = normalize(cam.position_time.xyz - world_pos);
    let refl = reflect(-v, n);

    var ssr_col = eval_parallax_probe(world_pos, refl, roughness);
    var hit_conf = 0.0;

    if (roughness < 0.65) {
        var ray_pos = world_pos + n * 0.04;
        var previous_uv = uv;
        var ray_step = 0.18;
        let max_hiz_mip = textureNumLevels(hiz_tex) - 1u;

        // Hierarchical screen-space ray march. The existing min/max Hi-Z pyramid
        // represents 2x2 full-resolution pixels at mip 0, so mip coordinates
        // are shifted by mip + 1 relative to the full-resolution depth buffer.
        for (var i = 0; i < 48; i = i + 1) {
            ray_pos += refl * ray_step;
            let clip = cam.view_proj * vec4<f32>(ray_pos, 1.0);
            if (clip.w <= 0.001) { break; }
            let ndc = clip.xyz / clip.w;
            let r_uv = ndc.xy * vec2<f32>(0.5, -0.5) + 0.5;
            if (r_uv.x < 0.0 || r_uv.x > 1.0 || r_uv.y < 0.0 || r_uv.y > 1.0) { break; }

            let sc = clamp(
                vec2<u32>(r_uv * vec2<f32>(dims)),
                vec2<u32>(0u),
                dims - vec2<u32>(1u)
            );
            let pixel_step = length((r_uv - previous_uv) * vec2<f32>(dims));
            let mip_from_footprint = floor(log2(max(pixel_step, 2.0))) - 1.0;
            var mip = u32(clamp(mip_from_footprint, 0.0, f32(max_hiz_mip)));
            var possible_hit = true;

            // Reject a ray sample while it is in front of every depth represented
            // by this cell. If it overlaps or has passed the cell's depth interval,
            // descend toward mip 0 for a full-resolution depth confirmation.
            loop {
                let mip_dims = textureDimensions(hiz_tex, mip);
                let mip_coord = min(sc >> vec2<u32>(mip + 1u), mip_dims - vec2<u32>(1u));
                let depth_range = textureLoad(hiz_tex, vec2<i32>(mip_coord), i32(mip)).xy;

                if (ndc.z < depth_range.x - 0.012) {
                    possible_hit = false;
                    break;
                }
                if (ndc.z > depth_range.y + 0.012 || mip == 0u) {
                    break;
                }
                mip -= 1u;
            }

            if (possible_hit) {
                let scene_d = textureLoad(depth_tex, vec2<i32>(sc), 0);
                let diff = ndc.z - scene_d;
                if (diff > 0.0 && diff < 0.012) {
                    ssr_col = textureLoad(scene_hdr, vec2<i32>(sc), 0).rgb;
                    let edge_fade = min(min(r_uv.x, 1.0 - r_uv.x), min(r_uv.y, 1.0 - r_uv.y)) * 8.0;
                    hit_conf = clamp(edge_fade, 0.0, 1.0) * (1.0 - roughness / 0.65);
                    break;
                }
            }

            previous_uv = r_uv;
            ray_step = min(ray_step * select(1.25, 1.05, possible_hit), 0.9);
        }
    }

    let fresnel = pow(clamp(1.0 - max(dot(n, v), 0.0), 0.0, 1.0), 5.0);
    let refl_weight = mix(0.04, 0.85, metallic) + (1.0 - roughness) * fresnel * 0.6;
    let probe_col = eval_parallax_probe(world_pos, refl, roughness);
    let current_refl = mix(probe_col, ssr_col, hit_conf);

    // Temporal Reprojection with Motion Vectors
    let vel = textureLoad(motion_tex, coord, 0).xy;
    let prev_uv = uv - vel;
    var final_refl = current_refl;
    if (prev_uv.x >= 0.0 && prev_uv.x <= 1.0 && prev_uv.y >= 0.0 && prev_uv.y <= 1.0) {
        let pcoord = clamp(vec2<i32>(prev_uv * vec2<f32>(dims)), vec2<i32>(0), vec2<i32>(dims) - 1);
        let hist = textureLoad(history_ssr, pcoord, 0).rgb;
        final_refl = mix(hist, current_refl, 0.25);
    }

    textureStore(ssr_out, coord, vec4<f32>(hdr + final_refl * refl_weight * 0.5, 1.0));
}
