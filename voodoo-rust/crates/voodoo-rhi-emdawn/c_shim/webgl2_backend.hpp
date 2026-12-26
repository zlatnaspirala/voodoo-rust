#pragma once
#ifdef __EMSCRIPTEN__
#include <emscripten/emscripten.h>
#include <emscripten/html5.h>
#include <GLES3/gl3.h>
#include <unordered_map>
#include <vector>
#include <string>
#include <cstdint>
#include <cstring>

struct Gl2Buffer {
    GLuint id = 0;
    uint32_t usage_bits = 0;
    uint64_t size = 0;
};

struct Gl2Texture {
    GLuint id = 0;
    uint32_t width = 1;
    uint32_t height = 1;
    uint32_t fmt = 0;
};

struct Gl2View {
    uint64_t tex_id = 0;
};

struct Gl2Sampler {
    GLuint id = 0;
};

struct Gl2BgEntry {
    uint32_t binding = 0;
    uint32_t kind = 0; // 0 = buffer, 1 = texture_view, 2 = sampler
    uint64_t handle = 0;
    uint64_t offset = 0;
    uint64_t size = 0;
};

struct Gl2BindGroup {
    std::vector<Gl2BgEntry> entries;
};

struct Gl2VertexAttr {
    uint32_t location = 0;
    uint32_t offset = 0;
    uint32_t format = 0; // 0=f32x2, 1=f32x3, 2=f32x4, 3=u32
};

struct Gl2RenderPipeline {
    GLuint program = 0;
    GLuint vao = 0;
    uint32_t vb_stride = 0;
    std::vector<Gl2VertexAttr> attrs;
    uint32_t blend_mode = 0; // 0=Opaque, 1=Alpha, 2=Additive
    bool depth_test = false;
    bool depth_write = false;
    uint32_t depth_compare = 0;
    uint32_t cull_mode = 0;
};

struct Gl2PendingPass {
    bool is_surface = false;
    uint32_t clear_flags = 0;
    float clear_rgba[4] = { 0.04f, 0.06f, 0.10f, 1.0f };
    float depth_clear = 1.0f;
    uint32_t depth_flags = 0;

    uint64_t active_pipe = 0;
    uint64_t bound_vb = 0;
    uint64_t vb_offset = 0;
    uint64_t bound_ib = 0;
    uint64_t ib_offset = 0;
    int32_t applied_base_vertex = 0x7fffffff;
    bool vb_dirty = true;
};

struct Gl2State {
    EMSCRIPTEN_WEBGL_CONTEXT_HANDLE gl_ctx = 0;
    uint32_t width = 1280;
    uint32_t height = 720;
    uint64_t next_id = 1;

    std::unordered_map<uint64_t, Gl2Buffer> buffers;
    std::unordered_map<uint64_t, Gl2Texture> textures;
    std::unordered_map<uint64_t, Gl2View> views;
    std::unordered_map<uint64_t, Gl2Sampler> samplers;
    std::unordered_map<uint64_t, Gl2BindGroup> bgs;
    std::unordered_map<uint64_t, Gl2RenderPipeline> rpipes;
    std::unordered_map<uint64_t, Gl2PendingPass> rpasses;

    bool init(const char* canvas_selector, uint32_t w, uint32_t h) {
        width = w > 0 ? w : 1280;
        height = h > 0 ? h : 720;
        EmscriptenWebGLContextAttributes attrs;
        emscripten_webgl_init_context_attributes(&attrs);
        attrs.majorVersion = 2;
        attrs.minorVersion = 0;
        attrs.alpha = EM_FALSE;
        attrs.depth = EM_TRUE;
        attrs.stencil = EM_FALSE;
        attrs.antialias = EM_TRUE;
        attrs.powerPreference = EM_WEBGL_POWER_PREFERENCE_HIGH_PERFORMANCE;
        gl_ctx = emscripten_webgl_create_context(canvas_selector, &attrs);
        if (gl_ctx <= 0) {
            return false;
        }
        emscripten_webgl_make_context_current(gl_ctx);
        emscripten_set_canvas_element_size(canvas_selector, static_cast<int>(width), static_cast<int>(height));
        glViewport(0, 0, static_cast<GLsizei>(width), static_cast<GLsizei>(height));
        return true;
    }

    void destroy() {
        for (auto& kv : rpipes) {
            if (kv.second.vao) glDeleteVertexArrays(1, &kv.second.vao);
            if (kv.second.program) glDeleteProgram(kv.second.program);
        }
        for (auto& kv : buffers) glDeleteBuffers(1, &kv.second.id);
        for (auto& kv : textures) glDeleteTextures(1, &kv.second.id);
        for (auto& kv : samplers) glDeleteSamplers(1, &kv.second.id);
        if (gl_ctx > 0) {
            emscripten_webgl_destroy_context(gl_ctx);
            gl_ctx = 0;
        }
    }

    static GLenum target_for_usage(uint32_t usage_bits) {
        if (usage_bits & 4) return GL_UNIFORM_BUFFER;
        if (usage_bits & 2) return GL_ELEMENT_ARRAY_BUFFER;
        return GL_ARRAY_BUFFER;
    }

    uint64_t create_buffer(uint64_t size, uint32_t usage_bits, const void* init_data, uint64_t init_len) {
        emscripten_webgl_make_context_current(gl_ctx);
        GLuint buf = 0;
        glGenBuffers(1, &buf);
        GLenum target = target_for_usage(usage_bits);
        glBindBuffer(target, buf);
        uint64_t alloc_size = size < 16 ? 16 : size;
        if (init_data && init_len > 0) {
            if (init_len >= alloc_size) {
                glBufferData(target, static_cast<GLsizeiptr>(init_len), init_data, GL_DYNAMIC_DRAW);
            } else {
                glBufferData(target, static_cast<GLsizeiptr>(alloc_size), nullptr, GL_DYNAMIC_DRAW);
                glBufferSubData(target, 0, static_cast<GLsizeiptr>(init_len), init_data);
            }
        } else {
            glBufferData(target, static_cast<GLsizeiptr>(alloc_size), nullptr, GL_DYNAMIC_DRAW);
        }
        glBindBuffer(target, 0);
        uint64_t id = next_id++;
        buffers[id] = { buf, usage_bits, alloc_size };
        return id;
    }

    void write_buffer(uint64_t buf_id, uint64_t offset, const void* data, uint64_t len) {
        auto it = buffers.find(buf_id);
        if (it == buffers.end() || len == 0 || !data) return;
        emscripten_webgl_make_context_current(gl_ctx);
        GLenum target = target_for_usage(it->second.usage_bits);
        glBindBuffer(target, it->second.id);
        glBufferSubData(target, static_cast<GLintptr>(offset), static_cast<GLsizeiptr>(len), data);
        glBindBuffer(target, 0);
    }

    void destroy_buffer(uint64_t buf_id) {
        auto it = buffers.find(buf_id);
        if (it != buffers.end()) {
            glDeleteBuffers(1, &it->second.id);
            buffers.erase(it);
        }
    }

    uint64_t create_texture(uint32_t w, uint32_t h, uint32_t fmt) {
        emscripten_webgl_make_context_current(gl_ctx);
        GLuint tex = 0;
        glGenTextures(1, &tex);
        glBindTexture(GL_TEXTURE_2D, tex);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        GLint internal_fmt = (fmt == 7) ? GL_DEPTH_COMPONENT24 : GL_RGBA8;
        GLenum format = (fmt == 7) ? GL_DEPTH_COMPONENT : GL_RGBA;
        GLenum type = (fmt == 7) ? GL_UNSIGNED_INT : GL_UNSIGNED_BYTE;
        glTexImage2D(GL_TEXTURE_2D, 0, internal_fmt, static_cast<GLsizei>(w), static_cast<GLsizei>(h), 0, format, type, nullptr);
        glBindTexture(GL_TEXTURE_2D, 0);
        uint64_t id = next_id++;
        textures[id] = { tex, w, h, fmt };
        return id;
    }

    void write_texture_2d(uint64_t tex_id, uint32_t mip, uint32_t w, uint32_t h, const void* data) {
        auto it = textures.find(tex_id);
        if (it == textures.end() || !data) return;
        emscripten_webgl_make_context_current(gl_ctx);
        glBindTexture(GL_TEXTURE_2D, it->second.id);
        glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
        glTexSubImage2D(GL_TEXTURE_2D, static_cast<GLint>(mip), 0, 0, static_cast<GLsizei>(w), static_cast<GLsizei>(h), GL_RGBA, GL_UNSIGNED_BYTE, data);
        glBindTexture(GL_TEXTURE_2D, 0);
    }

    void write_texture_region_2d(uint64_t tex_id, uint32_t x, uint32_t y, uint32_t w, uint32_t h, const void* data) {
        auto it = textures.find(tex_id);
        if (it == textures.end() || !data || w == 0 || h == 0) return;
        emscripten_webgl_make_context_current(gl_ctx);
        glBindTexture(GL_TEXTURE_2D, it->second.id);
        glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
        glTexSubImage2D(GL_TEXTURE_2D, 0, static_cast<GLint>(x), static_cast<GLint>(y),
            static_cast<GLsizei>(w), static_cast<GLsizei>(h), GL_RGBA, GL_UNSIGNED_BYTE, data);
        glBindTexture(GL_TEXTURE_2D, 0);
    }

    uint64_t create_view(uint64_t tex_id) {
        uint64_t id = next_id++;
        views[id] = { tex_id };
        return id;
    }

    uint64_t create_sampler(uint32_t mag, uint32_t min, uint32_t addr) {
        emscripten_webgl_make_context_current(gl_ctx);
        GLuint samp = 0;
        glGenSamplers(1, &samp);
        glSamplerParameteri(samp, GL_TEXTURE_MAG_FILTER, mag ? GL_LINEAR : GL_NEAREST);
        glSamplerParameteri(samp, GL_TEXTURE_MIN_FILTER, min ? GL_LINEAR : GL_NEAREST);
        GLint wrap = addr ? GL_REPEAT : GL_CLAMP_TO_EDGE;
        glSamplerParameteri(samp, GL_TEXTURE_WRAP_S, wrap);
        glSamplerParameteri(samp, GL_TEXTURE_WRAP_T, wrap);
        uint64_t id = next_id++;
        samplers[id] = { samp };
        return id;
    }

    static GLuint compile_shader(GLenum stage, const char* src) {
        GLuint s = glCreateShader(stage);
        glShaderSource(s, 1, &src, nullptr);
        glCompileShader(s);
        GLint ok = 0;
        glGetShaderiv(s, GL_COMPILE_STATUS, &ok);
        if (!ok) {
            char logbuf[1024];
            glGetShaderInfoLog(s, sizeof(logbuf), nullptr, logbuf);
            EM_ASM({ console.error("WebGL2 shader compile error:", UTF8ToString($0)); }, logbuf);
        }
        return s;
    }

    uint64_t create_render_pipeline_glsl(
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
        emscripten_webgl_make_context_current(gl_ctx);
        GLuint vs = compile_shader(GL_VERTEX_SHADER, vs_glsl);
        GLuint fs = compile_shader(GL_FRAGMENT_SHADER, fs_glsl);
        GLuint prog = glCreateProgram();
        glAttachShader(prog, vs);
        glAttachShader(prog, fs);
        glLinkProgram(prog);
        GLint ok = 0;
        glGetProgramiv(prog, GL_LINK_STATUS, &ok);
        if (!ok) {
            char logbuf[1024];
            glGetProgramInfoLog(prog, sizeof(logbuf), nullptr, logbuf);
            EM_ASM({ console.error("WebGL2 program link error:", UTF8ToString($0)); }, logbuf);
        }
        glDeleteShader(vs);
        glDeleteShader(fs);

        glUseProgram(prog);
        for (uint32_t i = 0; i < ubo_count; ++i) {
            GLuint block_idx = glGetUniformBlockIndex(prog, ubo_names[i]);
            if (block_idx != GL_INVALID_INDEX) {
                glUniformBlockBinding(prog, block_idx, ubo_bindings[i]);
            }
        }
        for (uint32_t i = 0; i < sampler_count; ++i) {
            GLint loc = glGetUniformLocation(prog, sampler_names[i]);
            if (loc >= 0) {
                glUniform1i(loc, static_cast<GLint>(sampler_bindings[i]));
            }
        }
        glUseProgram(0);

        Gl2RenderPipeline pipe;
        pipe.program = prog;
        glGenVertexArrays(1, &pipe.vao);
        if (vertex_desc_len >= 2) {
            pipe.vb_stride = vertex_desc[0];
            uint32_t attr_count = vertex_desc[1];
            uint32_t cur = 2;
            for (uint32_t a = 0; a < attr_count && cur + 2 < vertex_desc_len; ++a) {
                Gl2VertexAttr va;
                va.location = vertex_desc[cur++];
                va.offset = vertex_desc[cur++];
                va.format = vertex_desc[cur++];
                pipe.attrs.push_back(va);
            }
        }
        pipe.blend_mode = color_target_count > 0 ? color_targets[1] : 0;
        pipe.depth_test = depth_format >= 0;
        pipe.depth_write = depth_write;
        pipe.depth_compare = depth_compare;
        pipe.cull_mode = cull_mode;

        uint64_t id = next_id++;
        rpipes[id] = std::move(pipe);
        return id;
    }

    uint64_t begin_render_pass(const float* clear_rgba, const uint32_t* load_store_flags, uint32_t color_count, float depth_clear, uint32_t depth_flags) {
        emscripten_webgl_make_context_current(gl_ctx);
        Gl2PendingPass p;
        p.is_surface = true;
        if (color_count > 0) {
            p.clear_flags = load_store_flags[0];
            p.clear_rgba[0] = clear_rgba[0];
            p.clear_rgba[1] = clear_rgba[1];
            p.clear_rgba[2] = clear_rgba[2];
            p.clear_rgba[3] = clear_rgba[3];
        }
        p.depth_clear = depth_clear;
        p.depth_flags = depth_flags;

        glBindFramebuffer(GL_FRAMEBUFFER, 0);
        glViewport(0, 0, static_cast<GLsizei>(width), static_cast<GLsizei>(height));
        GLbitfield mask = 0;
        if (p.clear_flags & 1) {
            glClearColor(p.clear_rgba[0], p.clear_rgba[1], p.clear_rgba[2], p.clear_rgba[3]);
            mask |= GL_COLOR_BUFFER_BIT;
        }
        if (p.depth_flags & 1) {
            glDepthMask(GL_TRUE);
            glClearDepthf(p.depth_clear);
            mask |= GL_DEPTH_BUFFER_BIT;
        }
        if (mask != 0) glClear(mask);

        uint64_t id = next_id++;
        rpasses[id] = p;
        return id;
    }

    void rp_set_pipeline(uint64_t rp_id, uint64_t pipe_id) {
        auto it = rpasses.find(rp_id);
        auto pit = rpipes.find(pipe_id);
        if (it == rpasses.end() || pit == rpipes.end()) return;
        it->second.active_pipe = pipe_id;
        it->second.vb_dirty = true;
        const auto& pipe = pit->second;
        glUseProgram(pipe.program);
        glBindVertexArray(pipe.vao);

        if (pipe.blend_mode == 1) {
            glEnable(GL_BLEND);
            glBlendFuncSeparate(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
        } else if (pipe.blend_mode == 2) {
            glEnable(GL_BLEND);
            glBlendFunc(GL_ONE, GL_ONE);
        } else if (pipe.blend_mode == 3) {
            glEnable(GL_BLEND);
            glBlendFuncSeparate(GL_ONE, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
        } else {
            glDisable(GL_BLEND);
        }

        if (pipe.depth_test) {
            glEnable(GL_DEPTH_TEST);
            glDepthMask(pipe.depth_write ? GL_TRUE : GL_FALSE);
            GLenum cmp = pipe.depth_compare == 1 ? GL_LEQUAL : (pipe.depth_compare == 2 ? GL_GEQUAL : GL_LESS);
            glDepthFunc(cmp);
        } else {
            glDisable(GL_DEPTH_TEST);
            glDepthMask(GL_FALSE);
        }

        if (pipe.cull_mode == 0) {
            glDisable(GL_CULL_FACE);
        } else {
            glEnable(GL_CULL_FACE);
            glFrontFace(GL_CCW);
            glCullFace(pipe.cull_mode == 1 ? GL_FRONT : GL_BACK);
        }
    }

    void rp_set_bg(uint64_t rp_id, uint32_t /*slot*/, uint64_t bg_id) {
        auto bgit = bgs.find(bg_id);
        if (bgit == bgs.end()) return;
        for (const auto& e : bgit->second.entries) {
            if (e.kind == 0) {
                auto bit = buffers.find(e.handle);
                if (bit != buffers.end()) {
                    GLsizeiptr sz = e.size > 0 ? static_cast<GLsizeiptr>(e.size) : static_cast<GLsizeiptr>(bit->second.size - e.offset);
                    glBindBufferRange(GL_UNIFORM_BUFFER, e.binding, bit->second.id, static_cast<GLintptr>(e.offset), sz);
                }
            } else if (e.kind == 1) {
                auto vit = views.find(e.handle);
                if (vit != views.end()) {
                    auto tit = textures.find(vit->second.tex_id);
                    if (tit != textures.end()) {
                        glActiveTexture(GL_TEXTURE0 + e.binding);
                        glBindTexture(GL_TEXTURE_2D, tit->second.id);
                    }
                }
            } else if (e.kind == 2) {
                auto sit = samplers.find(e.handle);
                if (sit != samplers.end()) {
                    for (const auto& tex_e : bgit->second.entries) {
                        if (tex_e.kind == 1) {
                            glBindSampler(tex_e.binding, sit->second.id);
                        }
                    }
                }
            }
        }
    }

    void bind_vertex_layout(Gl2PendingPass& pass, int32_t base_vertex) {
        if (!pass.vb_dirty && pass.applied_base_vertex == base_vertex) return;
        auto pit = rpipes.find(pass.active_pipe);
        auto vbit = buffers.find(pass.bound_vb);
        if (pit == rpipes.end() || vbit == buffers.end()) return;
        const auto& pipe = pit->second;
        glBindBuffer(GL_ARRAY_BUFFER, vbit->second.id);
        uintptr_t base_ptr = static_cast<uintptr_t>(pass.vb_offset) + static_cast<uintptr_t>(base_vertex) * static_cast<uintptr_t>(pipe.vb_stride);
        for (const auto& a : pipe.attrs) {
            glEnableVertexAttribArray(a.location);
            const void* ptr = reinterpret_cast<const void*>(base_ptr + a.offset);
            GLsizei stride = static_cast<GLsizei>(pipe.vb_stride);
            if (a.format == 3) {
                glVertexAttribIPointer(a.location, 1, GL_UNSIGNED_INT, stride, ptr);
            } else {
                GLint comps = a.format == 0 ? 2 : (a.format == 1 ? 3 : 4);
                glVertexAttribPointer(a.location, comps, GL_FLOAT, GL_FALSE, stride, ptr);
            }
        }
        pass.applied_base_vertex = base_vertex;
        pass.vb_dirty = false;
    }

    void rp_draw(uint64_t rp_id, uint32_t verts, uint32_t insts, uint32_t first_v, uint32_t /*first_i*/) {
        auto it = rpasses.find(rp_id);
        if (it == rpasses.end()) return;
        bind_vertex_layout(it->second, 0);
        if (insts > 1) {
            glDrawArraysInstanced(GL_TRIANGLES, static_cast<GLint>(first_v), static_cast<GLsizei>(verts), static_cast<GLsizei>(insts));
        } else {
            glDrawArrays(GL_TRIANGLES, static_cast<GLint>(first_v), static_cast<GLsizei>(verts));
        }
    }

    void rp_draw_indexed(uint64_t rp_id, uint32_t indices, uint32_t insts, uint32_t first_idx, int32_t base_v, uint32_t /*first_i*/) {
        auto it = rpasses.find(rp_id);
        if (it == rpasses.end()) return;
        bind_vertex_layout(it->second, base_v);
        auto ibit = buffers.find(it->second.bound_ib);
        if (ibit == buffers.end()) return;
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibit->second.id);
        uintptr_t ib_off = static_cast<uintptr_t>(it->second.ib_offset) + static_cast<uintptr_t>(first_idx) * 4u;
        if (insts > 1) {
            glDrawElementsInstanced(GL_TRIANGLES, static_cast<GLsizei>(indices), GL_UNSIGNED_INT, reinterpret_cast<const void*>(ib_off), static_cast<GLsizei>(insts));
        } else {
            glDrawElements(GL_TRIANGLES, static_cast<GLsizei>(indices), GL_UNSIGNED_INT, reinterpret_cast<const void*>(ib_off));
        }
    }
};
#endif
