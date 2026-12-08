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

struct GpuMeshletDesc {
    index_offset: u32,
    index_count: u32,
    base_vertex: i32,
    _pad: u32,
    bounding_sphere: vec4<f32>,
    cone_axis_cutoff: vec4<f32>,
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
@group(0) @binding(8) var<storage, read> meshlets: array<GpuMeshletDesc>;

fn frustum_visible(sphere: vec4<f32>) -> bool {
    for (var i = 0u; i < 6u; i = i + 1u) {
        let p = cam.frustum_planes[i];
        if (dot(p.xyz, sphere.xyz) + p.w < -sphere.w) {
            return false;
        }
    }
    return true;
}

fn hiz_occluded(sphere: vec4<f32>) -> bool {
    if (params.enable_hiz == 0u) {
        return false;
    }
    let view_pos = (cam.view * vec4<f32>(sphere.xyz, 1.0)).xyz;
    let dist = -view_pos.z;
    if (dist <= sphere.w + cam.screen_near_far.z) {
        return false;
    }
    let clip = cam.view_proj * vec4<f32>(sphere.xyz, 1.0);
    if (clip.w <= 0.001) {
        return false;
    }
    let ndc = clip.xyz / clip.w;
    let uv = ndc.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        return false;
    }
    let closest_z = clamp(ndc.z - sphere.w / max(dist, 0.1) * 0.02, 0.0, 1.0);
    let mip = min(3u, params.hiz_mip_count - 1u);
    let dims = vec2<f32>(textureDimensions(hiz_tex, i32(mip)));
    let coord = clamp(vec2<i32>(uv * dims), vec2<i32>(0), vec2<i32>(dims) - 1);
    let hiz_max = textureLoad(hiz_tex, coord, i32(mip)).y;
    return closest_z > hiz_max + 0.002;
}

fn pick_lod(mesh: GpuMeshDesc, sphere: vec4<f32>) -> GpuLodDesc {
    let dist = max(length(sphere.xyz - cam.position_time.xyz), 0.1);
    let projected_r = select(
        (sphere.w * cam.proj[1][1]) / dist,
        sphere.w * cam.proj[1][1],
        cam.proj[3][3] > 0.5
    );
    for (var i = 0u; i < 4u; i = i + 1u) {
        if (projected_r >= mesh.lods[i].min_screen_radius || i == 3u) {
            return mesh.lods[i];
        }
    }
    return mesh.lods[0];
}

fn append_draw(instance_index: u32, first_index: u32, index_count: u32, base_vertex: i32) {
    let slot = atomicAdd(&draw_count, 1u);
    if (slot < params.max_draw_count) {
        visible_indices[slot] = instance_index;
        indirect_args[slot] = DrawIndexedIndirectArgs(index_count, 1u, first_index, base_vertex, slot);
    } else {
        atomicMin(&draw_count, params.max_draw_count);
    }
}

fn meshlet_world_sphere(inst: GpuInstance, meshlet: GpuMeshletDesc) -> vec4<f32> {
    let center = (inst.model * vec4<f32>(meshlet.bounding_sphere.xyz, 1.0)).xyz;
    let sx = length(inst.model[0].xyz);
    let sy = length(inst.model[1].xyz);
    let sz = length(inst.model[2].xyz);
    let scale = max(sx, max(sy, sz));
    return vec4<f32>(center, meshlet.bounding_sphere.w * scale);
}

@compute @workgroup_size(64, 1, 1)
fn cs_cull_standard(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= params.instance_count) {
        return;
    }
    let inst = instances[idx];
    if ((inst.flags & 1u) == 0u) {
        return;
    }
    if (!frustum_visible(inst.world_sphere)) {
        return;
    }

    let mesh = meshes[inst.mesh_id];
    if (params.cull_mode == 1u && mesh.meshlet_count > 0u) {
        for (var i = 0u; i < mesh.meshlet_count; i = i + 1u) {
            let meshlet = meshlets[mesh.meshlet_offset + i];
            let sphere = meshlet_world_sphere(inst, meshlet);
            if (frustum_visible(sphere) && !hiz_occluded(sphere)) {
                append_draw(idx, meshlet.index_offset, meshlet.index_count, meshlet.base_vertex);
            }
        }
    } else {
        if (hiz_occluded(inst.world_sphere)) {
            return;
        }
        let lod = pick_lod(mesh, inst.world_sphere);
        append_draw(idx, lod.first_index, lod.index_count, lod.base_vertex);
    }
}
