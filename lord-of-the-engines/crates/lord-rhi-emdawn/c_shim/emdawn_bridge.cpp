#include "emdawn_bridge.h"

#ifdef __EMSCRIPTEN__
#include <emscripten/emscripten.h>
#include <webgpu/webgpu.h>
#include <vector>
#include <unordered_map>
#include <cstring>
#include <string>

struct LordEmdawnCtx {
    WGPUInstance instance = nullptr;
    WGPUAdapter adapter = nullptr;
    WGPUDevice device = nullptr;
    WGPUQueue queue = nullptr;
    WGPUSurface surface = nullptr;
    uint32_t width = 1280;
    uint32_t height = 720;
    WGPUTextureFormat surface_format = WGPUTextureFormat_BGRA8UnormSrgb;

    uint64_t next_id = 1;
    std::unordered_map<uint64_t, WGPUBuffer> buffers;
    std::unordered_map<uint64_t, WGPUTexture> textures;
    std::unordered_map<uint64_t, WGPUTextureView> views;
    std::unordered_map<uint64_t, WGPUSampler> samplers;
    std::unordered_map<uint64_t, WGPUShaderModule> shaders;
    std::unordered_map<uint64_t, WGPUBindGroupLayout> bgls;
    std::unordered_map<uint64_t, WGPUBindGroup> bgs;
    std::unordered_map<uint64_t, WGPUComputePipeline> cpipes;
    std::unordered_map<uint64_t, WGPURenderPipeline> rpipes;
    std::unordered_map<uint64_t, WGPUCommandEncoder> encoders;
    std::unordered_map<uint64_t, WGPURenderPassEncoder> rpasses;
    std::unordered_map<uint64_t, WGPUComputePassEncoder> cpasses;
};

static WGPUTextureFormat map_tex_fmt(uint32_t f) {
    switch (f) {
        case 0: return WGPUTextureFormat_BGRA8UnormSrgb;
        case 1: return WGPUTextureFormat_RGBA8UnormSrgb;
        case 2: return WGPUTextureFormat_RGBA8Unorm;
        case 3: return WGPUTextureFormat_RGBA16Float;
        case 4: return WGPUTextureFormat_RG16Float;
        case 5: return WGPUTextureFormat_RG32Float;
        case 6: return WGPUTextureFormat_R32Float;
        case 7: return WGPUTextureFormat_Depth32Float;
        default: return WGPUTextureFormat_RGBA8Unorm;
    }
}

static WGPUCompareFunction map_cmp(uint32_t c) {
    switch (c) {
        case 0: return WGPUCompareFunction_Less;
        case 1: return WGPUCompareFunction_LessEqual;
        case 2: return WGPUCompareFunction_GreaterEqual;
        default: return WGPUCompareFunction_Less;
    }
}

LordEmdawnCtx* lord_emdawn_create(const char* canvas_selector, uint32_t width, uint32_t height, LordDeviceCapsC* out_caps) {
    auto* ctx = new LordEmdawnCtx();
    ctx->width = width > 0 ? width : 1280;
    ctx->height = height > 0 ? height : 720;

    WGPUInstanceDescriptor inst_desc = {};
    ctx->instance = wgpuCreateInstance(&inst_desc);

    WGPUEmscriptenSurfaceSourceCanvasHTMLSelector canvas_desc = {};
    canvas_desc.chain.sType = WGPUSType_EmscriptenSurfaceSourceCanvasHTMLSelector;
    canvas_desc.selector = { canvas_selector, std::strlen(canvas_selector) };

    WGPUSurfaceDescriptor surf_desc = {};
    surf_desc.nextInChain = &canvas_desc.chain;
    ctx->surface = wgpuInstanceCreateSurface(ctx->instance, &surf_desc);

    struct AdapterWait { WGPUAdapter adapter = nullptr; bool done = false; } aw;
    WGPURequestAdapterOptions aopts = {};
    aopts.compatibleSurface = ctx->surface;
    aopts.powerPreference = WGPUPowerPreference_HighPerformance;
    WGPURequestAdapterCallbackInfo acb = {};
    acb.mode = WGPUCallbackMode_AllowSpontaneous;
    acb.userdata1 = &aw;
    acb.callback = [](WGPURequestAdapterStatus status, WGPUAdapter adapter, WGPUStringView, void* ud1, void*) {
        auto* w = static_cast<AdapterWait*>(ud1);
        if (status == WGPURequestAdapterStatus_Success) w->adapter = adapter;
        w->done = true;
    };
    wgpuInstanceRequestAdapter(ctx->instance, &aopts, acb);
    while (!aw.done) { emscripten_sleep(1); }
    ctx->adapter = aw.adapter;

    bool has_subgroups = wgpuAdapterHasFeature(ctx->adapter, WGPUFeatureName_Subgroups);
    bool has_f32_filter = wgpuAdapterHasFeature(ctx->adapter, WGPUFeatureName_Float32Filterable);
    bool has_indirect_first = wgpuAdapterHasFeature(ctx->adapter, WGPUFeatureName_IndirectFirstInstance);

    std::vector<WGPUFeatureName> req_features;
    if (has_subgroups) req_features.push_back(WGPUFeatureName_Subgroups);
    if (has_f32_filter) req_features.push_back(WGPUFeatureName_Float32Filterable);
    if (has_indirect_first) req_features.push_back(WGPUFeatureName_IndirectFirstInstance);

    struct DeviceWait { WGPUDevice device = nullptr; bool done = false; } dw;
    WGPUDeviceDescriptor ddesc = {};
    ddesc.requiredFeatureCount = req_features.size();
    ddesc.requiredFeatures = req_features.empty() ? nullptr : req_features.data();
    WGPURequestDeviceCallbackInfo dcb = {};
    dcb.mode = WGPUCallbackMode_AllowSpontaneous;
    dcb.userdata1 = &dw;
    dcb.callback = [](WGPURequestDeviceStatus status, WGPUDevice device, WGPUStringView, void* ud1, void*) {
        auto* w = static_cast<DeviceWait*>(ud1);
        if (status == WGPURequestDeviceStatus_Success) w->device = device;
        w->done = true;
    };
    wgpuAdapterRequestDevice(ctx->adapter, &ddesc, dcb);
    while (!dw.done) { emscripten_sleep(1); }
    ctx->device = dw.device;
    ctx->queue = wgpuDeviceGetQueue(ctx->device);

    WGPUSurfaceCapabilities scaps = {};
    wgpuSurfaceGetCapabilities(ctx->surface, ctx->adapter, &scaps);
    if (scaps.formatCount > 0) {
        ctx->surface_format = scaps.formats[0];
    }

    WGPUSurfaceConfiguration sconfig = {};
    sconfig.device = ctx->device;
    sconfig.format = ctx->surface_format;
    sconfig.usage = WGPUTextureUsage_RenderAttachment;
    sconfig.width = ctx->width;
    sconfig.height = ctx->height;
    sconfig.presentMode = WGPUPresentMode_Fifo;
    sconfig.alphaMode = WGPUCompositeAlphaMode_Opaque;
    wgpuSurfaceConfigure(ctx->surface, &sconfig);

    if (out_caps) {
        out_caps->subgroups = has_subgroups;
        out_caps->subgroup_min_size = 8;
        out_caps->subgroup_max_size = 64;
        out_caps->multi_draw_indirect = false;
        out_caps->indirect_first_instance = has_indirect_first;
        out_caps->float32_filterable = has_f32_filter;
        out_caps->timestamp_query = false;
        out_caps->surface_format = (ctx->surface_format == WGPUTextureFormat_RGBA8UnormSrgb) ? 1 : 0;
    }
    return ctx;
}

void lord_emdawn_destroy(LordEmdawnCtx* ctx) {
    delete ctx;
}

void lord_emdawn_resize(LordEmdawnCtx* ctx, uint32_t width, uint32_t height) {
    if (!ctx || width == 0 || height == 0) return;
    ctx->width = width;
    ctx->height = height;
    WGPUSurfaceConfiguration sconfig = {};
    sconfig.device = ctx->device;
    sconfig.format = ctx->surface_format;
    sconfig.usage = WGPUTextureUsage_RenderAttachment;
    sconfig.width = width;
    sconfig.height = height;
    sconfig.presentMode = WGPUPresentMode_Fifo;
    sconfig.alphaMode = WGPUCompositeAlphaMode_Opaque;
    wgpuSurfaceConfigure(ctx->surface, &sconfig);
}

uint64_t lord_emdawn_create_buffer(LordEmdawnCtx* ctx, uint64_t size, uint32_t usage_bits, const void* initial_data, uint64_t initial_len) {
    WGPUBufferDescriptor desc = {};
    desc.size = size < 16 ? 16 : size;
    WGPUBufferUsage u = WGPUBufferUsage_None;
    if (usage_bits & 1) u |= WGPUBufferUsage_Vertex;
    if (usage_bits & 2) u |= WGPUBufferUsage_Index;
    if (usage_bits & 4) u |= WGPUBufferUsage_Uniform;
    if (usage_bits & 8) u |= WGPUBufferUsage_Storage;
    if (usage_bits & 16) u |= WGPUBufferUsage_Indirect;
    if (usage_bits & 32) u |= WGPUBufferUsage_CopySrc;
    if (usage_bits & 64) u |= WGPUBufferUsage_CopyDst;
    if (initial_data) u |= WGPUBufferUsage_CopyDst;
    desc.usage = u;
    WGPUBuffer buf = wgpuDeviceCreateBuffer(ctx->device, &desc);
    if (initial_data && initial_len > 0) {
        wgpuQueueWriteBuffer(ctx->queue, buf, 0, initial_data, initial_len);
    }
    uint64_t id = ctx->next_id++;
    ctx->buffers[id] = buf;
    return id;
}

void lord_emdawn_write_buffer(LordEmdawnCtx* ctx, uint64_t buf_id, uint64_t offset, const void* data, uint64_t len) {
    auto it = ctx->buffers.find(buf_id);
    if (it != ctx->buffers.end() && len > 0) {
        wgpuQueueWriteBuffer(ctx->queue, it->second, offset, data, len);
    }
}

void lord_emdawn_destroy_buffer(LordEmdawnCtx* ctx, uint64_t buf_id) {
    auto it = ctx->buffers.find(buf_id);
    if (it != ctx->buffers.end()) {
        wgpuBufferRelease(it->second);
        ctx->buffers.erase(it);
    }
}

uint64_t lord_emdawn_create_texture(LordEmdawnCtx* ctx, uint32_t w, uint32_t h, uint32_t layers, uint32_t mips, uint32_t fmt, uint32_t usage, uint32_t dim) {
    WGPUTextureDescriptor desc = {};
    desc.size = { w, h, layers };
    desc.mipLevelCount = mips;
    desc.sampleCount = 1;
    desc.dimension = (dim == 2) ? WGPUTextureDimension_3D : WGPUTextureDimension_2D;
    desc.format = map_tex_fmt(fmt);
    WGPUTextureUsage u = WGPUTextureUsage_None;
    if (usage & 1) u |= WGPUTextureUsage_TextureBinding;
    if (usage & 2) u |= WGPUTextureUsage_StorageBinding;
    if (usage & 4) u |= WGPUTextureUsage_RenderAttachment;
    if (usage & 8) u |= WGPUTextureUsage_CopySrc;
    if (usage & 16) u |= WGPUTextureUsage_CopyDst;
    desc.usage = u;
    uint64_t id = ctx->next_id++;
    ctx->textures[id] = wgpuDeviceCreateTexture(ctx->device, &desc);
    return id;
}

void lord_emdawn_write_texture_2d(LordEmdawnCtx* ctx, uint64_t tex_id, uint32_t mip, uint32_t layer, uint32_t w, uint32_t h, uint32_t bpr, const void* data, uint64_t len) {
    auto it = ctx->textures.find(tex_id);
    if (it == ctx->textures.end()) return;
    WGPUTexelCopyTextureInfo dst = {};
    dst.texture = it->second;
    dst.mipLevel = mip;
    dst.origin = { 0, 0, layer };
    WGPUTexelCopyBufferLayout layout = {};
    layout.bytesPerRow = bpr;
    layout.rowsPerImage = h;
    WGPUExtent3D ext = { w, h, 1 };
    wgpuQueueWriteTexture(ctx->queue, &dst, data, len, &layout, &ext);
}

uint64_t lord_emdawn_create_view(LordEmdawnCtx* ctx, uint64_t tex_id, uint32_t base_mip, uint32_t mip_count, uint32_t base_layer, uint32_t layer_count, uint32_t dim) {
    WGPUTextureViewDescriptor desc = {};
    desc.baseMipLevel = base_mip;
    desc.mipLevelCount = mip_count;
    desc.baseArrayLayer = base_layer;
    desc.arrayLayerCount = layer_count;
    desc.dimension = (dim == 1) ? WGPUTextureViewDimension_2DArray : (dim == 2 ? WGPUTextureViewDimension_3D : (dim == 3 ? WGPUTextureViewDimension_Cube : WGPUTextureViewDimension_2D));
    uint64_t id = ctx->next_id++;
    ctx->views[id] = wgpuTextureCreateView(ctx->textures[tex_id], &desc);
    return id;
}

void lord_emdawn_destroy_texture(LordEmdawnCtx* ctx, uint64_t tex_id) {
    auto it = ctx->textures.find(tex_id);
    if (it != ctx->textures.end()) { wgpuTextureRelease(it->second); ctx->textures.erase(it); }
}

void lord_emdawn_destroy_view(LordEmdawnCtx* ctx, uint64_t view_id) {
    auto it = ctx->views.find(view_id);
    if (it != ctx->views.end()) { wgpuTextureViewRelease(it->second); ctx->views.erase(it); }
}

uint64_t lord_emdawn_create_sampler(LordEmdawnCtx* ctx, uint32_t mag, uint32_t min, uint32_t mip, uint32_t addr, int32_t compare_op) {
    WGPUSamplerDescriptor desc = {};
    desc.magFilter = mag ? WGPUFilterMode_Linear : WGPUFilterMode_Nearest;
    desc.minFilter = min ? WGPUFilterMode_Linear : WGPUFilterMode_Nearest;
    desc.mipmapFilter = mip ? WGPUMipmapFilterMode_Linear : WGPUMipmapFilterMode_Nearest;
    WGPUAddressMode am = addr ? WGPUAddressMode_Repeat : WGPUAddressMode_ClampToEdge;
    desc.addressModeU = am;
    desc.addressModeV = am;
    desc.addressModeW = am;
    desc.maxAnisotropy = 1;
    if (compare_op >= 0) desc.compare = map_cmp(static_cast<uint32_t>(compare_op));
    uint64_t id = ctx->next_id++;
    ctx->samplers[id] = wgpuDeviceCreateSampler(ctx->device, &desc);
    return id;
}

uint64_t lord_emdawn_create_shader_wgsl(LordEmdawnCtx* ctx, const char* wgsl_ptr, uint32_t wgsl_len) {
    WGPUShaderSourceWGSL wgsl_src = {};
    wgsl_src.chain.sType = WGPUSType_ShaderSourceWGSL;
    wgsl_src.code = { wgsl_ptr, wgsl_len };
    WGPUShaderModuleDescriptor desc = {};
    desc.nextInChain = &wgsl_src.chain;
    uint64_t id = ctx->next_id++;
    ctx->shaders[id] = wgpuDeviceCreateShaderModule(ctx->device, &desc);
    return id;
}

uint64_t lord_emdawn_create_bgl(LordEmdawnCtx* ctx, const uint32_t* packed_entries, uint32_t count) {
    std::vector<WGPUBindGroupLayoutEntry> entries(count);
    for (uint32_t i = 0; i < count; ++i) {
        const uint32_t* e = packed_entries + i * 6;
        auto& out = entries[i];
        out = {};
        out.binding = e[0];
        WGPUShaderStage vis = WGPUShaderStage_None;
        if (e[1] & 1) vis |= WGPUShaderStage_Vertex;
        if (e[1] & 2) vis |= WGPUShaderStage_Fragment;
        if (e[1] & 4) vis |= WGPUShaderStage_Compute;
        out.visibility = vis;
        switch (e[2]) {
            case 0: out.buffer.type = WGPUBufferBindingType_Uniform; break;
            case 1: out.buffer.type = e[3] ? WGPUBufferBindingType_ReadOnlyStorage : WGPUBufferBindingType_Storage; break;
            case 2:
                out.texture.sampleType = e[4] ? WGPUTextureSampleType_Float : WGPUTextureSampleType_UnfilterableFloat;
                out.texture.viewDimension = (e[3] == 1) ? WGPUTextureViewDimension_2DArray : (e[3] == 2 ? WGPUTextureViewDimension_3D : WGPUTextureViewDimension_2D);
                break;
            case 3:
                out.texture.sampleType = WGPUTextureSampleType_Depth;
                out.texture.viewDimension = (e[3] == 1) ? WGPUTextureViewDimension_2DArray : WGPUTextureViewDimension_2D;
                break;
            case 4:
                out.storageTexture.access = WGPUStorageTextureAccess_WriteOnly;
                out.storageTexture.format = map_tex_fmt(e[4]);
                out.storageTexture.viewDimension = (e[3] == 2) ? WGPUTextureViewDimension_3D : WGPUTextureViewDimension_2D;
                break;
            case 5:
                out.sampler.type = e[3] ? WGPUSamplerBindingType_Comparison : WGPUSamplerBindingType_Filtering;
                break;
        }
    }
    WGPUBindGroupLayoutDescriptor desc = {};
    desc.entryCount = count;
    desc.entries = entries.data();
    uint64_t id = ctx->next_id++;
    ctx->bgls[id] = wgpuDeviceCreateBindGroupLayout(ctx->device, &desc);
    return id;
}

uint64_t lord_emdawn_create_bg(LordEmdawnCtx* ctx, uint64_t bgl_id, const uint64_t* packed_entries, uint32_t count) {
    std::vector<WGPUBindGroupEntry> entries(count);
    for (uint32_t i = 0; i < count; ++i) {
        const uint64_t* e = packed_entries + i * 5;
        auto& out = entries[i];
        out = {};
        out.binding = static_cast<uint32_t>(e[0]);
        if (e[1] == 0) {
            out.buffer = ctx->buffers[e[2]];
            out.offset = e[3];
            out.size = e[4] == 0 ? WGPU_WHOLE_SIZE : e[4];
        } else if (e[1] == 1) {
            out.textureView = ctx->views[e[2]];
        } else {
            out.sampler = ctx->samplers[e[2]];
        }
    }
    WGPUBindGroupDescriptor desc = {};
    desc.layout = ctx->bgls[bgl_id];
    desc.entryCount = count;
    desc.entries = entries.data();
    uint64_t id = ctx->next_id++;
    ctx->bgs[id] = wgpuDeviceCreateBindGroup(ctx->device, &desc);
    return id;
}

void lord_emdawn_destroy_bg(LordEmdawnCtx* ctx, uint64_t bg_id) {
    auto it = ctx->bgs.find(bg_id);
    if (it != ctx->bgs.end()) { wgpuBindGroupRelease(it->second); ctx->bgs.erase(it); }
}

uint64_t lord_emdawn_create_compute_pipeline(LordEmdawnCtx* ctx, const uint64_t* bgl_ids, uint32_t bgl_count, uint64_t shader_id, const char* entry_ptr, uint32_t entry_len) {
    std::vector<WGPUBindGroupLayout> bgls(bgl_count);
    for (uint32_t i = 0; i < bgl_count; ++i) bgls[i] = ctx->bgls[bgl_ids[i]];
    WGPUPipelineLayoutDescriptor pld = {};
    pld.bindGroupLayoutCount = bgl_count;
    pld.bindGroupLayouts = bgls.data();
    WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx->device, &pld);

    WGPUComputePipelineDescriptor desc = {};
    desc.layout = pl;
    desc.compute.module = ctx->shaders[shader_id];
    desc.compute.entryPoint = { entry_ptr, entry_len };
    uint64_t id = ctx->next_id++;
    ctx->cpipes[id] = wgpuDeviceCreateComputePipeline(ctx->device, &desc);
    wgpuPipelineLayoutRelease(pl);
    return id;
}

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
) {
    std::vector<WGPUBindGroupLayout> bgls(bgl_count);
    for (uint32_t i = 0; i < bgl_count; ++i) bgls[i] = ctx->bgls[bgl_ids[i]];
    WGPUPipelineLayoutDescriptor pld = {};
    pld.bindGroupLayoutCount = bgl_count;
    pld.bindGroupLayouts = bgls.data();
    WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx->device, &pld);

    std::vector<WGPUVertexAttribute> attrs;
    std::vector<WGPUVertexBufferLayout> vbls;
    uint32_t cursor = 0;
    while (cursor < vertex_desc_len) {
        uint32_t stride = vertex_desc[cursor++];
        uint32_t attr_count = vertex_desc[cursor++];
        uint32_t start_attr = static_cast<uint32_t>(attrs.size());
        for (uint32_t a = 0; a < attr_count; ++a) {
            WGPUVertexAttribute va = {};
            va.shaderLocation = vertex_desc[cursor++];
            va.offset = vertex_desc[cursor++];
            uint32_t fmt = vertex_desc[cursor++];
            va.format = fmt == 0 ? WGPUVertexFormat_Float32x2 : (fmt == 1 ? WGPUVertexFormat_Float32x3 : (fmt == 2 ? WGPUVertexFormat_Float32x4 : WGPUVertexFormat_Uint32));
            attrs.push_back(va);
        }
        WGPUVertexBufferLayout vbl = {};
        vbl.arrayStride = stride;
        vbl.stepMode = WGPUVertexStepMode_Vertex;
        vbl.attributeCount = attr_count;
        vbl.attributes = attrs.data() + start_attr;
        vbls.push_back(vbl);
    }

    std::vector<WGPUColorTargetState> targets(color_target_count);
    for (uint32_t i = 0; i < color_target_count; ++i) {
        targets[i] = {};
        targets[i].format = map_tex_fmt(color_targets[i * 2]);
        targets[i].writeMask = WGPUColorWriteMask_All;
    }

    WGPURenderPipelineDescriptor desc = {};
    desc.layout = pl;
    desc.vertex.module = ctx->shaders[vs_id];
    desc.vertex.entryPoint = { vs_entry, std::strlen(vs_entry) };
    desc.vertex.bufferCount = vbls.size();
    desc.vertex.buffers = vbls.data();

    WGPUFragmentState frag = {};
    if (fs_id != 0 && fs_entry != nullptr) {
        frag.module = ctx->shaders[fs_id];
        frag.entryPoint = { fs_entry, std::strlen(fs_entry) };
        frag.targetCount = targets.size();
        frag.targets = targets.data();
        desc.fragment = &frag;
    }

    desc.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    desc.primitive.frontFace = WGPUFrontFace_CCW;
    desc.primitive.cullMode = cull_mode == 1 ? WGPUCullMode_Front : (cull_mode == 2 ? WGPUCullMode_Back : WGPUCullMode_None);

    WGPUDepthStencilState ds = {};
    if (depth_format >= 0) {
        ds.format = map_tex_fmt(static_cast<uint32_t>(depth_format));
        ds.depthWriteEnabled = depth_write ? WGPUOptionalBool_True : WGPUOptionalBool_False;
        ds.depthCompare = map_cmp(depth_compare);
        desc.depthStencil = &ds;
    }

    uint64_t id = ctx->next_id++;
    ctx->rpipes[id] = wgpuDeviceCreateRenderPipeline(ctx->device, &desc);
    wgpuPipelineLayoutRelease(pl);
    return id;
}

uint64_t lord_emdawn_acquire_surface_view(LordEmdawnCtx* ctx) {
    WGPUSurfaceTexture st = {};
    wgpuSurfaceGetCurrentTexture(ctx->surface, &st);
    uint64_t id = ctx->next_id++;
    ctx->views[id] = wgpuTextureCreateView(st.texture, nullptr);
    return id;
}

uint64_t lord_emdawn_begin_encoder(LordEmdawnCtx* ctx) {
    uint64_t id = ctx->next_id++;
    ctx->encoders[id] = wgpuDeviceCreateCommandEncoder(ctx->device, nullptr);
    return id;
}

void lord_emdawn_clear_buffer(LordEmdawnCtx* ctx, uint64_t enc_id, uint64_t buf_id, uint64_t offset, uint64_t size) {
    wgpuCommandEncoderClearBuffer(ctx->encoders[enc_id], ctx->buffers[buf_id], offset, size == 0 ? WGPU_WHOLE_SIZE : size);
}

void lord_emdawn_copy_buffer(LordEmdawnCtx* ctx, uint64_t enc_id, uint64_t src, uint64_t src_off, uint64_t dst, uint64_t dst_off, uint64_t size) {
    wgpuCommandEncoderCopyBufferToBuffer(ctx->encoders[enc_id], ctx->buffers[src], src_off, ctx->buffers[dst], dst_off, size);
}

uint64_t lord_emdawn_begin_render_pass(LordEmdawnCtx* ctx, uint64_t enc_id, const uint64_t* color_views, const float* clear_rgba, const uint32_t* load_store_flags, uint32_t color_count, uint64_t depth_view, float depth_clear, uint32_t depth_flags) {
    std::vector<WGPURenderPassColorAttachment> catts(color_count);
    for (uint32_t i = 0; i < color_count; ++i) {
        catts[i] = {};
        catts[i].view = ctx->views[color_views[i]];
        catts[i].loadOp = (load_store_flags[i] & 1) ? WGPULoadOp_Clear : WGPULoadOp_Load;
        catts[i].storeOp = (load_store_flags[i] & 2) ? WGPUStoreOp_Store : WGPUStoreOp_Discard;
        catts[i].clearValue = { clear_rgba[i*4], clear_rgba[i*4+1], clear_rgba[i*4+2], clear_rgba[i*4+3] };
    }
    WGPURenderPassDepthStencilAttachment da = {};
    WGPURenderPassDescriptor desc = {};
    desc.colorAttachmentCount = color_count;
    desc.colorAttachments = catts.data();
    if (depth_view != 0) {
        da.view = ctx->views[depth_view];
        da.depthLoadOp = (depth_flags & 1) ? WGPULoadOp_Clear : WGPULoadOp_Load;
        da.depthStoreOp = (depth_flags & 2) ? WGPUStoreOp_Store : WGPUStoreOp_Discard;
        da.depthClearValue = depth_clear;
        desc.depthStencilAttachment = &da;
    }
    uint64_t id = ctx->next_id++;
    ctx->rpasses[id] = wgpuCommandEncoderBeginRenderPass(ctx->encoders[enc_id], &desc);
    return id;
}

void lord_emdawn_rp_set_pipeline(LordEmdawnCtx* ctx, uint64_t rp_id, uint64_t pipe_id) {
    wgpuRenderPassEncoderSetPipeline(ctx->rpasses[rp_id], ctx->rpipes[pipe_id]);
}
void lord_emdawn_rp_set_bg(LordEmdawnCtx* ctx, uint64_t rp_id, uint32_t slot, uint64_t bg_id) {
    wgpuRenderPassEncoderSetBindGroup(ctx->rpasses[rp_id], slot, ctx->bgs[bg_id], 0, nullptr);
}
void lord_emdawn_rp_set_vb(LordEmdawnCtx* ctx, uint64_t rp_id, uint32_t slot, uint64_t buf_id, uint64_t offset) {
    wgpuRenderPassEncoderSetVertexBuffer(ctx->rpasses[rp_id], slot, ctx->buffers[buf_id], offset, WGPU_WHOLE_SIZE);
}
void lord_emdawn_rp_set_ib_u32(LordEmdawnCtx* ctx, uint64_t rp_id, uint64_t buf_id, uint64_t offset) {
    wgpuRenderPassEncoderSetIndexBuffer(ctx->rpasses[rp_id], ctx->buffers[buf_id], WGPUIndexFormat_Uint32, offset, WGPU_WHOLE_SIZE);
}
void lord_emdawn_rp_draw(LordEmdawnCtx* ctx, uint64_t rp_id, uint32_t verts, uint32_t insts, uint32_t first_v, uint32_t first_i) {
    wgpuRenderPassEncoderDraw(ctx->rpasses[rp_id], verts, insts, first_v, first_i);
}
void lord_emdawn_rp_draw_indexed(LordEmdawnCtx* ctx, uint64_t rp_id, uint32_t indices, uint32_t insts, uint32_t first_idx, int32_t base_v, uint32_t first_i) {
    wgpuRenderPassEncoderDrawIndexed(ctx->rpasses[rp_id], indices, insts, first_idx, base_v, first_i);
}
void lord_emdawn_rp_draw_indexed_indirect(LordEmdawnCtx* ctx, uint64_t rp_id, uint64_t buf_id, uint64_t offset) {
    wgpuRenderPassEncoderDrawIndexedIndirect(ctx->rpasses[rp_id], ctx->buffers[buf_id], offset);
}
void lord_emdawn_rp_end(LordEmdawnCtx* ctx, uint64_t rp_id) {
    wgpuRenderPassEncoderEnd(ctx->rpasses[rp_id]);
    wgpuRenderPassEncoderRelease(ctx->rpasses[rp_id]);
    ctx->rpasses.erase(rp_id);
}

uint64_t lord_emdawn_begin_compute_pass(LordEmdawnCtx* ctx, uint64_t enc_id) {
    uint64_t id = ctx->next_id++;
    ctx->cpasses[id] = wgpuCommandEncoderBeginComputePass(ctx->encoders[enc_id], nullptr);
    return id;
}
void lord_emdawn_cp_set_pipeline(LordEmdawnCtx* ctx, uint64_t cp_id, uint64_t pipe_id) {
    wgpuComputePassEncoderSetPipeline(ctx->cpasses[cp_id], ctx->cpipes[pipe_id]);
}
void lord_emdawn_cp_set_bg(LordEmdawnCtx* ctx, uint64_t cp_id, uint32_t slot, uint64_t bg_id) {
    wgpuComputePassEncoderSetBindGroup(ctx->cpasses[cp_id], slot, ctx->bgs[bg_id], 0, nullptr);
}
void lord_emdawn_cp_dispatch(LordEmdawnCtx* ctx, uint64_t cp_id, uint32_t x, uint32_t y, uint32_t z) {
    wgpuComputePassEncoderDispatchWorkgroups(ctx->cpasses[cp_id], x, y, z);
}
void lord_emdawn_cp_end(LordEmdawnCtx* ctx, uint64_t cp_id) {
    wgpuComputePassEncoderEnd(ctx->cpasses[cp_id]);
    wgpuComputePassEncoderRelease(ctx->cpasses[cp_id]);
    ctx->cpasses.erase(cp_id);
}

void lord_emdawn_submit_and_present(LordEmdawnCtx* ctx, uint64_t enc_id, uint64_t surface_view_id) {
    WGPUCommandBuffer cmd = wgpuCommandEncoderFinish(ctx->encoders[enc_id], nullptr);
    wgpuCommandEncoderRelease(ctx->encoders[enc_id]);
    ctx->encoders.erase(enc_id);
    wgpuQueueSubmit(ctx->queue, 1, &cmd);
    wgpuCommandBufferRelease(cmd);
    lord_emdawn_destroy_view(ctx, surface_view_id);
}
#endif
