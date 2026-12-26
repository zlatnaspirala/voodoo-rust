#include "emdawn_bridge.h"

#ifdef __EMSCRIPTEN__
#include <emscripten/emscripten.h>
#include <webgpu/webgpu.h>
#include "webgl2_backend.hpp"
#include <vector>
#include <algorithm>
#include <unordered_map>
#include <unordered_set>
#include <cstring>
#include <string>
#include <sstream>

struct VoodooEmdawnCtx {
    bool use_webgl2 = false;
    Gl2State gl2;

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
    std::unordered_set<uint64_t> render_pass_pipeline_bound;
    std::unordered_set<uint64_t> render_pass_missing_pipeline_warned;
    std::unordered_map<uint64_t, WGPUComputePassEncoder> cpasses;
};

struct VoodooValidationScopeWait {
    bool done = false;
    bool failed = false;
    std::string message;
};

static bool pop_validation_error_scope(WGPUDevice device, std::string* out_message) {
    VoodooValidationScopeWait wait;
    WGPUPopErrorScopeCallbackInfo callback = {};
    callback.mode = WGPUCallbackMode_AllowSpontaneous;
    callback.userdata1 = &wait;
    callback.callback = [](WGPUPopErrorScopeStatus status, WGPUErrorType type,
                           WGPUStringView message, void* userdata1, void*) {
        auto* result = static_cast<VoodooValidationScopeWait*>(userdata1);
        result->failed = status != WGPUPopErrorScopeStatus_Success
            || type != WGPUErrorType_NoError;
        if (message.data && message.length > 0) {
            result->message.assign(message.data, message.length);
        }
        result->done = true;
    };
    wgpuDevicePopErrorScope(device, callback);
    while (!wait.done) { emscripten_sleep(1); }
    if (wait.failed && out_message) {
        *out_message = wait.message.empty() ? "WebGPU validation error" : wait.message;
    }
    return wait.failed;
}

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
        case 8: return WGPUTextureFormat_BGRA8Unorm;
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

static bool init_webgl2_fallback(VoodooEmdawnCtx* ctx, const char* canvas_selector, uint32_t width, uint32_t height, VoodooDeviceCapsC* out_caps) {
    if (!ctx->gl2.init(canvas_selector, width, height)) {
        return false;
    }
    ctx->use_webgl2 = true;
    if (out_caps) {
        out_caps->subgroups = false;
        out_caps->subgroup_min_size = 0;
        out_caps->subgroup_max_size = 0;
        out_caps->multi_draw_indirect = false;
        out_caps->indirect_first_instance = false;
        out_caps->float32_filterable = false;
        out_caps->timestamp_query = false;
        out_caps->compute_supported = false;
        out_caps->indirect_draw_supported = false;
        out_caps->storage_buffers_in_vertex = false;
        out_caps->is_webgl2 = true;
        out_caps->surface_format = 1;
    }
    EM_ASM({
        window.__VOODOO_ACTIVE_BACKEND = "WebGL 2.0 (Android TV / Compat Fallback)";
        if (typeof window.__voodooUpdateBackendBadge === 'function') {
            window.__voodooUpdateBackendBadge(window.__VOODOO_ACTIVE_BACKEND);
        }
    });
    return true;
}

VoodooEmdawnCtx* voodoo_emdawn_create(const char* canvas_selector, uint32_t width, uint32_t height, VoodooDeviceCapsC* out_caps) {
    auto* ctx = new VoodooEmdawnCtx();
    ctx->width = width > 0 ? width : 1280;
    ctx->height = height > 0 ? height : 720;

    int force_webgl2 = EM_ASM_INT({
        var params = (typeof location !== 'undefined') ? new URLSearchParams(location.search) : null;
        if (params && params.get('renderer') === 'webgl2') return 1;
        return (typeof navigator !== 'undefined' && !!navigator.gpu) ? 0 : 1;
    });

    if (force_webgl2) {
        if (init_webgl2_fallback(ctx, canvas_selector, ctx->width, ctx->height, out_caps)) {
            return ctx;
        }
        delete ctx;
        return nullptr;
    }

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

    // Android TV WebView or blacklisted GPUs may expose navigator.gpu yet fail adapter acquisition -> fall back cleanly to WebGL2
    if (!ctx->adapter) {
        if (init_webgl2_fallback(ctx, canvas_selector, ctx->width, ctx->height, out_caps)) {
            return ctx;
        }
        delete ctx;
        return nullptr;
    }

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

    if (!ctx->device) {
        if (init_webgl2_fallback(ctx, canvas_selector, ctx->width, ctx->height, out_caps)) {
            return ctx;
        }
        delete ctx;
        return nullptr;
    }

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
        out_caps->compute_supported = true;
        out_caps->indirect_draw_supported = true;
        out_caps->storage_buffers_in_vertex = true;
        out_caps->is_webgl2 = false;
        switch (ctx->surface_format) {
            case WGPUTextureFormat_RGBA8UnormSrgb: out_caps->surface_format = 1; break;
            case WGPUTextureFormat_RGBA8Unorm: out_caps->surface_format = 2; break;
            case WGPUTextureFormat_BGRA8Unorm: out_caps->surface_format = 8; break;
            case WGPUTextureFormat_BGRA8UnormSrgb:
            default: out_caps->surface_format = 0; break;
        }
    }
    EM_ASM({
        window.__VOODOO_ACTIVE_BACKEND = "WebGPU (emdawnwebgpu)";
        if (typeof window.__voodooUpdateBackendBadge === 'function') {
            window.__voodooUpdateBackendBadge(window.__VOODOO_ACTIVE_BACKEND);
        }
    });
    return ctx;
}

void voodoo_emdawn_destroy(VoodooEmdawnCtx* ctx) {
    if (!ctx) return;
    if (ctx->use_webgl2) {
        ctx->gl2.destroy();
    }
    delete ctx;
}

void voodoo_emdawn_resize(VoodooEmdawnCtx* ctx, uint32_t width, uint32_t height) {
    if (!ctx || width == 0 || height == 0) return;
    ctx->width = width;
    ctx->height = height;
    if (ctx->use_webgl2) {
        ctx->gl2.width = width;
        ctx->gl2.height = height;
        glViewport(0, 0, static_cast<GLsizei>(width), static_cast<GLsizei>(height));
        return;
    }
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

uint64_t voodoo_emdawn_create_buffer(VoodooEmdawnCtx* ctx, uint64_t size, uint32_t usage_bits, const void* initial_data, uint64_t initial_len) {
    if (ctx->use_webgl2) {
        return ctx->gl2.create_buffer(size, usage_bits, initial_data, initial_len);
    }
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

void voodoo_emdawn_write_buffer(VoodooEmdawnCtx* ctx, uint64_t buf_id, uint64_t offset, const void* data, uint64_t len) {
    if (ctx->use_webgl2) {
        ctx->gl2.write_buffer(buf_id, offset, data, len);
        return;
    }
    auto it = ctx->buffers.find(buf_id);
    if (it != ctx->buffers.end() && len > 0) {
        wgpuQueueWriteBuffer(ctx->queue, it->second, offset, data, len);
    }
}

void voodoo_emdawn_destroy_buffer(VoodooEmdawnCtx* ctx, uint64_t buf_id) {
    if (ctx->use_webgl2) {
        ctx->gl2.destroy_buffer(buf_id);
        return;
    }
    auto it = ctx->buffers.find(buf_id);
    if (it != ctx->buffers.end()) {
        wgpuBufferRelease(it->second);
        ctx->buffers.erase(it);
    }
}

uint64_t voodoo_emdawn_create_texture(VoodooEmdawnCtx* ctx, uint32_t w, uint32_t h, uint32_t layers, uint32_t mips, uint32_t fmt, uint32_t usage, uint32_t dim) {
    if (ctx->use_webgl2) {
        return ctx->gl2.create_texture(w, h, fmt);
    }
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

void voodoo_emdawn_write_texture_2d(VoodooEmdawnCtx* ctx, uint64_t tex_id, uint32_t mip, uint32_t layer, uint32_t w, uint32_t h, uint32_t bpr, const void* data, uint64_t len) {
    if (ctx->use_webgl2) {
        ctx->gl2.write_texture_2d(tex_id, mip, w, h, data);
        return;
    }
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

bool voodoo_emdawn_write_texture_region_2d(VoodooEmdawnCtx* ctx, uint64_t tex_id, uint32_t x, uint32_t y, uint32_t w, uint32_t h, uint32_t bpr, const void* data, uint64_t len) {
    if (!data || w == 0 || h == 0) return false;
    if (ctx->use_webgl2) {
        ctx->gl2.write_texture_region_2d(tex_id, x, y, w, h, data);
        return true;
    }
    auto it = ctx->textures.find(tex_id);
    if (it == ctx->textures.end()) return false;
    WGPUTexelCopyTextureInfo dst = {};
    dst.texture = it->second;
    dst.mipLevel = 0;
    dst.origin = { x, y, 0 };
    WGPUTexelCopyBufferLayout layout = {};
    layout.bytesPerRow = bpr;
    layout.rowsPerImage = h;
    WGPUExtent3D ext = { w, h, 1 };
    wgpuQueueWriteTexture(ctx->queue, &dst, data, len, &layout, &ext);
    return true;
}

uint64_t voodoo_emdawn_create_view(VoodooEmdawnCtx* ctx, uint64_t tex_id, uint32_t base_mip, uint32_t mip_count, uint32_t base_layer, uint32_t layer_count, uint32_t dim) {
    if (ctx->use_webgl2) {
        return ctx->gl2.create_view(tex_id);
    }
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

void voodoo_emdawn_destroy_texture(VoodooEmdawnCtx* ctx, uint64_t tex_id) {
    if (ctx->use_webgl2) {
        auto it = ctx->gl2.textures.find(tex_id);
        if (it != ctx->gl2.textures.end()) {
            glDeleteTextures(1, &it->second.id);
            ctx->gl2.textures.erase(it);
        }
        return;
    }
    auto it = ctx->textures.find(tex_id);
    if (it != ctx->textures.end()) { wgpuTextureRelease(it->second); ctx->textures.erase(it); }
}

void voodoo_emdawn_destroy_view(VoodooEmdawnCtx* ctx, uint64_t view_id) {
    if (ctx->use_webgl2) {
        ctx->gl2.views.erase(view_id);
        return;
    }
    auto it = ctx->views.find(view_id);
    if (it != ctx->views.end()) { wgpuTextureViewRelease(it->second); ctx->views.erase(it); }
}

uint64_t voodoo_emdawn_create_sampler(VoodooEmdawnCtx* ctx, uint32_t mag, uint32_t min, uint32_t mip, uint32_t addr, int32_t compare_op) {
    if (ctx->use_webgl2) {
        return ctx->gl2.create_sampler(mag, min, addr);
    }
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

struct VoodooCompilationInfoWait {
    bool done = false;
    bool succeeded = false;
    std::string message;
};

static std::string get_shader_compilation_messages(WGPUShaderModule shader) {
    VoodooCompilationInfoWait wait;
    WGPUCompilationInfoCallbackInfo callback = {};
    callback.mode = WGPUCallbackMode_AllowSpontaneous;
    callback.userdata1 = &wait;
    callback.callback = [](WGPUCompilationInfoRequestStatus status,
                           const WGPUCompilationInfo* info,
                           void* userdata1, void*) {
        auto* result = static_cast<VoodooCompilationInfoWait*>(userdata1);
        result->succeeded = status == WGPUCompilationInfoRequestStatus_Success;
        if (!result->succeeded || !info) {
            result->message = "WebGPU getCompilationInfo() did not complete successfully";
            result->done = true;
            return;
        }

        std::ostringstream output;
        for (size_t i = 0; i < info->messageCount; ++i) {
            const auto& message = info->messages[i];
            if (!message.message.data) continue;

            if (output.tellp() > 0) output << "\n";
            if (message.lineNum > 0) {
                output << "line " << message.lineNum;
                if (message.linePos > 0) output << ":" << message.linePos;
                output << ": ";
            }
            output.write(
                message.message.data,
                static_cast<std::streamsize>(message.message.length)
            );
        }
        result->message = output.str();
        result->done = true;
    };

    wgpuShaderModuleGetCompilationInfo(shader, callback);
    while (!wait.done) { emscripten_sleep(1); }
    return wait.message;
}

static void write_shader_error(char* buffer, uint32_t capacity, const std::string& message) {
    if (!buffer || capacity == 0) return;
    const size_t count = std::min<size_t>(message.size(), capacity - 1);
    if (count > 0) std::memcpy(buffer, message.data(), count);
    buffer[count] = '\0';
}

uint64_t voodoo_emdawn_create_shader_wgsl(
    VoodooEmdawnCtx* ctx,
    const char* wgsl_ptr,
    uint32_t wgsl_len,
    char* error_buffer,
    uint32_t error_buffer_capacity
) {
    if (error_buffer && error_buffer_capacity > 0) error_buffer[0] = '\0';
    if (ctx->use_webgl2) {
        // In WebGL2 mode, Rust compiles WGSL -> GLSL ES 3.00 per pipeline via naga.
        return ctx->next_id++;
    }

    wgpuDevicePushErrorScope(ctx->device, WGPUErrorFilter_Validation);
    WGPUShaderSourceWGSL wgsl_src = {};
    wgsl_src.chain.sType = WGPUSType_ShaderSourceWGSL;
    wgsl_src.code = { wgsl_ptr, wgsl_len };
    WGPUShaderModuleDescriptor desc = {};
    desc.nextInChain = &wgsl_src.chain;
    WGPUShaderModule shader = wgpuDeviceCreateShaderModule(ctx->device, &desc);

    std::string validation_error;
    const bool validation_failed = pop_validation_error_scope(ctx->device, &validation_error);
    if (validation_failed || !shader) {
        std::string diagnostic;
        if (shader) {
            diagnostic = get_shader_compilation_messages(shader);
            wgpuShaderModuleRelease(shader);
        }
        if (!validation_error.empty()) {
            if (!diagnostic.empty()) diagnostic += "\n";
            diagnostic += "WebGPU validation: " + validation_error;
        }
        if (diagnostic.empty()) {
            diagnostic = "WebGPU rejected the WGSL shader module without a compilation message";
        }
        write_shader_error(error_buffer, error_buffer_capacity, diagnostic);
        return 0;
    }

    uint64_t id = ctx->next_id++;
    ctx->shaders[id] = shader;
    return id;
}

uint64_t voodoo_emdawn_create_bgl(VoodooEmdawnCtx* ctx, const uint32_t* packed_entries, uint32_t count) {
    if (ctx->use_webgl2) {
        return ctx->gl2.next_id++;
    }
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

uint64_t voodoo_emdawn_create_bg(VoodooEmdawnCtx* ctx, uint64_t bgl_id, const uint64_t* packed_entries, uint32_t count) {
    if (ctx->use_webgl2) {
        Gl2BindGroup bg;
        for (uint32_t i = 0; i < count; ++i) {
            const uint64_t* e = packed_entries + i * 5;
            Gl2BgEntry ge;
            ge.binding = static_cast<uint32_t>(e[0]);
            ge.kind = static_cast<uint32_t>(e[1]);
            ge.handle = e[2];
            ge.offset = e[3];
            ge.size = e[4];
            bg.entries.push_back(ge);
        }
        uint64_t id = ctx->gl2.next_id++;
        ctx->gl2.bgs[id] = std::move(bg);
        return id;
    }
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

void voodoo_emdawn_destroy_bg(VoodooEmdawnCtx* ctx, uint64_t bg_id) {
    if (ctx->use_webgl2) {
        ctx->gl2.bgs.erase(bg_id);
        return;
    }
    auto it = ctx->bgs.find(bg_id);
    if (it != ctx->bgs.end()) { wgpuBindGroupRelease(it->second); ctx->bgs.erase(it); }
}

uint64_t voodoo_emdawn_create_compute_pipeline(VoodooEmdawnCtx* ctx, const uint64_t* bgl_ids, uint32_t bgl_count, uint64_t shader_id, const char* entry_ptr, uint32_t entry_len, char* error_buffer, uint32_t error_buffer_capacity) {
    if (error_buffer && error_buffer_capacity > 0) error_buffer[0] = '\0';
    if (ctx->use_webgl2) { write_shader_error(error_buffer, error_buffer_capacity, "Compute pipelines are unavailable on WebGL2"); return 0; }
    const auto shader_it = ctx->shaders.find(shader_id);
    if (shader_id == 0 || shader_it == ctx->shaders.end() || !shader_it->second) {
        write_shader_error(error_buffer, error_buffer_capacity, "Compute pipeline references an invalid shader ID"); return 0;
    }

    std::vector<WGPUBindGroupLayout> bgls(bgl_count);
    for (uint32_t i = 0; i < bgl_count; ++i) {
        const auto layout_it = ctx->bgls.find(bgl_ids[i]);
        if (layout_it == ctx->bgls.end() || !layout_it->second) {
            write_shader_error(error_buffer, error_buffer_capacity, "Compute pipeline references an invalid bind-group layout ID"); return 0;
        }
        bgls[i] = layout_it->second;
    }

    // Pipeline validation is asynchronous in WebGPU. Capture it here so the
    // renderer can safely fall back to the standard culling pipeline.
    wgpuDevicePushErrorScope(ctx->device, WGPUErrorFilter_Validation);
    WGPUPipelineLayoutDescriptor pld = {};
    pld.bindGroupLayoutCount = bgl_count;
    pld.bindGroupLayouts = bgls.data();
    WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx->device, &pld);
    if (!pl) {
        std::string validation_error;
        pop_validation_error_scope(ctx->device, &validation_error);
        write_shader_error(error_buffer, error_buffer_capacity, validation_error.empty() ? "WebGPU rejected the compute pipeline layout" : validation_error);
        return 0;
    }

    WGPUComputePipelineDescriptor desc = {};
    desc.layout = pl;
    desc.compute.module = shader_it->second;
    desc.compute.entryPoint = { entry_ptr, entry_len };
    WGPUComputePipeline pipeline = wgpuDeviceCreateComputePipeline(ctx->device, &desc);

    std::string validation_error;
    const bool validation_failed = pop_validation_error_scope(ctx->device, &validation_error);
    if (validation_failed || !pipeline) {
        if (pipeline) wgpuComputePipelineRelease(pipeline);
        wgpuPipelineLayoutRelease(pl);
        write_shader_error(error_buffer, error_buffer_capacity, validation_error.empty() ? "WebGPU rejected the compute pipeline" : validation_error);
        return 0;
    }

    uint64_t id = ctx->next_id++;
    ctx->cpipes[id] = pipeline;
    wgpuPipelineLayoutRelease(pl);
    return id;
}

uint64_t voodoo_emdawn_create_render_pipeline_glsl(
    VoodooEmdawnCtx* ctx,
    const char* vs_glsl,
    const char* fs_glsl,
    const char* const* ubo_names,
    const uint32_t* ubo_bindings,
    uint32_t ubo_count,
    const char* const* sampler_names,
    const uint32_t* sampler_bindings,
    uint32_t sampler_count,
    const uint32_t* vertex_desc,
    uint32_t vertex_desc_len,
    const uint32_t* color_targets,
    uint32_t color_target_count,
    int32_t depth_format,
    bool depth_write,
    uint32_t depth_compare,
    uint32_t cull_mode
) {
    return ctx->gl2.create_render_pipeline_glsl(
        vs_glsl, fs_glsl,
        ubo_names, ubo_bindings, ubo_count,
        sampler_names, sampler_bindings, sampler_count,
        vertex_desc, vertex_desc_len,
        color_targets, color_target_count,
        depth_format, depth_write, depth_compare, cull_mode
    );
}

uint64_t voodoo_emdawn_create_render_pipeline(
    VoodooEmdawnCtx* ctx,
    const char* label,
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
    uint32_t cull_mode,
    char* error_buffer,
    uint32_t error_buffer_capacity
) {
    if (error_buffer && error_buffer_capacity > 0) error_buffer[0] = '\0';
    if (ctx->use_webgl2) { write_shader_error(error_buffer, error_buffer_capacity, "WGSL render pipelines are unavailable on WebGL2"); return 0; }
    // Never use unordered_map::operator[] for GPU resources: an unknown ID
    // would silently insert a null handle and produce an invalid JS descriptor.
    const auto vs_it = ctx->shaders.find(vs_id);
    if (vs_id == 0 || vs_it == ctx->shaders.end() || !vs_it->second) {
        write_shader_error(error_buffer, error_buffer_capacity, "Render pipeline references an invalid vertex shader ID"); return 0;
    }
    auto fs_it = ctx->shaders.end();
    if (fs_id != 0) {
        fs_it = ctx->shaders.find(fs_id);
        if (fs_it == ctx->shaders.end() || !fs_it->second || fs_entry == nullptr) {
            write_shader_error(error_buffer, error_buffer_capacity, "Render pipeline references an invalid fragment shader ID or entry point"); return 0;
        }
    }

    std::vector<WGPUBindGroupLayout> bgls(bgl_count);
    for (uint32_t i = 0; i < bgl_count; ++i) {
        const auto layout_it = ctx->bgls.find(bgl_ids[i]);
        if (layout_it == ctx->bgls.end() || !layout_it->second) {
            write_shader_error(error_buffer, error_buffer_capacity, "Render pipeline references an invalid bind-group layout ID"); return 0;
        }
        bgls[i] = layout_it->second;
    }
    // Capture both layout and pipeline validation so a bad shader/pipeline
    // returns a null native ID instead of leaking an invalid object to Rust.
    wgpuDevicePushErrorScope(ctx->device, WGPUErrorFilter_Validation);
    WGPUPipelineLayoutDescriptor pld = {};
    pld.label = { label, std::strlen(label) };
    pld.bindGroupLayoutCount = bgl_count;
    pld.bindGroupLayouts = bgls.data();
    WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx->device, &pld);
    if (!pl) {
        std::string validation_error;
        pop_validation_error_scope(ctx->device, &validation_error);
        write_shader_error(error_buffer, error_buffer_capacity, validation_error.empty() ? "WebGPU rejected the render pipeline layout" : validation_error);
        return 0;
    }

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
    std::vector<WGPUBlendState> blend_states(color_target_count);
    for (uint32_t i = 0; i < color_target_count; ++i) {
        targets[i] = {};
        targets[i].format = map_tex_fmt(color_targets[i * 2]);
        targets[i].writeMask = WGPUColorWriteMask_All;
        uint32_t blend_mode = color_targets[i * 2 + 1];
        if (blend_mode == 1) {
            // Alpha
            blend_states[i].color = { WGPUBlendOperation_Add, WGPUBlendFactor_SrcAlpha, WGPUBlendFactor_OneMinusSrcAlpha };
            blend_states[i].alpha = { WGPUBlendOperation_Add, WGPUBlendFactor_One, WGPUBlendFactor_OneMinusSrcAlpha };
            targets[i].blend = &blend_states[i];
        } else if (blend_mode == 2) {
            // Additive
            blend_states[i].color = { WGPUBlendOperation_Add, WGPUBlendFactor_One, WGPUBlendFactor_One };
            blend_states[i].alpha = { WGPUBlendOperation_Add, WGPUBlendFactor_One, WGPUBlendFactor_One };
            targets[i].blend = &blend_states[i];
        } else if (blend_mode == 3) {
            // PremultipliedAlpha
            blend_states[i].color = { WGPUBlendOperation_Add, WGPUBlendFactor_One, WGPUBlendFactor_OneMinusSrcAlpha };
            blend_states[i].alpha = { WGPUBlendOperation_Add, WGPUBlendFactor_One, WGPUBlendFactor_OneMinusSrcAlpha };
            targets[i].blend = &blend_states[i];
        }
    }

    WGPURenderPipelineDescriptor desc = {};
    desc.label = { label, std::strlen(label) };
    desc.layout = pl;
    desc.vertex.module = vs_it->second;
    desc.vertex.entryPoint = { vs_entry, std::strlen(vs_entry) };
    desc.vertex.bufferCount = vbls.size();
    desc.vertex.buffers = vbls.data();

    WGPUFragmentState frag = {};
    if (fs_id != 0 && fs_entry != nullptr) {
        frag.module = fs_it->second;
        frag.entryPoint = { fs_entry, std::strlen(fs_entry) };
        frag.targetCount = targets.size();
        frag.targets = targets.data();
        desc.fragment = &frag;
    }

    desc.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    desc.primitive.frontFace = WGPUFrontFace_CCW;
    desc.primitive.cullMode = cull_mode == 1 ? WGPUCullMode_Front : (cull_mode == 2 ? WGPUCullMode_Back : WGPUCullMode_None);
    // Zero-initialized C descriptors default count to 0, which is invalid in WebGPU.
    // Voodoo currently uses single-sample render targets; MSAA can be added explicitly later.
    desc.multisample.count = 1;
    desc.multisample.mask = 0xFFFFFFFFu;
    desc.multisample.alphaToCoverageEnabled = false;

    WGPUDepthStencilState ds = {};
    if (depth_format >= 0) {
        ds.format = map_tex_fmt(static_cast<uint32_t>(depth_format));
        ds.depthWriteEnabled = depth_write ? WGPUOptionalBool_True : WGPUOptionalBool_False;
        ds.depthCompare = map_cmp(depth_compare);
        desc.depthStencil = &ds;
    }

    WGPURenderPipeline pipeline = wgpuDeviceCreateRenderPipeline(ctx->device, &desc);
    std::string validation_error;
    const bool validation_failed = pop_validation_error_scope(ctx->device, &validation_error);
    if (validation_failed || !pipeline) {
        if (pipeline) wgpuRenderPipelineRelease(pipeline);
        wgpuPipelineLayoutRelease(pl);
        write_shader_error(error_buffer, error_buffer_capacity, validation_error.empty() ? "WebGPU rejected the render pipeline" : validation_error);
        return 0;
    }

    uint64_t id = ctx->next_id++;
    ctx->rpipes[id] = pipeline;
    wgpuPipelineLayoutRelease(pl);
    return id;
}

uint64_t voodoo_emdawn_acquire_surface_view(VoodooEmdawnCtx* ctx) {
    if (ctx->use_webgl2) {
        return ctx->gl2.next_id++;
    }
    WGPUSurfaceTexture st = {};
    wgpuSurfaceGetCurrentTexture(ctx->surface, &st);
    if (!st.texture) {
        return 0;
    }
    uint64_t id = ctx->next_id++;
    ctx->views[id] = wgpuTextureCreateView(st.texture, nullptr);
    wgpuTextureRelease(st.texture);
    return id;
}

uint64_t voodoo_emdawn_begin_encoder(VoodooEmdawnCtx* ctx) {
    if (ctx->use_webgl2) {
        return ctx->gl2.next_id++;
    }
    uint64_t id = ctx->next_id++;
    ctx->encoders[id] = wgpuDeviceCreateCommandEncoder(ctx->device, nullptr);
    return id;
}

void voodoo_emdawn_clear_buffer(VoodooEmdawnCtx* ctx, uint64_t enc_id, uint64_t buf_id, uint64_t offset, uint64_t size) {
    if (ctx->use_webgl2) return;
    wgpuCommandEncoderClearBuffer(ctx->encoders[enc_id], ctx->buffers[buf_id], offset, size == 0 ? WGPU_WHOLE_SIZE : size);
}

void voodoo_emdawn_copy_buffer(VoodooEmdawnCtx* ctx, uint64_t enc_id, uint64_t src, uint64_t src_off, uint64_t dst, uint64_t dst_off, uint64_t size) {
    if (ctx->use_webgl2) return;
    wgpuCommandEncoderCopyBufferToBuffer(ctx->encoders[enc_id], ctx->buffers[src], src_off, ctx->buffers[dst], dst_off, size);
}

uint64_t voodoo_emdawn_begin_render_pass(VoodooEmdawnCtx* ctx, uint64_t enc_id, const uint64_t* color_views, const float* clear_rgba, const uint32_t* load_store_flags, uint32_t color_count, uint64_t depth_view, float depth_clear, uint32_t depth_flags) {
    if (ctx->use_webgl2) {
        return ctx->gl2.begin_render_pass(clear_rgba, load_store_flags, color_count, depth_clear, depth_flags);
    }
    std::vector<WGPURenderPassColorAttachment> catts(color_count);
    for (uint32_t i = 0; i < color_count; ++i) {
        catts[i] = {};
        // Zero-initialization makes depthSlice == 0, which WebGPU interprets
        // as a 3D texture slice. These attachments are ordinary 2D views.
        catts[i].depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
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

void voodoo_emdawn_rp_set_pipeline(VoodooEmdawnCtx* ctx, uint64_t rp_id, uint64_t pipe_id) {
    if (ctx->use_webgl2) { ctx->gl2.rp_set_pipeline(rp_id, pipe_id); return; }
    const auto pass_it = ctx->rpasses.find(rp_id);
    const auto pipeline_it = ctx->rpipes.find(pipe_id);
    if (pass_it == ctx->rpasses.end() || !pass_it->second
        || pipeline_it == ctx->rpipes.end() || !pipeline_it->second) {
        ctx->render_pass_pipeline_bound.erase(rp_id);
        return;
    }
    wgpuRenderPassEncoderSetPipeline(pass_it->second, pipeline_it->second);
    ctx->render_pass_pipeline_bound.insert(rp_id);
    ctx->render_pass_missing_pipeline_warned.erase(rp_id);
}
void voodoo_emdawn_rp_set_bg(VoodooEmdawnCtx* ctx, uint64_t rp_id, uint32_t slot, uint64_t bg_id) {
    if (ctx->use_webgl2) { ctx->gl2.rp_set_bg(rp_id, slot, bg_id); return; }
    wgpuRenderPassEncoderSetBindGroup(ctx->rpasses[rp_id], slot, ctx->bgs[bg_id], 0, nullptr);
}
void voodoo_emdawn_rp_set_vb(VoodooEmdawnCtx* ctx, uint64_t rp_id, uint32_t slot, uint64_t buf_id, uint64_t offset) {
    if (ctx->use_webgl2) {
        if (slot == 0) {
            auto& p = ctx->gl2.rpasses[rp_id];
            p.bound_vb = buf_id;
            p.vb_offset = offset;
            p.vb_dirty = true;
        }
        return;
    }
    wgpuRenderPassEncoderSetVertexBuffer(ctx->rpasses[rp_id], slot, ctx->buffers[buf_id], offset, WGPU_WHOLE_SIZE);
}
void voodoo_emdawn_rp_set_ib_u32(VoodooEmdawnCtx* ctx, uint64_t rp_id, uint64_t buf_id, uint64_t offset) {
    if (ctx->use_webgl2) {
        auto& p = ctx->gl2.rpasses[rp_id];
        p.bound_ib = buf_id;
        p.ib_offset = offset;
        return;
    }
    wgpuRenderPassEncoderSetIndexBuffer(ctx->rpasses[rp_id], ctx->buffers[buf_id], WGPUIndexFormat_Uint32, offset, WGPU_WHOLE_SIZE);
}
void voodoo_emdawn_rp_draw(VoodooEmdawnCtx* ctx, uint64_t rp_id, uint32_t verts, uint32_t insts, uint32_t first_v, uint32_t first_i) {
    if (ctx->use_webgl2) { ctx->gl2.rp_draw(rp_id, verts, insts, first_v, first_i); return; }
    wgpuRenderPassEncoderDraw(ctx->rpasses[rp_id], verts, insts, first_v, first_i);
}
void voodoo_emdawn_rp_draw_indexed(VoodooEmdawnCtx* ctx, uint64_t rp_id, uint32_t indices, uint32_t insts, uint32_t first_idx, int32_t base_v, uint32_t first_i) {
    if (ctx->use_webgl2) { ctx->gl2.rp_draw_indexed(rp_id, indices, insts, first_idx, base_v, first_i); return; }
    wgpuRenderPassEncoderDrawIndexed(ctx->rpasses[rp_id], indices, insts, first_idx, base_v, first_i);
}
void voodoo_emdawn_rp_draw_indexed_indirect(VoodooEmdawnCtx* ctx, uint64_t rp_id, uint64_t buf_id, uint64_t offset) {
    if (ctx->use_webgl2) return;
    const auto pass_it = ctx->rpasses.find(rp_id);
    const auto buffer_it = ctx->buffers.find(buf_id);
    if (pass_it == ctx->rpasses.end() || !pass_it->second || buffer_it == ctx->buffers.end() || !buffer_it->second) return;
    if (ctx->render_pass_pipeline_bound.find(rp_id) == ctx->render_pass_pipeline_bound.end()) {
        if (ctx->render_pass_missing_pipeline_warned.insert(rp_id).second) {
            EM_ASM({ console.warn("[Voodoo RHI] Skipping indexed-indirect draw: no valid render pipeline is bound."); });
        }
        return;
    }
    wgpuRenderPassEncoderDrawIndexedIndirect(pass_it->second, buffer_it->second, offset);
}
void voodoo_emdawn_rp_end(VoodooEmdawnCtx* ctx, uint64_t rp_id) {
    if (ctx->use_webgl2) {
        glBindVertexArray(0);
        ctx->gl2.rpasses.erase(rp_id);
        return;
    }
    wgpuRenderPassEncoderEnd(ctx->rpasses[rp_id]);
    wgpuRenderPassEncoderRelease(ctx->rpasses[rp_id]);
    ctx->rpasses.erase(rp_id);
    ctx->render_pass_pipeline_bound.erase(rp_id);
    ctx->render_pass_missing_pipeline_warned.erase(rp_id);
}

uint64_t voodoo_emdawn_begin_compute_pass(VoodooEmdawnCtx* ctx, uint64_t enc_id) {
    if (ctx->use_webgl2) return 0;
    uint64_t id = ctx->next_id++;
    ctx->cpasses[id] = wgpuCommandEncoderBeginComputePass(ctx->encoders[enc_id], nullptr);
    return id;
}
void voodoo_emdawn_cp_set_pipeline(VoodooEmdawnCtx* ctx, uint64_t cp_id, uint64_t pipe_id) {
    if (ctx->use_webgl2) return;
    const auto pass_it = ctx->cpasses.find(cp_id);
    const auto pipeline_it = ctx->cpipes.find(pipe_id);
    if (pass_it == ctx->cpasses.end() || !pass_it->second
        || pipeline_it == ctx->cpipes.end() || !pipeline_it->second) {
        return;
    }
    wgpuComputePassEncoderSetPipeline(pass_it->second, pipeline_it->second);
}
void voodoo_emdawn_cp_set_bg(VoodooEmdawnCtx* ctx, uint64_t cp_id, uint32_t slot, uint64_t bg_id) {
    if (ctx->use_webgl2) return;
    wgpuComputePassEncoderSetBindGroup(ctx->cpasses[cp_id], slot, ctx->bgs[bg_id], 0, nullptr);
}
void voodoo_emdawn_cp_dispatch(VoodooEmdawnCtx* ctx, uint64_t cp_id, uint32_t x, uint32_t y, uint32_t z) {
    if (ctx->use_webgl2) return;
    wgpuComputePassEncoderDispatchWorkgroups(ctx->cpasses[cp_id], x, y, z);
}
void voodoo_emdawn_cp_end(VoodooEmdawnCtx* ctx, uint64_t cp_id) {
    if (ctx->use_webgl2) return;
    wgpuComputePassEncoderEnd(ctx->cpasses[cp_id]);
    wgpuComputePassEncoderRelease(ctx->cpasses[cp_id]);
    ctx->cpasses.erase(cp_id);
}

void voodoo_emdawn_submit_and_present(VoodooEmdawnCtx* ctx, uint64_t enc_id, uint64_t surface_view_id) {
    if (ctx->use_webgl2) {
        glFlush();
        return;
    }
    WGPUCommandBuffer cmd = wgpuCommandEncoderFinish(ctx->encoders[enc_id], nullptr);
    wgpuCommandEncoderRelease(ctx->encoders[enc_id]);
    ctx->encoders.erase(enc_id);
    wgpuQueueSubmit(ctx->queue, 1, &cmd);
    wgpuCommandBufferRelease(cmd);
    voodoo_emdawn_destroy_view(ctx, surface_view_id);
}
#endif
