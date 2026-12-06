use std::ffi::c_char;

#[repr(C)]
pub struct LordEmdawnCtx {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct LordDeviceCapsC {
    pub subgroups: bool,
    pub subgroup_min_size: u32,
    pub subgroup_max_size: u32,
    pub multi_draw_indirect: bool,
    pub indirect_first_instance: bool,
    pub float32_filterable: bool,
    pub timestamp_query: bool,
    pub surface_format: u32,
}

#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    pub fn lord_emdawn_create(
        canvas_selector: *const c_char,
        width: u32,
        height: u32,
        out_caps: *mut LordDeviceCapsC,
    ) -> *mut LordEmdawnCtx;
    pub fn lord_emdawn_destroy(ctx: *mut LordEmdawnCtx);
    pub fn lord_emdawn_resize(ctx: *mut LordEmdawnCtx, width: u32, height: u32);
    pub fn lord_emdawn_create_buffer(
        ctx: *mut LordEmdawnCtx,
        size: u64,
        usage_bits: u32,
        initial_data: *const u8,
        initial_len: u64,
    ) -> u64;
    pub fn lord_emdawn_write_buffer(
        ctx: *mut LordEmdawnCtx,
        buf_id: u64,
        offset: u64,
        data: *const u8,
        len: u64,
    );
    pub fn lord_emdawn_destroy_buffer(ctx: *mut LordEmdawnCtx, buf_id: u64);
    pub fn lord_emdawn_create_texture(
        ctx: *mut LordEmdawnCtx,
        w: u32,
        h: u32,
        layers: u32,
        mips: u32,
        fmt: u32,
        usage: u32,
        dim: u32,
    ) -> u64;
    pub fn lord_emdawn_write_texture_2d(
        ctx: *mut LordEmdawnCtx,
        tex_id: u64,
        mip: u32,
        layer: u32,
        w: u32,
        h: u32,
        bpr: u32,
        data: *const u8,
        len: u64,
    );
    pub fn lord_emdawn_create_view(
        ctx: *mut LordEmdawnCtx,
        tex_id: u64,
        base_mip: u32,
        mip_count: u32,
        base_layer: u32,
        layer_count: u32,
        dim: u32,
    ) -> u64;
    pub fn lord_emdawn_destroy_texture(ctx: *mut LordEmdawnCtx, tex_id: u64);
    pub fn lord_emdawn_destroy_view(ctx: *mut LordEmdawnCtx, view_id: u64);
    pub fn lord_emdawn_create_sampler(
        ctx: *mut LordEmdawnCtx,
        mag: u32,
        min: u32,
        mip: u32,
        addr: u32,
        compare_op: i32,
    ) -> u64;
    pub fn lord_emdawn_create_shader_wgsl(
        ctx: *mut LordEmdawnCtx,
        wgsl_ptr: *const c_char,
        wgsl_len: u32,
    ) -> u64;
    pub fn lord_emdawn_create_bgl(
        ctx: *mut LordEmdawnCtx,
        packed_entries: *const u32,
        count: u32,
    ) -> u64;
    pub fn lord_emdawn_create_bg(
        ctx: *mut LordEmdawnCtx,
        bgl_id: u64,
        packed_entries: *const u64,
        count: u32,
    ) -> u64;
    pub fn lord_emdawn_destroy_bg(ctx: *mut LordEmdawnCtx, bg_id: u64);
    pub fn lord_emdawn_create_compute_pipeline(
        ctx: *mut LordEmdawnCtx,
        bgl_ids: *const u64,
        bgl_count: u32,
        shader_id: u64,
        entry_ptr: *const c_char,
        entry_len: u32,
    ) -> u64;
    pub fn lord_emdawn_create_render_pipeline(
        ctx: *mut LordEmdawnCtx,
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
    ) -> u64;
    pub fn lord_emdawn_acquire_surface_view(ctx: *mut LordEmdawnCtx) -> u64;
    pub fn lord_emdawn_begin_encoder(ctx: *mut LordEmdawnCtx) -> u64;
    pub fn lord_emdawn_clear_buffer(
        ctx: *mut LordEmdawnCtx,
        enc_id: u64,
        buf_id: u64,
        offset: u64,
        size: u64,
    );
    pub fn lord_emdawn_copy_buffer(
        ctx: *mut LordEmdawnCtx,
        enc_id: u64,
        src: u64,
        src_off: u64,
        dst: u64,
        dst_off: u64,
        size: u64,
    );
    pub fn lord_emdawn_begin_render_pass(
        ctx: *mut LordEmdawnCtx,
        enc_id: u64,
        color_views: *const u64,
        clear_rgba: *const f32,
        load_store_flags: *const u32,
        color_count: u32,
        depth_view: u64,
        depth_clear: f32,
        depth_flags: u32,
    ) -> u64;
    pub fn lord_emdawn_rp_set_pipeline(ctx: *mut LordEmdawnCtx, rp_id: u64, pipe_id: u64);
    pub fn lord_emdawn_rp_set_bg(ctx: *mut LordEmdawnCtx, rp_id: u64, slot: u32, bg_id: u64);
    pub fn lord_emdawn_rp_set_vb(
        ctx: *mut LordEmdawnCtx,
        rp_id: u64,
        slot: u32,
        buf_id: u64,
        offset: u64,
    );
    pub fn lord_emdawn_rp_set_ib_u32(
        ctx: *mut LordEmdawnCtx,
        rp_id: u64,
        buf_id: u64,
        offset: u64,
    );
    pub fn lord_emdawn_rp_draw(
        ctx: *mut LordEmdawnCtx,
        rp_id: u64,
        verts: u32,
        insts: u32,
        first_v: u32,
        first_i: u32,
    );
    pub fn lord_emdawn_rp_draw_indexed(
        ctx: *mut LordEmdawnCtx,
        rp_id: u64,
        indices: u32,
        insts: u32,
        first_idx: u32,
        base_v: i32,
        first_i: u32,
    );
    pub fn lord_emdawn_rp_draw_indexed_indirect(
        ctx: *mut LordEmdawnCtx,
        rp_id: u64,
        buf_id: u64,
        offset: u64,
    );
    pub fn lord_emdawn_rp_end(ctx: *mut LordEmdawnCtx, rp_id: u64);
    pub fn lord_emdawn_begin_compute_pass(ctx: *mut LordEmdawnCtx, enc_id: u64) -> u64;
    pub fn lord_emdawn_cp_set_pipeline(ctx: *mut LordEmdawnCtx, cp_id: u64, pipe_id: u64);
    pub fn lord_emdawn_cp_set_bg(ctx: *mut LordEmdawnCtx, cp_id: u64, slot: u32, bg_id: u64);
    pub fn lord_emdawn_cp_dispatch(ctx: *mut LordEmdawnCtx, cp_id: u64, x: u32, y: u32, z: u32);
    pub fn lord_emdawn_cp_end(ctx: *mut LordEmdawnCtx, cp_id: u64);
    pub fn lord_emdawn_submit_and_present(
        ctx: *mut LordEmdawnCtx,
        enc_id: u64,
        surface_view_id: u64,
    );
}
