#pragma once
#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct LordEmdawnCtx LordEmdawnCtx;

typedef struct LordDeviceCapsC {
    bool subgroups;
    uint32_t subgroup_min_size;
    uint32_t subgroup_max_size;
    bool multi_draw_indirect;
    bool indirect_first_instance;
    bool float32_filterable;
    bool timestamp_query;
    uint32_t surface_format;
} LordDeviceCapsC;

LordEmdawnCtx* lord_emdawn_create(const char* canvas_selector, uint32_t width, uint32_t height, LordDeviceCapsC* out_caps);
void lord_emdawn_destroy(LordEmdawnCtx* ctx);
void lord_emdawn_resize(LordEmdawnCtx* ctx, uint32_t width, uint32_t height);

uint64_t lord_emdawn_create_buffer(LordEmdawnCtx* ctx, uint64_t size, uint32_t usage_bits, const void* initial_data, uint64_t initial_len);
void lord_emdawn_write_buffer(LordEmdawnCtx* ctx, uint64_t buf_id, uint64_t offset, const void* data, uint64_t len);
void lord_emdawn_destroy_buffer(LordEmdawnCtx* ctx, uint64_t buf_id);

uint64_t lord_emdawn_create_texture(LordEmdawnCtx* ctx, uint32_t w, uint32_t h, uint32_t layers, uint32_t mips, uint32_t fmt, uint32_t usage, uint32_t dim);
void lord_emdawn_write_texture_2d(LordEmdawnCtx* ctx, uint64_t tex_id, uint32_t mip, uint32_t layer, uint32_t w, uint32_t h, uint32_t bpr, const void* data, uint64_t len);
uint64_t lord_emdawn_create_view(LordEmdawnCtx* ctx, uint64_t tex_id, uint32_t base_mip, uint32_t mip_count, uint32_t base_layer, uint32_t layer_count, uint32_t dim);
void lord_emdawn_destroy_texture(LordEmdawnCtx* ctx, uint64_t tex_id);
void lord_emdawn_destroy_view(LordEmdawnCtx* ctx, uint64_t view_id);

uint64_t lord_emdawn_create_sampler(LordEmdawnCtx* ctx, uint32_t mag, uint32_t min, uint32_t mip, uint32_t addr, int32_t compare_op);
uint64_t lord_emdawn_create_shader_wgsl(LordEmdawnCtx* ctx, const char* wgsl_ptr, uint32_t wgsl_len);
uint64_t lord_emdawn_create_bgl(LordEmdawnCtx* ctx, const uint32_t* packed_entries, uint32_t count);
uint64_t lord_emdawn_create_bg(LordEmdawnCtx* ctx, uint64_t bgl_id, const uint64_t* packed_entries, uint32_t count);
void lord_emdawn_destroy_bg(LordEmdawnCtx* ctx, uint64_t bg_id);

uint64_t lord_emdawn_create_compute_pipeline(LordEmdawnCtx* ctx, const uint64_t* bgl_ids, uint32_t bgl_count, uint64_t shader_id, const char* entry_ptr, uint32_t entry_len);
uint64_t lord_emdawn_create_render_pipeline(
    LordEmdawnCtx* ctx,
    const uint64_t* bgl_ids,
    uint32_t bgl_count,
    uint64_t vs_id,
    const char* vs_entry,
    uint64_t fs_id,
    const char* fs_entry,
    const uint32_t* vertex_desc,
    uint32_t vertex_desc_len,
    const uint32_t* color_targets,
    uint32_t color_target_count,
    int32_t depth_format,
    bool depth_write,
    uint32_t depth_compare,
    uint32_t cull_mode
);

uint64_t lord_emdawn_acquire_surface_view(LordEmdawnCtx* ctx);
uint64_t lord_emdawn_begin_encoder(LordEmdawnCtx* ctx);
void lord_emdawn_clear_buffer(LordEmdawnCtx* ctx, uint64_t enc_id, uint64_t buf_id, uint64_t offset, uint64_t size);
void lord_emdawn_copy_buffer(LordEmdawnCtx* ctx, uint64_t enc_id, uint64_t src, uint64_t src_off, uint64_t dst, uint64_t dst_off, uint64_t size);

uint64_t lord_emdawn_begin_render_pass(LordEmdawnCtx* ctx, uint64_t enc_id, const uint64_t* color_views, const float* clear_rgba, const uint32_t* load_store_flags, uint32_t color_count, uint64_t depth_view, float depth_clear, uint32_t depth_flags);
void lord_emdawn_rp_set_pipeline(LordEmdawnCtx* ctx, uint64_t rp_id, uint64_t pipe_id);
void lord_emdawn_rp_set_bg(LordEmdawnCtx* ctx, uint64_t rp_id, uint32_t slot, uint64_t bg_id);
void lord_emdawn_rp_set_vb(LordEmdawnCtx* ctx, uint64_t rp_id, uint32_t slot, uint64_t buf_id, uint64_t offset);
void lord_emdawn_rp_set_ib_u32(LordEmdawnCtx* ctx, uint64_t rp_id, uint64_t buf_id, uint64_t offset);
void lord_emdawn_rp_draw(LordEmdawnCtx* ctx, uint64_t rp_id, uint32_t verts, uint32_t insts, uint32_t first_v, uint32_t first_i);
void lord_emdawn_rp_draw_indexed(LordEmdawnCtx* ctx, uint64_t rp_id, uint32_t indices, uint32_t insts, uint32_t first_idx, int32_t base_v, uint32_t first_i);
void lord_emdawn_rp_draw_indexed_indirect(LordEmdawnCtx* ctx, uint64_t rp_id, uint64_t buf_id, uint64_t offset);
void lord_emdawn_rp_end(LordEmdawnCtx* ctx, uint64_t rp_id);

uint64_t lord_emdawn_begin_compute_pass(LordEmdawnCtx* ctx, uint64_t enc_id);
void lord_emdawn_cp_set_pipeline(LordEmdawnCtx* ctx, uint64_t cp_id, uint64_t pipe_id);
void lord_emdawn_cp_set_bg(LordEmdawnCtx* ctx, uint64_t cp_id, uint32_t slot, uint64_t bg_id);
void lord_emdawn_cp_dispatch(LordEmdawnCtx* ctx, uint64_t cp_id, uint32_t x, uint32_t y, uint32_t z);
void lord_emdawn_cp_end(LordEmdawnCtx* ctx, uint64_t cp_id);

void lord_emdawn_submit_and_present(LordEmdawnCtx* ctx, uint64_t enc_id, uint64_t surface_view_id);

#ifdef __cplusplus
}
#endif
