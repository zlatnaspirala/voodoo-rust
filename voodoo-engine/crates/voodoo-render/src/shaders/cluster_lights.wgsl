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

struct GpuLight {
    position_range: vec4<f32>,
    direction_kind: vec4<f32>,
    color_intensity: vec4<f32>,
    cone_shadow: vec4<f32>,
};

struct ClusterHeader {
    light_count: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

struct ClusterMask {
    bits: vec4<u32>, // Up to 128 dynamic lights per cluster
};

@group(0) @binding(0) var<uniform> cam: CameraUniforms;
@group(0) @binding(1) var<uniform> header: ClusterHeader;
@group(0) @binding(2) var<storage, read> lights: array<GpuLight>;
@group(0) @binding(3) var<storage, read_write> cluster_masks: array<ClusterMask>;

fn screen_to_view(uv: vec2<f32>, ndc_z: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, ndc_z, 1.0);
    let world = cam.inv_view_proj * ndc;
    let view = cam.view * vec4<f32>(world.xyz / max(world.w, 1e-5), 1.0);
    return view.xyz;
}

@compute @workgroup_size(4, 4, 4)
fn cs_cluster_lights(@builtin(global_invocation_id) gid: vec3<u32>) {
    let grid = vec3<u32>(16u, 9u, 24u);
    if (gid.x >= grid.x || gid.y >= grid.y || gid.z >= grid.z) {
        return;
    }

    let near = cam.screen_near_far.z;
    let far = cam.screen_near_far.w;
    let z0 = -near * pow(far / near, f32(gid.z) / f32(grid.z));
    let z1 = -near * pow(far / near, f32(gid.z + 1u) / f32(grid.z));

    let uv_min = vec2<f32>(f32(gid.x), f32(gid.y)) / vec2<f32>(f32(grid.x), f32(grid.y));
    let uv_max = vec2<f32>(f32(gid.x + 1u), f32(gid.y + 1u)) / vec2<f32>(f32(grid.x), f32(grid.y));
    let v_near = screen_to_view((uv_min + uv_max) * 0.5, 0.5);
    let center_z = 0.5 * (z0 + z1);
    let is_ortho = cam.proj[3][3] > 0.5;
    let cluster_xy = select(v_near.xy * (center_z / min(v_near.z, -0.001)), v_near.xy, is_ortho);
    let cluster_center = vec3<f32>(cluster_xy, center_z);
    let cluster_radius = abs(z1 - z0) * 0.75 + select(abs(center_z) * 0.12, 2.5, is_ortho);

    var mask = vec4<u32>(0u);
    let count = min(header.light_count, 128u);
    for (var i = 0u; i < count; i = i + 1u) {
        let l = lights[i];
        let kind = u32(l.direction_kind.w + 0.5);
        var hit = true;
        if (kind != 0u) {
            let l_view = (cam.view * vec4<f32>(l.position_range.xyz, 1.0)).xyz;
            let d = length(l_view - cluster_center);
            hit = d <= (l.position_range.w + cluster_radius);
        }
        if (hit) {
            let word = i >> 5u;
            let bit = 1u << (i & 31u);
            if (word == 0u) { mask.x |= bit; }
            else if (word == 1u) { mask.y |= bit; }
            else if (word == 2u) { mask.z |= bit; }
            else { mask.w |= bit; }
        }
    }

    let flat_idx = gid.x + gid.y * grid.x + gid.z * grid.x * grid.y;
    cluster_masks[flat_idx].bits = mask;
}
