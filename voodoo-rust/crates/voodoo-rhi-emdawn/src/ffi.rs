use std::ffi::c_char;

#[repr(C)]
pub struct VoodooEmdawnCtx {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct VoodooDeviceCapsC {
    pub subgroups: bool,
    pub subgroup_min_size: u32,
    pub subgroup_max_size: u32,
    pub multi_draw_indirect: bool,
    pub indirect_first_instance: bool,
    pub float32_filterable: bool,
    pub timestamp_query: bool,
    pub compute_supported: bool,
    pub indirect_draw_supported: bool,
    pub storage_buffers_in_vertex: bool,
    pub is_webgl2: bool,
    pub surface_format: u32,
}

#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    pub fn voodoo_emdawn_create(
        canvas_selector: *const c_char,
        width: u32,
        height: u32,
        out_caps: *mut VoodooDeviceCapsC,
    ) -> *mut VoodooEmdawnCtx;
    pub fn voodoo_emdawn_destroy(ctx: *mut VoodooEmdawnCtx);
    pub fn voodoo_emdawn_resize(ctx: *mut VoodooEmdawnCtx, width: u32, height: u32);
    pub fn voodoo_emdawn_create_buffer(
        ctx: *mut VoodooEmdawnCtx,
        size: u64,
        usage_bits: u32,
        initial_data: *const u8,
        initial_len: u64,
    ) -> u64;
    pub fn voodoo_emdawn_write_buffer(
        ctx: *mut VoodooEmdawnCtx,
        buf_id: u64,
        offset: u64,
        data: *const u8,
        len: u64,
    );
    pub fn voodoo_emdawn_destroy_buffer(ctx: *mut VoodooEmdawnCtx, buf_id: u64);
    pub fn voodoo_emdawn_create_texture(
        ctx: *mut VoodooEmdawnCtx,
        w: u32,
        h: u32,
        layers: u32,
        mips: u32,
        fmt: u32,
        usage: u32,
        dim: u32,
    ) -> u64;
    pub fn voodoo_emdawn_write_texture_2d(
        ctx: *mut VoodooEmdawnCtx,
        tex_id: u64,
        mip: u32,
        layer: u32,
        w: u32,
        h: u32,
        bpr: u32,
        data: *const u8,
        len: u64,
    );
    pub fn voodoo_emdawn_write_texture_region_2d(
        ctx: *mut VoodooEmdawnCtx,
        tex_id: u64,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        bpr: u32,
        data: *const u8,
        len: u64,
    ) -> bool;
    pub fn voodoo_emdawn_create_view(
        ctx: *mut VoodooEmdawnCtx,
        tex_id: u64,
        base_mip: u32,
        mip_count: u32,
        base_layer: u32,
        layer_count: u32,
        dim: u32,
    ) -> u64;
    pub fn voodoo_emdawn_destroy_texture(ctx: *mut VoodooEmdawnCtx, tex_id: u64);
    pub fn voodoo_emdawn_destroy_view(ctx: *mut VoodooEmdawnCtx, view_id: u64);
    pub fn voodoo_emdawn_create_sampler(
        ctx: *mut VoodooEmdawnCtx,
        mag: u32,
        min: u32,
        mip: u32,
        addr: u32,
        compare_op: i32,
    ) -> u64;
    pub fn voodoo_emdawn_create_shader_wgsl(
        ctx: *mut VoodooEmdawnCtx,
        wgsl_ptr: *const c_char,
        wgsl_len: u32,
        error_buffer: *mut c_char,
        error_buffer_capacity: u32,
    ) -> u64;
    pub fn voodoo_emdawn_create_bgl(
        ctx: *mut VoodooEmdawnCtx,
        packed_entries: *const u32,
        count: u32,
    ) -> u64;
    pub fn voodoo_emdawn_create_bg(
        ctx: *mut VoodooEmdawnCtx,
        bgl_id: u64,
        packed_entries: *const u64,
        count: u32,
    ) -> u64;
    pub fn voodoo_emdawn_destroy_bg(ctx: *mut VoodooEmdawnCtx, bg_id: u64);
    pub fn voodoo_emdawn_create_compute_pipeline(
        ctx: *mut VoodooEmdawnCtx,
        bgl_ids: *const u64,
        bgl_count: u32,
        shader_id: u64,
        entry_ptr: *const c_char,
        entry_len: u32,
        error_buffer: *mut c_char,
        error_buffer_capacity: u32,
    ) -> u64;
    pub fn voodoo_emdawn_create_render_pipeline(
        ctx: *mut VoodooEmdawnCtx,
        label: *const c_char,
        bgl_ids: *const u64,
        bgl_count: u32,
        vs_id: u64,
        vs_entry: *const c_char,
        fs_id: u64,
        fs_entry: *const c_char,
        vertex_desc: *const u32,
        vertex_desc_len: u32,
        color_targets: *const u32,
        color_target_count: u32,
        depth_format: i32,
        depth_write: bool,
        depth_compare: u32,
        cull_mode: u32,
        error_buffer: *mut c_char,
        error_buffer_capacity: u32,
    ) -> u64;
    pub fn voodoo_emdawn_create_render_pipeline_glsl(
        ctx: *mut VoodooEmdawnCtx,
        vs_glsl: *const c_char,
        fs_glsl: *const c_char,
        ubo_names: *const *const c_char,
        ubo_bindings: *const u32,
        ubo_count: u32,
        sampler_names: *const *const c_char,
        sampler_bindings: *const u32,
        sampler_count: u32,
        vertex_desc: *const u32,
        vertex_desc_len: u32,
        color_targets: *const u32,
        color_target_count: u32,
        depth_format: i32,
        depth_write: bool,
        depth_compare: u32,
        cull_mode: u32,
    ) -> u64;
    pub fn voodoo_emdawn_acquire_surface_view(ctx: *mut VoodooEmdawnCtx) -> u64;
    pub fn voodoo_emdawn_begin_encoder(ctx: *mut VoodooEmdawnCtx) -> u64;
    pub fn voodoo_emdawn_clear_buffer(
        ctx: *mut VoodooEmdawnCtx,
        enc_id: u64,
        buf_id: u64,
        offset: u64,
        size: u64,
    );
    pub fn voodoo_emdawn_copy_buffer(
        ctx: *mut VoodooEmdawnCtx,
        enc_id: u64,
        src: u64,
        src_off: u64,
        dst: u64,
        dst_off: u64,
        size: u64,
    );
    pub fn voodoo_emdawn_begin_render_pass(
        ctx: *mut VoodooEmdawnCtx,
        enc_id: u64,
        color_views: *const u64,
        clear_rgba: *const f32,
        load_store_flags: *const u32,
        color_count: u32,
        depth_view: u64,
        depth_clear: f32,
        depth_flags: u32,
    ) -> u64;
    pub fn voodoo_emdawn_rp_set_pipeline(ctx: *mut VoodooEmdawnCtx, rp_id: u64, pipe_id: u64);
    pub fn voodoo_emdawn_rp_set_bg(ctx: *mut VoodooEmdawnCtx, rp_id: u64, slot: u32, bg_id: u64);
    pub fn voodoo_emdawn_rp_set_vb(
        ctx: *mut VoodooEmdawnCtx,
        rp_id: u64,
        slot: u32,
        buf_id: u64,
        offset: u64,
    );
    pub fn voodoo_emdawn_rp_set_ib_u32(
        ctx: *mut VoodooEmdawnCtx,
        rp_id: u64,
        buf_id: u64,
        offset: u64,
    );
    pub fn voodoo_emdawn_rp_draw(
        ctx: *mut VoodooEmdawnCtx,
        rp_id: u64,
        verts: u32,
        insts: u32,
        first_v: u32,
        first_i: u32,
    );
    pub fn voodoo_emdawn_rp_draw_indexed(
        ctx: *mut VoodooEmdawnCtx,
        rp_id: u64,
        indices: u32,
        insts: u32,
        first_idx: u32,
        base_v: i32,
        first_i: u32,
    );
    pub fn voodoo_emdawn_rp_draw_indexed_indirect(
        ctx: *mut VoodooEmdawnCtx,
        rp_id: u64,
        buf_id: u64,
        offset: u64,
    );
    pub fn voodoo_emdawn_rp_end(ctx: *mut VoodooEmdawnCtx, rp_id: u64);
    pub fn voodoo_emdawn_begin_compute_pass(ctx: *mut VoodooEmdawnCtx, enc_id: u64) -> u64;
    pub fn voodoo_emdawn_cp_set_pipeline(ctx: *mut VoodooEmdawnCtx, cp_id: u64, pipe_id: u64);
    pub fn voodoo_emdawn_cp_set_bg(ctx: *mut VoodooEmdawnCtx, cp_id: u64, slot: u32, bg_id: u64);
    pub fn voodoo_emdawn_cp_dispatch(ctx: *mut VoodooEmdawnCtx, cp_id: u64, x: u32, y: u32, z: u32);
    pub fn voodoo_emdawn_cp_end(ctx: *mut VoodooEmdawnCtx, cp_id: u64);
    pub fn voodoo_emdawn_submit_and_present(
        ctx: *mut VoodooEmdawnCtx,
        enc_id: u64,
        surface_view_id: u64,
    );
}
