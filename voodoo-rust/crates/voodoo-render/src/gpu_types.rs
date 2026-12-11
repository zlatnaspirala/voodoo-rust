use bytemuck::{Pod, Zeroable};

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct GpuCameraUniforms {
    pub view: [[f32; 4]; 4],
    pub proj: [[f32; 4]; 4],
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub prev_view_proj: [[f32; 4]; 4],
    pub frustum_planes: [[f32; 4]; 6],
    pub position_time: [f32; 4],
    pub screen_near_far: [f32; 4],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct GpuInstance {
    pub model: [[f32; 4]; 4],
    pub prev_model: [[f32; 4]; 4],
    pub world_sphere: [f32; 4],
    pub anim_mode_speed_amp_freq: [f32; 4],
    pub morph_weight_delta_pad: [f32; 4],
    pub sprite_uv_rect: [f32; 4],
    pub mesh_id: u32,
    pub material_id: u32,
    pub flags: u32,
    pub _pad: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuLodDesc {
    pub first_index: u32,
    pub index_count: u32,
    pub base_vertex: i32,
    pub min_screen_radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuMeshDesc {
    pub lods: [GpuLodDesc; 4],
    pub meshlet_offset: u32,
    pub meshlet_count: u32,
    pub _pad0: u32,
    pub _pad1: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct GpuMaterial {
    pub base_color: [f32; 4],
    pub emissive_ior: [f32; 4],
    pub metallic_roughness_trans_pad: [f32; 4],
    pub base_color_uv: [f32; 4],
    pub normal_uv: [f32; 4],
    pub roughness_uv: [f32; 4],
    pub metallic_uv: [f32; 4],
    pub ao_uv: [f32; 4],
    pub orm_uv: [f32; 4],
    pub displacement_uv: [f32; 4],
    pub uv_scale_offset: [f32; 4],
    /// x/y/z/w indicate base-color/normal/roughness/metallic maps; a/o indicate AO/ORM/displacement/DirectX normal.
    pub texture_flags: [u32; 4],
    pub extra_texture_flags: [u32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct GpuLight {
    pub position_range: [f32; 4],
    pub direction_kind: [f32; 4],
    pub color_intensity: [f32; 4],
    pub cone_shadow: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct GpuProbe {
    pub position_intensity: [f32; 4],
    pub box_extents_parallax: [f32; 4],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuCascade {
    pub light_view_proj: [[f32; 4]; 4],
    pub split_depth_bias: [f32; 4],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuShadowUniforms {
    pub cascades: [GpuCascade; 4],
    pub sun_dir_softness: [f32; 4],
    pub atlas_params: [f32; 4],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuCullUniforms {
    pub instance_count: u32,
    pub hiz_mip_count: u32,
    pub enable_hiz: u32,
    pub cull_mode: u32,
    pub max_draw_count: u32,
    pub _pad: [u32; 3],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuWaterUniforms {
    pub plane_height_size_scale_speed: [f32; 4],
    pub shallow_color_dist: [f32; 4],
    pub deep_color_enabled: [f32; 4],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuPostFxUniforms {
    pub screen_bloom_exposure_gamma: [f32; 4],
    pub flags: [u32; 4],
    pub motion_params: [f32; 4],
}
