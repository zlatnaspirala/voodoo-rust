use crate::ffi::VoodooEmdawnCtx;
use voodoo_rhi::*;
use slotmap::SlotMap;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

#[derive(Default)]
struct EmdawnIds {
    buffers: SlotMap<BufferHandle, u64>,
    textures: SlotMap<TextureHandle, u64>,
    views: SlotMap<TextureViewHandle, u64>,
    samplers: SlotMap<SamplerHandle, u64>,
    shaders: SlotMap<ShaderHandle, u64>,
    bgls: SlotMap<BindGroupLayoutHandle, u64>,
    bgs: SlotMap<BindGroupHandle, u64>,
    rpipes: SlotMap<RenderPipelineHandle, u64>,
    cpipes: SlotMap<ComputePipelineHandle, u64>,
}

type SharedEmdawnIds = Arc<RwLock<EmdawnIds>>;

pub struct EmdawnRhiDevice {
    ctx: *mut VoodooEmdawnCtx,
    caps: DeviceCaps,
    width: u32,
    height: u32,
    is_webgl2: bool,
    wgsl_sources: HashMap<ShaderHandle, String>,
    ids: SharedEmdawnIds,
}

#[cfg(target_os = "emscripten")]
mod em_impl {
    use super::*;
    use crate::ffi::*;
    use std::ffi::{CStr, CString};

    fn map_fmt(f: TextureFormat) -> u32 {
        match f {
            TextureFormat::Bgra8UnormSrgb => 0,
            TextureFormat::Rgba8UnormSrgb => 1,
            TextureFormat::Bgra8Unorm => 8,
            TextureFormat::Rgba8Unorm => 2,
            TextureFormat::Rgba16Float => 3,
            TextureFormat::Rg16Float => 4,
            TextureFormat::Rg32Float => 5,
            TextureFormat::R32Float => 6,
            TextureFormat::Depth32Float => 7,
        }
    }

    fn map_dim(d: TextureDimension) -> u32 {
        match d {
            TextureDimension::D2 => 0,
            TextureDimension::D2Array => 1,
            TextureDimension::D3 => 2,
            TextureDimension::Cube => 3,
        }
    }

    fn map_cmp(c: CompareFunction) -> u32 {
        match c {
            CompareFunction::Less => 0,
            CompareFunction::LessEqual => 1,
            CompareFunction::GreaterEqual => 2,
        }
    }

    struct TranspiledGlsl {
        glsl: String,
        ubo_bindings: Vec<(String, u32)>,
        sampler_bindings: Vec<(String, u32)>,
    }

    fn transpile_wgsl_to_glsl_es300(
        wgsl: &str,
        entry_point: &str,
        stage: naga::ShaderStage,
    ) -> Result<TranspiledGlsl, String> {
        let module = naga::front::wgsl::parse_str(wgsl).map_err(|e| e.emit_to_string(wgsl))?;
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .map_err(|e| format!("naga validate: {e:?}"))?;

        let opts = naga::back::glsl::Options {
            version: naga::back::glsl::Version::Embedded {
                version: 300,
                is_webgl: true,
            },
            // Preserve WGSL's clip-space orientation in the WebGL2 fallback.
            // The previous coordinate-space adjustment flipped the entire UI vertically.
            writer_flags: naga::back::glsl::WriterFlags::empty(),
            ..Default::default()
        };
        let pipe_opts = naga::back::glsl::PipelineOptions {
            entry_point: entry_point.to_string(),
            shader_stage: stage,
            multiview: None,
        };

        let mut glsl = String::new();
        let mut writer = naga::back::glsl::Writer::new(
            &mut glsl,
            &module,
            &info,
            &opts,
            &pipe_opts,
            naga::proc::BoundsCheckPolicies::default(),
        )
        .map_err(|e| format!("glsl writer init: {e:?}"))?;
        let reflection = writer.write().map_err(|e| format!("glsl write: {e:?}"))?;

        let mut ubo_bindings = Vec::new();
        for (gv_handle, gl_name) in reflection.uniforms {
            if let Some(rb) = &module.global_variables[gv_handle].binding {
                ubo_bindings.push((gl_name, rb.binding));
            }
        }
        let mut sampler_bindings = Vec::new();
        for (gl_name, mapping) in reflection.texture_mapping {
            if let Some(rb) = &module.global_variables[mapping.texture].binding {
                sampler_bindings.push((gl_name, rb.binding));
            }
        }
        Ok(TranspiledGlsl {
            glsl,
            ubo_bindings,
            sampler_bindings,
        })
    }

    impl EmdawnRhiDevice {
        pub fn new(canvas_selector: &str, width: u32, height: u32) -> Result<Self, RhiError> {
            let sel = CString::new(canvas_selector).map_err(|e| RhiError::Surface(e.to_string()))?;
            let mut raw_caps = VoodooDeviceCapsC::default();
            let ctx = unsafe { voodoo_emdawn_create(sel.as_ptr(), width, height, &mut raw_caps) };
            if ctx.is_null() {
                return Err(RhiError::DeviceInit(
                    "Neither WebGPU nor WebGL 2.0 could initialize on canvas".into(),
                ));
            }
            let backend_name = if raw_caps.is_webgl2 {
                "WebGL 2.0 (GLES3 Compat Fallback)"
            } else {
                "WebGPU (emdawnwebgpu)"
            };
            let caps = DeviceCaps {
                subgroups: raw_caps.subgroups,
                subgroup_min_size: raw_caps.subgroup_min_size,
                subgroup_max_size: raw_caps.subgroup_max_size,
                multi_draw_indirect: raw_caps.multi_draw_indirect,
                indirect_first_instance: raw_caps.indirect_first_instance,
                float32_filterable: raw_caps.float32_filterable,
                timestamp_query: raw_caps.timestamp_query,
                compute_supported: raw_caps.compute_supported,
                indirect_draw_supported: raw_caps.indirect_draw_supported,
                storage_buffers_in_vertex: raw_caps.storage_buffers_in_vertex,
                backend_name,
                surface_format: match raw_caps.surface_format {
                    1 => TextureFormat::Rgba8UnormSrgb,
                    2 => TextureFormat::Rgba8Unorm,
                    8 => TextureFormat::Bgra8Unorm,
                    _ => TextureFormat::Bgra8UnormSrgb,
                },
            };
            Ok(Self {
                ctx,
                caps,
                width: width.max(1),
                height: height.max(1),
                is_webgl2: raw_caps.is_webgl2,
                wgsl_sources: HashMap::new(),
                ids: Arc::new(RwLock::new(EmdawnIds::default())),
            })
        }
    }

    impl Drop for EmdawnRhiDevice {
        fn drop(&mut self) {
            unsafe { voodoo_emdawn_destroy(self.ctx) };
        }
    }

    struct EmdawnEncoder {
        ctx: *mut VoodooEmdawnCtx,
        enc_id: u64,
        ids: SharedEmdawnIds,
    }

    struct EmdawnRenderPass {
        ctx: *mut VoodooEmdawnCtx,
        rp_id: u64,
        ids: SharedEmdawnIds,
    }

    impl Drop for EmdawnRenderPass {
        fn drop(&mut self) {
            unsafe { voodoo_emdawn_rp_end(self.ctx, self.rp_id) };
        }
    }

    impl RhiRenderPass for EmdawnRenderPass {
        fn set_pipeline(&mut self, pipeline: RenderPipelineHandle) {
            let id = self.ids.read().unwrap().rpipes[pipeline];
            unsafe { voodoo_emdawn_rp_set_pipeline(self.ctx, self.rp_id, id) };
        }
        fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle) {
            let id = self.ids.read().unwrap().bgs[bind_group];
            unsafe { voodoo_emdawn_rp_set_bg(self.ctx, self.rp_id, index, id) };
        }
        fn set_vertex_buffer(&mut self, slot: u32, buffer: BufferHandle, offset: u64) {
            let id = self.ids.read().unwrap().buffers[buffer];
            unsafe { voodoo_emdawn_rp_set_vb(self.ctx, self.rp_id, slot, id, offset) };
        }
        fn set_index_buffer_u32(&mut self, buffer: BufferHandle, offset: u64) {
            let id = self.ids.read().unwrap().buffers[buffer];
            unsafe { voodoo_emdawn_rp_set_ib_u32(self.ctx, self.rp_id, id, offset) };
        }
        fn draw(&mut self, v: u32, i: u32, fv: u32, fi: u32) {
            unsafe { voodoo_emdawn_rp_draw(self.ctx, self.rp_id, v, i, fv, fi) };
        }
        fn draw_indexed(&mut self, idx: u32, inst: u32, fidx: u32, bv: i32, fi: u32) {
            unsafe { voodoo_emdawn_rp_draw_indexed(self.ctx, self.rp_id, idx, inst, fidx, bv, fi) };
        }
        fn draw_indexed_indirect(&mut self, buf: BufferHandle, offset: u64) {
            let id = self.ids.read().unwrap().buffers[buf];
            unsafe { voodoo_emdawn_rp_draw_indexed_indirect(self.ctx, self.rp_id, id, offset) };
        }
        fn multi_draw_indexed_indirect_count(&mut self, buf: BufferHandle, off: u64, _cnt: BufferHandle, _coff: u64, max: u32) {
            let id = self.ids.read().unwrap().buffers[buf];
            for i in 0..max {
                let stride = std::mem::size_of::<DrawIndexedIndirectArgs>() as u64;
                unsafe { voodoo_emdawn_rp_draw_indexed_indirect(self.ctx, self.rp_id, id, off + i as u64 * stride) };
            }
        }
    }

    struct EmdawnComputePass {
        ctx: *mut VoodooEmdawnCtx,
        cp_id: u64,
        ids: SharedEmdawnIds,
    }

    impl Drop for EmdawnComputePass {
        fn drop(&mut self) {
            unsafe { voodoo_emdawn_cp_end(self.ctx, self.cp_id) };
        }
    }

    impl RhiComputePass for EmdawnComputePass {
        fn set_pipeline(&mut self, pipeline: ComputePipelineHandle) {
            let id = self.ids.read().unwrap().cpipes[pipeline];
            unsafe { voodoo_emdawn_cp_set_pipeline(self.ctx, self.cp_id, id) };
        }
        fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle) {
            let id = self.ids.read().unwrap().bgs[bind_group];
            unsafe { voodoo_emdawn_cp_set_bg(self.ctx, self.cp_id, index, id) };
        }
        fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32) {
            unsafe { voodoo_emdawn_cp_dispatch(self.ctx, self.cp_id, x, y, z) };
        }
    }

    impl RhiCommandEncoder for EmdawnEncoder {
        fn begin_render_pass<'a>(&'a mut self, desc: &RenderPassDescriptor<'a>) -> Box<dyn RhiRenderPass + 'a> {
            let ids_guard = self.ids.read().unwrap();
            let mut views = Vec::with_capacity(desc.color_attachments.len());
            let mut clears = Vec::with_capacity(desc.color_attachments.len() * 4);
            let mut flags = Vec::with_capacity(desc.color_attachments.len());
            for c in desc.color_attachments {
                views.push(ids_guard.views[c.view]);
                let mut f = if c.store { 2 } else { 0 };
                match c.load {
                    LoadOp::Load => clears.extend_from_slice(&[0.0; 4]),
                    LoadOp::Clear(rgba) => {
                        f |= 1;
                        clears.extend_from_slice(&rgba);
                    }
                }
                flags.push(f);
            }
            let (dv, dc, df) = match desc.depth_attachment {
                Some(da) => {
                    let mut f = if da.depth_store { 2 } else { 0 };
                    let clr = match da.depth_load {
                        LoadOp::Load => 1.0,
                        LoadOp::Clear(v) => { f |= 1; v }
                    };
                    (ids_guard.views[da.view], clr, f)
                }
                None => (0, 1.0, 0),
            };
            drop(ids_guard);
            let rp_id = unsafe {
                voodoo_emdawn_begin_render_pass(
                    self.ctx, self.enc_id, views.as_ptr(), clears.as_ptr(),
                    flags.as_ptr(), views.len() as u32, dv, dc, df,
                )
            };
            Box::new(EmdawnRenderPass { ctx: self.ctx, rp_id, ids: Arc::clone(&self.ids) })
        }

        fn begin_compute_pass<'a>(&'a mut self, _label: &'a str) -> Box<dyn RhiComputePass + 'a> {
            let cp_id = unsafe { voodoo_emdawn_begin_compute_pass(self.ctx, self.enc_id) };
            Box::new(EmdawnComputePass { ctx: self.ctx, cp_id, ids: Arc::clone(&self.ids) })
        }

        fn clear_buffer(&mut self, buffer: BufferHandle, offset: u64, size: Option<u64>) {
            let id = self.ids.read().unwrap().buffers[buffer];
            unsafe { voodoo_emdawn_clear_buffer(self.ctx, self.enc_id, id, offset, size.unwrap_or(0)) };
        }

        fn copy_buffer_to_buffer(&mut self, src: BufferHandle, src_off: u64, dst: BufferHandle, dst_off: u64, size: u64) {
            let ids_guard = self.ids.read().unwrap();
            let src_id = ids_guard.buffers[src];
            let dst_id = ids_guard.buffers[dst];
            drop(ids_guard);
            unsafe { voodoo_emdawn_copy_buffer(self.ctx, self.enc_id, src_id, src_off, dst_id, dst_off, size) };
        }

        fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
            self
        }
    }

    impl RhiDevice for EmdawnRhiDevice {
        fn caps(&self) -> DeviceCaps { self.caps }
        fn resize_surface(&mut self, width: u32, height: u32) {
            self.width = width.max(1);
            self.height = height.max(1);
            unsafe { voodoo_emdawn_resize(self.ctx, self.width, self.height) };
        }
        fn surface_size(&self) -> (u32, u32) { (self.width, self.height) }

        fn create_buffer(&mut self, desc: &BufferDescriptor<'_>, initial_data: Option<&[u8]>) -> BufferHandle {
            let (ptr, len) = initial_data.map(|d| (d.as_ptr(), d.len() as u64)).unwrap_or((std::ptr::null(), 0));
            let id = unsafe { voodoo_emdawn_create_buffer(self.ctx, desc.size, desc.usage.bits(), ptr, len) };
            self.ids.write().unwrap().buffers.insert(id)
        }
        fn write_buffer(&mut self, buffer: BufferHandle, offset: u64, data: &[u8]) {
            let id = self.ids.read().unwrap().buffers[buffer];
            unsafe { voodoo_emdawn_write_buffer(self.ctx, id, offset, data.as_ptr(), data.len() as u64) };
        }
        fn destroy_buffer(&mut self, buffer: BufferHandle) {
            if let Some(id) = self.ids.write().unwrap().buffers.remove(buffer) {
                unsafe { voodoo_emdawn_destroy_buffer(self.ctx, id) };
            }
        }
        fn create_texture(&mut self, desc: &TextureDescriptor<'_>) -> TextureHandle {
            let id = unsafe {
                voodoo_emdawn_create_texture(
                    self.ctx, desc.width, desc.height, desc.depth_or_layers,
                    desc.mip_levels, map_fmt(desc.format), desc.usage.bits(), map_dim(desc.dimension),
                )
            };
            self.ids.write().unwrap().textures.insert(id)
        }
        fn write_texture_2d(&mut self, tex: TextureHandle, mip: u32, layer: u32, w: u32, h: u32, bpr: u32, data: &[u8]) {
            let id = self.ids.read().unwrap().textures[tex];
            unsafe { voodoo_emdawn_write_texture_2d(self.ctx, id, mip, layer, w, h, bpr, data.as_ptr(), data.len() as u64) };
        }
        fn write_texture_region_2d(&mut self, texture: TextureHandle, x: u32, y: u32, width: u32, height: u32, bytes_per_row: u32, data: &[u8]) -> bool {
            let Some(id) = self.ids.read().unwrap().textures.get(texture).copied() else { return false; };
            unsafe {
                voodoo_emdawn_write_texture_region_2d(
                    self.ctx, id, x, y, width, height, bytes_per_row, data.as_ptr(), data.len() as u64,
                )
            }
        }
        fn create_texture_view(&mut self, desc: &TextureViewDescriptor<'_>) -> TextureViewHandle {
            let tex_id = self.ids.read().unwrap().textures[desc.texture];
            let id = unsafe {
                voodoo_emdawn_create_view(
                    self.ctx, tex_id, desc.base_mip_level,
                    desc.mip_level_count, desc.base_array_layer, desc.array_layer_count, map_dim(desc.dimension),
                )
            };
            self.ids.write().unwrap().views.insert(id)
        }
        fn destroy_texture(&mut self, texture: TextureHandle) {
            if let Some(id) = self.ids.write().unwrap().textures.remove(texture) {
                unsafe { voodoo_emdawn_destroy_texture(self.ctx, id) };
            }
        }
        fn destroy_texture_view(&mut self, view: TextureViewHandle) {
            if let Some(id) = self.ids.write().unwrap().views.remove(view) {
                unsafe { voodoo_emdawn_destroy_view(self.ctx, id) };
            }
        }
        fn create_sampler(&mut self, desc: &SamplerDescriptor<'_>) -> SamplerHandle {
            let id = unsafe {
                voodoo_emdawn_create_sampler(
                    self.ctx,
                    matches!(desc.mag_filter, FilterMode::Linear) as u32,
                    matches!(desc.min_filter, FilterMode::Linear) as u32,
                    matches!(desc.mipmap_filter, FilterMode::Linear) as u32,
                    matches!(desc.address_mode, AddressMode::Repeat) as u32,
                    desc.compare.map(|c| map_cmp(c) as i32).unwrap_or(-1),
                )
            };
            self.ids.write().unwrap().samplers.insert(id)
        }
        fn create_shader_wgsl(&mut self, label: &str, wgsl: &str) -> Result<ShaderHandle, RhiError> {
            const ERROR_BUFFER_CAPACITY: usize = 16 * 1024;
            let mut error_buffer = vec![0 as std::ffi::c_char; ERROR_BUFFER_CAPACITY];
            let id = unsafe {
                voodoo_emdawn_create_shader_wgsl(
                    self.ctx,
                    wgsl.as_ptr().cast(),
                    wgsl.len() as u32,
                    error_buffer.as_mut_ptr(),
                    error_buffer.len() as u32,
                )
            };
            // Do not register a zero native ID. Preserve the native compiler's
            // diagnostics so callers can report the exact WGSL location and message.
            if id == 0 {
                let diagnostic = unsafe { CStr::from_ptr(error_buffer.as_ptr()) }
                    .to_string_lossy()
                    .trim()
                    .to_string();
                let diagnostic = if diagnostic.is_empty() {
                    "Emdawn rejected the WGSL shader module without a diagnostic".to_string()
                } else {
                    diagnostic
                };
                return Err(RhiError::ShaderCompile(format!("{label}: {diagnostic}")));
            }
            let handle = self.ids.write().unwrap().shaders.insert(id);
            if self.is_webgl2 {
                self.wgsl_sources.insert(handle, wgsl.to_string());
            }
            Ok(handle)
        }

        fn try_create_shader_wgsl(
            &mut self,
            label: &str,
            wgsl: &str,
        ) -> Result<ShaderHandle, RhiError> {
            self.create_shader_wgsl(label, wgsl)
        }
        fn create_bind_group_layout(&mut self, _label: &str, entries: &[BindGroupLayoutEntry]) -> BindGroupLayoutHandle {
            let mut packed = Vec::with_capacity(entries.len() * 6);
            for e in entries {
                packed.push(e.binding);
                packed.push(e.visibility.bits());
                match e.kind {
                    BindingKind::UniformBuffer => packed.extend_from_slice(&[0, 0, 0, 0]),
                    BindingKind::StorageBuffer { read_only } => packed.extend_from_slice(&[1, read_only as u32, 0, 0]),
                    BindingKind::SampledTexture { dimension, filterable } => packed.extend_from_slice(&[2, map_dim(dimension), filterable as u32, 0]),
                    BindingKind::DepthTexture { dimension } => packed.extend_from_slice(&[3, map_dim(dimension), 0, 0]),
                    BindingKind::StorageTexture { format, dimension } => packed.extend_from_slice(&[4, map_dim(dimension), map_fmt(format), 0]),
                    BindingKind::Sampler { comparison } => packed.extend_from_slice(&[5, comparison as u32, 0, 0]),
                }
            }
            let id = unsafe { voodoo_emdawn_create_bgl(self.ctx, packed.as_ptr(), entries.len() as u32) };
            self.ids.write().unwrap().bgls.insert(id)
        }
        fn create_bind_group(&mut self, _label: &str, layout: BindGroupLayoutHandle, entries: &[BindGroupEntry]) -> BindGroupHandle {
            let mut packed = Vec::with_capacity(entries.len() * 5);
            let bgl_id = {
                let ids_guard = self.ids.read().unwrap();
                for e in entries {
                    packed.push(e.binding as u64);
                    match e.resource {
                        BindingResource::Buffer { buffer, offset, size } => {
                            packed.extend_from_slice(&[0, ids_guard.buffers[buffer], offset, size.unwrap_or(0)]);
                        }
                        BindingResource::TextureView(v) => packed.extend_from_slice(&[1, ids_guard.views[v], 0, 0]),
                        BindingResource::Sampler(s) => packed.extend_from_slice(&[2, ids_guard.samplers[s], 0, 0]),
                    }
                }
                ids_guard.bgls[layout]
            };
            let id = unsafe { voodoo_emdawn_create_bg(self.ctx, bgl_id, packed.as_ptr(), entries.len() as u32) };
            self.ids.write().unwrap().bgs.insert(id)
        }
        fn destroy_bind_group(&mut self, bg: BindGroupHandle) {
            if let Some(id) = self.ids.write().unwrap().bgs.remove(bg) {
                unsafe { voodoo_emdawn_destroy_bg(self.ctx, id) };
            }
        }
        fn create_render_pipeline(&mut self, desc: &RenderPipelineDescriptor<'_>) -> RenderPipelineHandle {
            self.try_create_render_pipeline(desc).unwrap_or_else(|err| panic!("Render pipeline creation failed: {err}"))
        }

        fn try_create_render_pipeline(&mut self, desc: &RenderPipelineDescriptor<'_>) -> Result<RenderPipelineHandle, RhiError> {
            let mut vdesc = Vec::new();
            for vb in desc.vertex_buffers {
                vdesc.push(vb.array_stride as u32);
                vdesc.push(vb.attributes.len() as u32);
                for a in vb.attributes {
                    vdesc.push(a.location);
                    vdesc.push(a.offset as u32);
                    vdesc.push(match a.format {
                        VertexFormat::Float32x2 => 0,
                        VertexFormat::Float32x3 => 1,
                        VertexFormat::Float32x4 => 2,
                        VertexFormat::Uint32 => 3,
                    });
                }
            }
            let mut ctargets = Vec::new();
            for t in desc.color_targets {
                ctargets.push(map_fmt(t.format));
                ctargets.push(match t.blend {
                    BlendMode::Opaque => 0,
                    BlendMode::Alpha => 1,
                    BlendMode::Additive => 2,
                    BlendMode::PremultipliedAlpha => 3,
                });
            }
            let (df, dw, dc) = match desc.depth_stencil {
                Some(ds) => (map_fmt(ds.format) as i32, ds.depth_write, map_cmp(ds.depth_compare)),
                None => (-1, false, 0),
            };
            let cull = match desc.cull_mode { CullMode::None => 0, CullMode::Front => 1, CullMode::Back => 2 };
            let pipeline_label = CString::new(desc.label).unwrap();

            if self.is_webgl2 {
                let vs_src = self.wgsl_sources.get(&desc.vertex_shader).expect("missing VS WGSL source");
                let fs_handle = desc.fragment_shader.expect("WebGL2 requires fragment shader");
                let fs_src = self.wgsl_sources.get(&fs_handle).expect("missing FS WGSL source");
                let fs_entry = desc.fragment_entry.unwrap_or("fs_main");

                let vs_gl = transpile_wgsl_to_glsl_es300(vs_src, desc.vertex_entry, naga::ShaderStage::Vertex)
                    .expect("transpile VS WGSL -> GLSL ES 3.00");
                let fs_gl = transpile_wgsl_to_glsl_es300(fs_src, fs_entry, naga::ShaderStage::Fragment)
                    .expect("transpile FS WGSL -> GLSL ES 3.00");

                let vs_c = CString::new(vs_gl.glsl).unwrap();
                let fs_c = CString::new(fs_gl.glsl).unwrap();

                let mut ubo_cstrings = Vec::new();
                let mut ubo_binds = Vec::new();
                for (name, bind) in vs_gl.ubo_bindings.into_iter().chain(fs_gl.ubo_bindings.into_iter()) {
                    ubo_cstrings.push(CString::new(name).unwrap());
                    ubo_binds.push(bind);
                }
                let ubo_ptrs: Vec<*const std::ffi::c_char> = ubo_cstrings.iter().map(|s| s.as_ptr()).collect();

                let mut samp_cstrings = Vec::new();
                let mut samp_binds = Vec::new();
                for (name, bind) in fs_gl.sampler_bindings {
                    samp_cstrings.push(CString::new(name).unwrap());
                    samp_binds.push(bind);
                }
                let samp_ptrs: Vec<*const std::ffi::c_char> = samp_cstrings.iter().map(|s| s.as_ptr()).collect();

                let id = unsafe {
                    voodoo_emdawn_create_render_pipeline_glsl(
                        self.ctx,
                        vs_c.as_ptr(),
                        fs_c.as_ptr(),
                        ubo_ptrs.as_ptr(),
                        ubo_binds.as_ptr(),
                        ubo_ptrs.len() as u32,
                        samp_ptrs.as_ptr(),
                        samp_binds.as_ptr(),
                        samp_ptrs.len() as u32,
                        vdesc.as_ptr(),
                        vdesc.len() as u32,
                        ctargets.as_ptr(),
                        desc.color_targets.len() as u32,
                        df,
                        dw,
                        dc,
                        cull,
                    )
                };
                if id == 0 { return Err(RhiError::PipelineCreate(format!("{}: WebGL2 compatibility pipeline creation failed", desc.label))); }
                return Ok(self.ids.write().unwrap().rpipes.insert(id));
            }

            let (bgls, vs_id, fs_id) = {
                let ids_guard = self.ids.read().unwrap();
                let bgls: Vec<u64> = desc.layouts.iter().map(|l| ids_guard.bgls[*l]).collect();
                let vs_id = ids_guard.shaders[desc.vertex_shader];
                let fs_id = desc.fragment_shader.map(|s| ids_guard.shaders[s]).unwrap_or(0);
                (bgls, vs_id, fs_id)
            };
            let vs_e = CString::new(desc.vertex_entry).unwrap();
            let fs_e = desc.fragment_entry.map(|s| CString::new(s).unwrap());
            const ERROR_BUFFER_CAPACITY: usize = 16 * 1024;
            let mut error_buffer = vec![0 as std::ffi::c_char; ERROR_BUFFER_CAPACITY];
            let id = unsafe {
                voodoo_emdawn_create_render_pipeline(
                    self.ctx, pipeline_label.as_ptr(), bgls.as_ptr(), bgls.len() as u32, vs_id, vs_e.as_ptr(), fs_id,
                    fs_e.as_ref().map(|c| c.as_ptr()).unwrap_or(std::ptr::null()),
                    vdesc.as_ptr(), vdesc.len() as u32, ctargets.as_ptr(), desc.color_targets.len() as u32,
                    df, dw, dc, cull, error_buffer.as_mut_ptr(), error_buffer.len() as u32,
                )
            };
            if id == 0 {
                let diagnostic = unsafe { CStr::from_ptr(error_buffer.as_ptr()) }.to_string_lossy().trim().to_string();
                let diagnostic = if diagnostic.is_empty() { "Emdawn returned a null native render pipeline".to_string() } else { diagnostic };
                return Err(RhiError::PipelineCreate(format!("{}: {diagnostic}", desc.label)));
            }
            Ok(self.ids.write().unwrap().rpipes.insert(id))
        }
        fn create_compute_pipeline(&mut self, desc: &ComputePipelineDescriptor<'_>) -> ComputePipelineHandle {
            self.try_create_compute_pipeline(desc).unwrap_or_else(|err| panic!("Compute pipeline creation failed: {err}"))
        }

        fn try_create_compute_pipeline(&mut self, desc: &ComputePipelineDescriptor<'_>) -> Result<ComputePipelineHandle, RhiError> {
            let (bgls, shader_id) = {
                let ids_guard = self.ids.read().unwrap();
                let bgls: Vec<u64> = desc.layouts.iter().map(|l| ids_guard.bgls[*l]).collect();
                let shader_id = ids_guard.shaders[desc.shader];
                (bgls, shader_id)
            };
            const ERROR_BUFFER_CAPACITY: usize = 16 * 1024;
            let mut error_buffer = vec![0 as std::ffi::c_char; ERROR_BUFFER_CAPACITY];
            let id = unsafe {
                voodoo_emdawn_create_compute_pipeline(
                    self.ctx, bgls.as_ptr(), bgls.len() as u32, shader_id,
                    desc.entry_point.as_ptr().cast(), desc.entry_point.len() as u32,
                    error_buffer.as_mut_ptr(), error_buffer.len() as u32,
                )
            };
            if id == 0 {
                let diagnostic = unsafe { CStr::from_ptr(error_buffer.as_ptr()) }.to_string_lossy().trim().to_string();
                let diagnostic = if diagnostic.is_empty() { "Emdawn returned a null native compute pipeline".to_string() } else { diagnostic };
                return Err(RhiError::PipelineCreate(format!("{}: {diagnostic}", desc.label)));
            }
            Ok(self.ids.write().unwrap().cpipes.insert(id))
        }

        fn acquire_surface_view(&mut self) -> Result<TextureViewHandle, RhiError> {
            let id = unsafe { voodoo_emdawn_acquire_surface_view(self.ctx) };
            if id == 0 {
                return Err(RhiError::Surface("Failed to acquire WebGPU surface view".into()));
            }
            Ok(self.ids.write().unwrap().views.insert(id))
        }
        fn create_command_encoder(&mut self, _label: &str) -> Box<dyn RhiCommandEncoder> {
            let enc_id = unsafe { voodoo_emdawn_begin_encoder(self.ctx) };
            Box::new(EmdawnEncoder { ctx: self.ctx, enc_id, ids: Arc::clone(&self.ids) })
        }
        fn submit_and_present(&mut self, encoder: Box<dyn RhiCommandEncoder>, surface_view: TextureViewHandle) {
            let enc = encoder
                .into_any()
                .downcast::<EmdawnEncoder>()
                .expect("RhiCommandEncoder did not originate from EmdawnRhiDevice");
            let vid = self.ids.write().unwrap().views.remove(surface_view).unwrap_or(0);
            unsafe { voodoo_emdawn_submit_and_present(self.ctx, enc.enc_id, vid) };
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
impl EmdawnRhiDevice {
    pub fn new(_canvas_selector: &str, _width: u32, _height: u32) -> Result<Self, RhiError> {
        Err(RhiError::DeviceInit(
            "EmdawnRhiDevice is only available on target_os = \"emscripten\"".into(),
        ))
    }
}
