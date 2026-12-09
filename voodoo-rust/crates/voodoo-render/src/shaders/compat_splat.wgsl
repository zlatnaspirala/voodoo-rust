struct CompatSplatCamera {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    screen_exposure_ortho: vec4<f32>,
};

@group(0) @binding(0) var<uniform> cam: CompatSplatCamera;

struct VsIn {
    @location(0) pos_opacity: vec4<f32>,
    @location(1) scale_corner_x: vec4<f32>,
    @location(2) rot_xyzw: vec4<f32>,
    @location(3) color_corner_y: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color_opacity: vec4<f32>,
    @location(1) gauss_uv: vec2<f32>,
};

fn quat_to_mat3(q: vec4<f32>) -> mat3x3<f32> {
    let x = q.x;
    let y = q.y;
    let z = q.z;
    let w = q.w;
    let x2 = x + x;
    let y2 = y + y;
    let z2 = z + z;
    let xx = x * x2;
    let xy = x * y2;
    let xz = x * z2;
    let yy = y * y2;
    let yz = y * z2;
    let zz = z * z2;
    let wx = w * x2;
    let wy = w * y2;
    let wz = w * z2;
    return mat3x3<f32>(
        vec3<f32>(1.0 - (yy + zz), xy + wz, xz - wy),
        vec3<f32>(xy - wz, 1.0 - (xx + zz), yz + wx),
        vec3<f32>(xz + wy, yz - wx, 1.0 - (xx + yy))
    );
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
    var out: VsOut;
    out.clip_pos = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    out.color_opacity = vec4<f32>(0.0);
    out.gauss_uv = vec2<f32>(0.0);

    let view_pos = (cam.view * vec4<f32>(in.pos_opacity.xyz, 1.0)).xyz;
    if (view_pos.z >= -0.05) {
        return out;
    }

    let clip_center = cam.proj * vec4<f32>(view_pos, 1.0);
    let r_mat = quat_to_mat3(in.rot_xyzw);
    let s_vec = in.scale_corner_x.xyz;
    let s_mat = mat3x3<f32>(
        r_mat[0] * s_vec.x,
        r_mat[1] * s_vec.y,
        r_mat[2] * s_vec.z
    );
    let v3 = mat3x3<f32>(cam.view[0].xyz, cam.view[1].xyz, cam.view[2].xyz);
    let t_mat = v3 * s_mat;

    let c0 = vec3<f32>(t_mat[0].x, t_mat[1].x, t_mat[2].x);
    let c1 = vec3<f32>(t_mat[0].y, t_mat[1].y, t_mat[2].y);
    let c2 = vec3<f32>(t_mat[0].z, t_mat[1].z, t_mat[2].z);
    let sv00 = dot(c0, c0);
    let sv01 = dot(c0, c1);
    let sv02 = dot(c0, c2);
    let sv11 = dot(c1, c1);
    let sv12 = dot(c1, c2);
    let sv22 = dot(c2, c2);

    let screen = max(cam.screen_exposure_ortho.xy, vec2<f32>(1.0));
    let fx = cam.proj[0][0] * 0.5 * screen.x;
    let fy = cam.proj[1][1] * 0.5 * screen.y;

    var j0: vec3<f32>;
    var j1: vec3<f32>;
    if (cam.screen_exposure_ortho.w > 0.5) {
        j0 = vec3<f32>(fx, 0.0, 0.0);
        j1 = vec3<f32>(0.0, fy, 0.0);
    } else {
        let inv_d = 1.0 / max(-view_pos.z, 0.05);
        j0 = vec3<f32>(fx * inv_d, 0.0, fx * view_pos.x * inv_d * inv_d);
        j1 = vec3<f32>(0.0, fy * inv_d, fy * view_pos.y * inv_d * inv_d);
    }

    let sj0 = vec3<f32>(
        sv00 * j0.x + sv01 * j0.y + sv02 * j0.z,
        sv01 * j0.x + sv11 * j0.y + sv12 * j0.z,
        sv02 * j0.x + sv12 * j0.y + sv22 * j0.z
    );
    let sj1 = vec3<f32>(
        sv00 * j1.x + sv01 * j1.y + sv02 * j1.z,
        sv01 * j1.x + sv11 * j1.y + sv12 * j1.z,
        sv02 * j1.x + sv12 * j1.y + sv22 * j1.z
    );

    let cov_a = dot(j0, sj0) + 0.3;
    let cov_b = dot(j0, sj1);
    let cov_c = dot(j1, sj1) + 0.3;

    let mid = 0.5 * (cov_a + cov_c);
    let half_diff = 0.5 * (cov_a - cov_c);
    let disc = sqrt(half_diff * half_diff + cov_b * cov_b);
    let lambda1 = mid + disc;
    let lambda2 = max(mid - disc, 0.05);

    var eig1: vec2<f32>;
    let v_cand = vec2<f32>(cov_b, lambda1 - cov_a);
    let v_len2 = dot(v_cand, v_cand);
    if (v_len2 > 1e-8) {
        eig1 = v_cand * inverseSqrt(v_len2);
    } else {
        eig1 = vec2<f32>(1.0, 0.0);
    }
    let eig2 = vec2<f32>(-eig1.y, eig1.x);

    let max_px = max(screen.x, screen.y) * 0.45;
    let r1 = min(3.0 * sqrt(max(lambda1, 0.05)), max_px);
    let r2 = min(3.0 * sqrt(max(lambda2, 0.05)), max_px);

    let corner = vec2<f32>(in.scale_corner_x.w, in.color_corner_y.w);
    let offset_px = corner.x * r1 * eig1 + corner.y * r2 * eig2;
    let offset_ndc = (offset_px * 2.0) / screen;
    let ndc = clip_center.xyz / clip_center.w;

    out.clip_pos = vec4<f32>((ndc.xy + offset_ndc) * clip_center.w, clip_center.z, clip_center.w);
    out.color_opacity = vec4<f32>(agx_tonemap(in.color_corner_y.rgb * cam.screen_exposure_ortho.z), in.pos_opacity.w);
    out.gauss_uv = corner * 3.0;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.gauss_uv, in.gauss_uv);
    if (r2 > 9.0) {
        discard;
    }
    let alpha = clamp(in.color_opacity.a * exp(-0.5 * r2), 0.0, 1.0);
    if (alpha < 0.004) {
        discard;
    }
    return vec4<f32>(in.color_opacity.rgb * alpha, alpha);
}
