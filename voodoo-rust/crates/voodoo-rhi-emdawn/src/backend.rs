use crate::ffi::VoodooEmdawnCtx;
use voodoo_rhi::*;
use slotmap::SlotMap;
use std::collections::HashMap;

#[derive(Clone, Default)]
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

pub struct EmdawnRhiDevice {
    ctx: *mut VoodooEmdawnCtx,
    caps: DeviceCaps,
    width: u32,
    height: u32,
    is_webgl2: bool,
    wgsl_sources: HashMap<ShaderHandle, String>,
    ids: EmdawnIds,
}

// Single-threaded WASM executor safety marker
unsafe impl Send for EmdawnRhiDevice {}
unsafe impl Sync for EmdawnRhiDevice {}

#[cfg(target_os = "emscripten")]
mod em_impl {
    use super::*;
    use crate::ffi::*;
    use std::ffi::CString;

    fn map_fmt(f: TextureFormat) -> u32 {
        match f {
            TextureFormat::Bgra8UnormSrgb => 0,
            TextureFormat::Rgba8UnormSrgb => 1,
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
            writer_flags: naga::back::glsl::WriterFlags::ADJUST_COORDINATE_SPACE,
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
                surface_format: if raw_caps.surface_format == 1 {
                    TextureFormat::Rgba8UnormSrgb
                } else {
                    TextureFormat::Bgra8UnormSrgb
                },
            };
            Ok(Self {
                ctx,
                caps,
                width: width.max(1),
                height: height.max(1),
                is_webgl2: raw_caps.is_webgl2,
                wgsl_sources: HashMap::new(),
                ids: EmdawnIds::default(),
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
        ids: EmdawnIds,
    }

    struct EmdawnRenderPass<'a> {
        ctx: *mut VoodooEmdawnCtx,
        rp_id: u64,
        ids: &'a EmdawnIds,
    }

    impl<'a> Drop for EmdawnRenderPass<'a> {
        fn drop(&mut self) {
            unsafe { voodoo_emdawn_rp_end(self.ctx, self.rp_id) };
        }
    }

    impl<'a> RhiRenderPass for EmdawnRenderPass<'a> {
        fn set_pipeline(&mut self, pipeline: RenderPipelineHandle) {
            unsafe { voodoo_emdawn_rp_set_pipeline(self.ctx, self.rp_id, self.ids.rpipes[pipeline]) };
        }
        fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle) {
            unsafe { voodoo_emdawn_rp_set_bg(self.ctx, self.rp_id, index, self.ids.bgs[bind_group]) };
        }
        fn set_vertex_buffer(&mut self, slot: u32, buffer: BufferHandle, offset: u64) {
            unsafe { voodoo_emdawn_rp_set_vb(self.ctx, self.rp_id, slot, self.ids.buffers[buffer], offset) };
        }
        fn set_index_buffer_u32(&mut self, buffer: BufferHandle, offset: u64) {
            unsafe { voodoo_emdawn_rp_set_ib_u32(self.ctx, self.rp_id, self.ids.buffers[buffer], offset) };
        }
        fn draw(&mut self, v: u32, i: u32, fv: u32, fi: u32) {
            unsafe { voodoo_emdawn_rp_draw(self.ctx, self.rp_id, v, i, fv, fi) };
        }
        fn draw_indexed(&mut self, idx: u32, inst: u32, fidx: u32, bv: i32, fi: u32) {
            unsafe { voodoo_emdawn_rp_draw_indexed(self.ctx, self.rp_id, idx, inst, fidx, bv, fi) };
        }
        fn draw_indexed_indirect(&mut self, buf: BufferHandle, offset: u64) {
            unsafe { voodoo_emdawn_rp_draw_indexed_indirect(self.ctx, self.rp_id, self.ids.buffers[buf], offset) };
        }
        fn multi_draw_indexed_indirect_count(&mut self, buf: BufferHandle, off: u64, _cnt: BufferHandle, _coff: u64, max: u32) {
            for i in 0..max {
                let stride = std::mem::size_of::<DrawIndexedIndirectArgs>() as u64;
                unsafe { voodoo_emdawn_rp_draw_indexed_indirect(self.ctx, self.rp_id, self.ids.buffers[buf], off + i as u64 * stride) };
            }
        }
    }

    struct EmdawnComputePass<'a> {
        ctx: *mut VoodooEmdawnCtx,
        cp_id: u64,
        ids: &'a EmdawnIds,
    }

    impl<'a> Drop for EmdawnComputePass<'a> {
        fn drop(&mut self) {
            unsafe { voodoo_emdawn_cp_end(self.ctx, self.cp_id) };
        }
    }

    impl<'a> RhiComputePass for EmdawnComputePass<'a> {
        fn set_pipeline(&mut self, pipeline: ComputePipelineHandle) {
            unsafe { voodoo_emdawn_cp_set_pipeline(self.ctx, self.cp_id, self.ids.cpipes[pipeline]) };
        }
        fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle) {
            unsafe { voodoo_emdawn_cp_set_bg(self.ctx, self.cp_id, index, self.ids.bgs[bind_group]) };
        }
        fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32) {
            unsafe { voodoo_emdawn_cp_dispatch(self.ctx, self.cp_id, x, y, z) };
        }
    }

    impl RhiCommandEncoder for EmdawnEncoder {
        fn begin_render_pass<'a>(&'a mut self, desc: &RenderPassDescriptor<'a>) -> Box<dyn RhiRenderPass + 'a> {
            let mut views = Vec::with_capacity(desc.color_attachments.len());
            let mut clears = Vec::with_capacity(desc.color_attachments.len() * 4);
            let mut flags = Vec::with_capacity(desc.color_attachments.len());
            for c in desc.color_attachments {
                views.push(self.ids.views[c.view]);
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
                    (self.ids.views[da.view], clr, f)
                }
                None => (0, 1.0, 0),
            };
            let rp_id = unsafe {
                voodoo_emdawn_begin_render_pass(
                    self.ctx, self.enc_id, views.as_ptr(), clears.as_ptr(),
                    flags.as_ptr(), views.len() as u32, dv, dc, df,
                )
            };
            Box::new(EmdawnRenderPass { ctx: self.ctx, rp_id, ids: &self.ids })
        }

        fn begin_compute_pass<'a>(&'a mut self, _label: &'a str) -> Box<dyn RhiComputePass + 'a> {
            let cp_id = unsafe { voodoo_emdawn_begin_compute_pass(self.ctx, self.enc_id) };
            Box::new(EmdawnComputePass { ctx: self.ctx, cp_id, ids: &self.ids })
        }

        fn clear_buffer(&mut self, buffer: BufferHandle, offset: u64, size: Option<u64>) {
            unsafe { voodoo_emdawn_clear_buffer(self.ctx, self.enc_id, self.ids.buffers[buffer], offset, size.unwrap_or(0)) };
        }

        fn copy_buffer_to_buffer(&mut self, src: BufferHandle, src_off: u64, dst: BufferHandle, dst_off: u64, size: u64) {
            unsafe { voodoo_emdawn_copy_buffer(self.ctx, self.enc_id, self.ids.buffers[src], src_off, self.ids.buffers[dst], dst_off, size) };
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
            self.ids.buffers.insert(id)
        }
        fn write_buffer(&mut self, buffer: BufferHandle, offset: u64, data: &[u8]) {
            unsafe { voodoo_emdawn_write_buffer(self.ctx, self.ids.buffers[buffer], offset, data.as_ptr(), data.len() as u64) };
        }
        fn destroy_buffer(&mut self, buffer: BufferHandle) {
            if let Some(id) = self.ids.buffers.remove(buffer) {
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
            self.ids.textures.insert(id)
        }
        fn write_texture_2d(&mut self, tex: TextureHandle, mip: u32, layer: u32, w: u32, h: u32, bpr: u32, data: &[u8]) {
            unsafe { voodoo_emdawn_write_texture_2d(self.ctx, self.ids.textures[tex], mip, layer, w, h, bpr, data.as_ptr(), data.len() as u64) };
        }
        fn create_texture_view(&mut self, desc: &TextureViewDescriptor<'_>) -> TextureViewHandle {
            let id = unsafe {
                voodoo_emdawn_create_view(
                    self.ctx, self.ids.textures[desc.texture], desc.base_mip_level,
                    desc.mip_level_count, desc.base_array_layer, desc.array_layer_count, map_dim(desc.dimension),
                )
            };
            self.ids.views.insert(id)
        }
        fn destroy_texture(&mut self, texture: TextureHandle) {
            if let Some(id) = self.ids.textures.remove(texture) {
                unsafe { voodoo_emdawn_destroy_texture(self.ctx, id) };
            }
        }
        fn destroy_texture_view(&mut self, view: TextureViewHandle) {
            if let Some(id) = self.ids.views.remove(view) {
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
            self.ids.samplers.insert(id)
        }
        fn create_shader_wgsl(&mut self, _label: &str, wgsl: &str) -> Result<ShaderHandle, RhiError> {
            let id = unsafe { voodoo_emdawn_create_shader_wgsl(self.ctx, wgsl.as_ptr().cast(), wgsl.len() as u32) };
            let handle = self.ids.shaders.insert(id);
            if self.is_webgl2 {
                self.wgsl_sources.insert(handle, wgsl.to_string());
            }
            Ok(handle)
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
            self.ids.bgls.insert(id)
        }
        fn create_bind_group(&mut self, _label: &str, layout: BindGroupLayoutHandle, entries: &[BindGroupEntry]) -> BindGroupHandle {
            let mut packed = Vec::with_capacity(entries.len() * 5);
            for e in entries {
                packed.push(e.binding as u64);
                match e.resource {
                    BindingResource::Buffer { buffer, offset, size } => {
                        packed.extend_from_slice(&[0, self.ids.buffers[buffer], offset, size.unwrap_or(0)]);
                    }
                    BindingResource::TextureView(v) => packed.extend_from_slice(&[1, self.ids.views[v], 0, 0]),
                    BindingResource::Sampler(s) => packed.extend_from_slice(&[2, self.ids.samplers[s], 0, 0]),
                }
            }
            let id = unsafe { voodoo_emdawn_create_bg(self.ctx, self.ids.bgls[layout], packed.as_ptr(), entries.len() as u32) };
            self.ids.bgs.insert(id)
        }
        fn destroy_bind_group(&mut self, bg: BindGroupHandle) {
            if let Some(id) = self.ids.bgs.remove(bg) {
                unsafe { voodoo_emdawn_destroy_bg(self.ctx, id) };
            }
        }
        fn create_render_pipeline(&mut self, desc: &RenderPipelineDescriptor<'_>) -> RenderPipelineHandle {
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
                return self.ids.rpipes.insert(id);
            }

            let bgls: Vec<u64> = desc.layouts.iter().map(|l| self.ids.bgls[*l]).collect();
            let vs_e = CString::new(desc.vertex_entry).unwrap();
            let fs_e = desc.fragment_entry.map(|s| CString::new(s).unwrap());
            let id = unsafe {
                voodoo_emdawn_create_render_pipeline(
                    self.ctx, bgls.as_ptr(), bgls.len() as u32,
                    self.ids.shaders[desc.vertex_shader], vs_e.as_ptr(),
                    desc.fragment_shader.map(|s| self.ids.shaders[s]).unwrap_or(0),
                    fs_e.as_ref().map(|c| c.as_ptr()).unwrap_or(std::ptr::null()),
                    vdesc.as_ptr(), vdesc.len() as u32,
                    ctargets.as_ptr(), desc.color_targets.len() as u32,
                    df, dw, dc, cull,
                )
            };
            self.ids.rpipes.insert(id)
        }
        fn create_compute_pipeline(&mut self, desc: &ComputePipelineDescriptor<'_>) -> ComputePipelineHandle {
            let bgls: Vec<u64> = desc.layouts.iter().map(|l| self.ids.bgls[*l]).collect();
            let id = unsafe {
                voodoo_emdawn_create_compute_pipeline(
                    self.ctx, bgls.as_ptr(), bgls.len() as u32,
                    self.ids.shaders[desc.shader], desc.entry_point.as_ptr().cast(), desc.entry_point.len() as u32,
                )
            };
            self.ids.cpipes.insert(id)
        }
        fn acquire_surface_view(&mut self) -> Result<TextureViewHandle, RhiError> {
            let id = unsafe { voodoo_emdawn_acquire_surface_view(self.ctx) };
            Ok(self.ids.views.insert(id))
        }
        fn create_command_encoder(&mut self, _label: &str) -> Box<dyn RhiCommandEncoder> {
            let enc_id = unsafe { voodoo_emdawn_begin_encoder(self.ctx) };
            Box::new(EmdawnEncoder { ctx: self.ctx, enc_id, ids: self.ids.clone() })
        }
        fn submit_and_present(&mut self, encoder: Box<dyn RhiCommandEncoder>, surface_view: TextureViewHandle) {
            let raw = Box::into_raw(encoder) as *mut EmdawnEncoder;
            let enc = unsafe { Box::from_raw(raw) };
            let vid = self.ids.views.remove(surface_view).unwrap_or(0);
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
