struct CullUniforms {
    instance_count: u32,
    hiz_mip_count: u32,
    enable_hiz: u32,
    cull_mode: u32,
    max_draw_count: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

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

struct GpuInstance {
    model: mat4x4<f32>,
    prev_model: mat4x4<f32>,
    world_sphere: vec4<f32>,
    anim_mode_speed_amp_freq: vec4<f32>,
    morph_weight_delta_pad: vec4<f32>,
    sprite_uv_rect: vec4<f32>,
    mesh_id: u32,
    material_id: u32,
    flags: u32,
    _pad: u32,
};

struct GpuLodDesc {
    first_index: u32,
    index_count: u32,
    base_vertex: i32,
    min_screen_radius: f32,
};

struct GpuMeshDesc {
    lods: array<GpuLodDesc, 4>,
    meshlet_offset: u32,
    meshlet_count: u32,
    _pad0: u32,
    _pad1: u32,
};

struct DrawIndexedIndirectArgs {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
};

@group(0) @binding(0) var<uniform> params: CullUniforms;
@group(0) @binding(1) var<uniform> cam: CameraUniforms;
@group(0) @binding(2) var<storage, read> instances: array<GpuInstance>;
@group(0) @binding(3) var<storage, read> meshes: array<GpuMeshDesc>;
@group(0) @binding(4) var hiz_tex: texture_2d<f32>;
@group(0) @binding(5) var<storage, read_write> indirect_args: array<DrawIndexedIndirectArgs>;
@group(0) @binding(6) var<storage, read_write> visible_indices: array<u32>;
@group(0) @binding(7) var<storage, read_write> draw_count: atomic<u32>;

@compute @workgroup_size(64, 1, 1)
fn cs_cull_subgroup(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(subgroup_invocation_id) subgroup_lane: u32
) {
    let idx = gid.x;
    var visible = false;
    var inst: GpuInstance;

    if (idx < params.instance_count) {
        inst = instances[idx];
        if ((inst.flags & 1u) != 0u) {
            visible = true;
            for (var i = 0u; i < 6u; i = i + 1u) {
                let p = cam.frustum_planes[i];
                if (dot(p.xyz, inst.world_sphere.xyz) + p.w < -inst.world_sphere.w) {
                    visible = false;
                    break;
                }
            }
            if (visible && params.enable_hiz != 0u) {
                let view_pos = (cam.view * vec4<f32>(inst.world_sphere.xyz, 1.0)).xyz;
                let dist = -view_pos.z;
                if (dist > inst.world_sphere.w + cam.screen_near_far.z) {
                    let clip = cam.view_proj * vec4<f32>(inst.world_sphere.xyz, 1.0);
                    if (clip.w > 0.001) {
                        let ndc = clip.xyz / clip.w;
                        let uv = ndc.xy * vec2<f32>(0.5, -0.5) + 0.5;
                        if (uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0) {
                            let closest_z = clamp(ndc.z - inst.world_sphere.w / max(dist, 0.1) * 0.02, 0.0, 1.0);
                            let mip = min(3u, params.hiz_mip_count - 1u);
                            let dims = vec2<f32>(textureDimensions(hiz_tex, i32(mip)));
                            let coord = clamp(vec2<i32>(uv * dims), vec2<i32>(0), vec2<i32>(dims) - 1);
                            let hiz_max = textureLoad(hiz_tex, coord, i32(mip)).y;
                            if (closest_z > hiz_max + 0.002) {
                                visible = false;
                            }
                        }
                    }
                }
            }
        }
    }

    // Subgroup stream compaction: 1 atomicAdd per warp/wavefront instead of 1 per thread
    let ballot = subgroupBallot(visible);
    let total_visible = countOneBits(ballot.x) + countOneBits(ballot.y) + countOneBits(ballot.z) + countOneBits(ballot.w);
    let local_offset = subgroupExclusiveAdd(select(0u, 1u, visible));

    var base_slot = 0u;
    if (subgroupMin(subgroup_lane) == subgroup_lane && total_visible > 0u) {
        base_slot = atomicAdd(&draw_count, total_visible);
    }
    base_slot = subgroupBroadcastFirst(base_slot);

    if (visible) {
        let slot = base_slot + local_offset;
        let mesh = meshes[inst.mesh_id];
        let dist = max(length(inst.world_sphere.xyz - cam.position_time.xyz), 0.1);
        let projected_r = select(
            (inst.world_sphere.w * cam.proj[1][1]) / dist,
            inst.world_sphere.w * cam.proj[1][1],
            cam.proj[3][3] > 0.5
        );
        var lod = mesh.lods[3];
        for (var i = 0u; i < 4u; i = i + 1u) {
            if (projected_r >= mesh.lods[i].min_screen_radius) {
                lod = mesh.lods[i];
                break;
            }
        }
        visible_indices[slot] = idx;
        indirect_args[slot] = DrawIndexedIndirectArgs(
            lod.index_count,
            1u,
            lod.first_index,
            lod.base_vertex,
            slot
        );
    }
}
