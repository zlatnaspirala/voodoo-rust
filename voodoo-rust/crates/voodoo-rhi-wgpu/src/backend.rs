use crate::convert;
use slotmap::SlotMap;
use std::sync::{Arc, RwLock};
use voodoo_rhi::*;

#[derive(Default)]
struct WgpuResourcesInner {
    buffers: SlotMap<BufferHandle, Arc<wgpu::Buffer>>,
    textures: SlotMap<TextureHandle, Arc<wgpu::Texture>>,
    views: SlotMap<TextureViewHandle, Arc<wgpu::TextureView>>,
    samplers: SlotMap<SamplerHandle, Arc<wgpu::Sampler>>,
    shaders: SlotMap<ShaderHandle, Arc<wgpu::ShaderModule>>,
    bg_layouts: SlotMap<BindGroupLayoutHandle, Arc<wgpu::BindGroupLayout>>,
    bind_groups: SlotMap<BindGroupHandle, Arc<wgpu::BindGroup>>,
    render_pipelines: SlotMap<RenderPipelineHandle, Arc<wgpu::RenderPipeline>>,
    compute_pipelines: SlotMap<ComputePipelineHandle, Arc<wgpu::ComputePipeline>>,
    retired_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    retired_views: Vec<Arc<wgpu::TextureView>>,
    retired_textures: Vec<Arc<wgpu::Texture>>,
    retired_buffers: Vec<Arc<wgpu::Buffer>>,
}

type SharedResources = Arc<RwLock<WgpuResourcesInner>>;

pub struct WgpuRhiDevice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    caps: DeviceCaps,
    resources: SharedResources,
    pending_surface_frame: Option<(TextureViewHandle, wgpu::SurfaceTexture)>,
}

impl WgpuRhiDevice {
    fn try_create_with_backends(
        window: wgpu::SurfaceTarget<'static>,
        backends: wgpu::Backends,
        force_fallback_adapter: bool,
    ) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), RhiError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        let surface = instance
            .create_surface(window)
            .map_err(|e| RhiError::Surface(e.to_string()))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter,
        }))
        .ok_or(RhiError::NoAdapter)?;

        Ok((surface, adapter))
    }

    pub fn new(
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, RhiError> {
        let (surface, adapter) = Self::try_create_with_backends(
            window.into(),
            wgpu::Backends::PRIMARY | wgpu::Backends::GL,
            false,
        )?;

        let info = adapter.get_info();
        let downlevel = adapter.get_downlevel_capabilities();
        let avail = adapter.features();
        let limits = adapter.limits();

        let has_compute = downlevel.flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
            && limits.max_compute_workgroups_per_dimension > 0;
        let has_indirect = downlevel.flags.contains(wgpu::DownlevelFlags::INDIRECT_EXECUTION);
        let has_vs_storage = limits.max_storage_buffers_per_shader_stage >= 4;

        let mut required = wgpu::Features::empty();
        let has_subgroups = avail.contains(wgpu::Features::SUBGROUP) && has_compute;
        let has_mdi = avail.contains(wgpu::Features::MULTI_DRAW_INDIRECT)
            && avail.contains(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT)
            && has_indirect;
        let has_first_inst = avail.contains(wgpu::Features::INDIRECT_FIRST_INSTANCE) && has_indirect;
        let has_f32_filter = avail.contains(wgpu::Features::FLOAT32_FILTERABLE);
        let has_timestamps = avail.contains(wgpu::Features::TIMESTAMP_QUERY);

        if has_subgroups {
            required |= wgpu::Features::SUBGROUP;
        }
        if has_mdi {
            required |= wgpu::Features::MULTI_DRAW_INDIRECT
                | wgpu::Features::MULTI_DRAW_INDIRECT_COUNT;
        }
        if has_first_inst {
            required |= wgpu::Features::INDIRECT_FIRST_INSTANCE;
        }
        if has_f32_filter {
            required |= wgpu::Features::FLOAT32_FILTERABLE;
        }
        if has_timestamps {
            required |= wgpu::Features::TIMESTAMP_QUERY;
        }

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("voodoo-rhi-wgpu-device"),
                required_features: required,
                required_limits: limits.clone(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| RhiError::DeviceInit(e.to_string()))?;

        let surface_caps = surface.get_capabilities(&adapter);
        let format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(surface_caps.formats[0]);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let backend_name = match info.backend {
            wgpu::Backend::Vulkan => "Vulkan (wgpu)",
            wgpu::Backend::Metal => "Metal (wgpu)",
            wgpu::Backend::Dx12 => "DirectX 12 (wgpu)",
            wgpu::Backend::Gl => "OpenGL ES 3 / GL (wgpu)",
            wgpu::Backend::BrowserWebGpu => "Browser WebGPU (wgpu)",
            _ => "wgpu Unknown",
        };
        log::info!(
            "RHI initialized: {} ({:?}) | compute={} indirect={} vs_storage={}",
            backend_name,
            info.name,
            has_compute,
            has_indirect,
            has_vs_storage
        );

        let caps = DeviceCaps {
            subgroups: has_subgroups,
            subgroup_min_size: limits.min_subgroup_size,
            subgroup_max_size: limits.max_subgroup_size,
            multi_draw_indirect: has_mdi,
            indirect_first_instance: has_first_inst,
            float32_filterable: has_f32_filter,
            timestamp_query: has_timestamps,
            compute_supported: has_compute,
            indirect_draw_supported: has_indirect,
            storage_buffers_in_vertex: has_vs_storage,
            backend_name,
            surface_format: convert::from_wgpu_format(format),
        };

        Ok(Self {
            device,
            queue,
            surface,
            surface_config,
            caps,
            resources: Arc::new(RwLock::new(WgpuResourcesInner::default())),
            pending_surface_frame: None,
        })
    }
}

struct WgpuCommandEncoder {
    encoder: Option<wgpu::CommandEncoder>,
    resources: SharedResources,
}

impl WgpuCommandEncoder {
    fn into_command_buffer(mut self) -> wgpu::CommandBuffer {
        self.encoder.take().expect("encoder already finished").finish()
    }
}

struct WgpuRenderPass<'a> {
    pass: wgpu::RenderPass<'a>,
    resources: SharedResources,
    held_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    held_buffers: Vec<Arc<wgpu::Buffer>>,
    held_pipelines: Vec<Arc<wgpu::RenderPipeline>>,
}

impl<'a> RhiRenderPass for WgpuRenderPass<'a> {
    fn set_pipeline(&mut self, pipeline: RenderPipelineHandle) {
        let res = self.resources.read().unwrap();
        if let Some(p) = res.render_pipelines.get(pipeline) {
            let p_arc = Arc::clone(p);
            let p_ref: &'a wgpu::RenderPipeline =
                unsafe { &*(&*p_arc as *const wgpu::RenderPipeline) };
            self.held_pipelines.push(p_arc);
            self.pass.set_pipeline(p_ref);
        }
    }

    fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle) {
        let res = self.resources.read().unwrap();
        if let Some(bg) = res.bind_groups.get(bind_group) {
            let bg_arc = Arc::clone(bg);
            let bg_ref: &'a wgpu::BindGroup =
                unsafe { &*(&*bg_arc as *const wgpu::BindGroup) };
            self.held_bind_groups.push(bg_arc);
            self.pass.set_bind_group(index, bg_ref, &[]);
        }
    }

    fn set_vertex_buffer(&mut self, slot: u32, buffer: BufferHandle, offset: u64) {
        let res = self.resources.read().unwrap();
        if let Some(buf) = res.buffers.get(buffer) {
            let buf_arc = Arc::clone(buf);
            let buf_ref: &'a wgpu::Buffer =
                unsafe { &*(&*buf_arc as *const wgpu::Buffer) };
            self.held_buffers.push(buf_arc);
            self.pass.set_vertex_buffer(slot, buf_ref.slice(offset..));
        }
    }

    fn set_index_buffer_u32(&mut self, buffer: BufferHandle, offset: u64) {
        let res = self.resources.read().unwrap();
        if let Some(buf) = res.buffers.get(buffer) {
            let buf_arc = Arc::clone(buf);
            let buf_ref: &'a wgpu::Buffer =
                unsafe { &*(&*buf_arc as *const wgpu::Buffer) };
            self.held_buffers.push(buf_arc);
            self.pass
                .set_index_buffer(buf_ref.slice(offset..), wgpu::IndexFormat::Uint32);
        }
    }

    fn draw(&mut self, vertices: u32, instances: u32, first_vertex: u32, first_instance: u32) {
        self.pass
            .draw(first_vertex..(first_vertex + vertices), first_instance..(first_instance + instances));
    }

    fn draw_indexed(
        &mut self,
        indices: u32,
        instances: u32,
        first_index: u32,
        base_vertex: i32,
        first_instance: u32,
    ) {
        self.pass.draw_indexed(
            first_index..(first_index + indices),
            base_vertex,
            first_instance..(first_instance + instances),
        );
    }

    fn draw_indexed_indirect(&mut self, indirect_buffer: BufferHandle, indirect_offset: u64) {
        let res = self.resources.read().unwrap();
        if let Some(buf) = res.buffers.get(indirect_buffer) {
            let buf_arc = Arc::clone(buf);
            let buf_ref: &'a wgpu::Buffer =
                unsafe { &*(&*buf_arc as *const wgpu::Buffer) };
            self.held_buffers.push(buf_arc);
            self.pass.draw_indexed_indirect(buf_ref, indirect_offset);
        }
    }

    fn multi_draw_indexed_indirect_count(
        &mut self,
        indirect_buffer: BufferHandle,
        indirect_offset: u64,
        count_buffer: BufferHandle,
        count_offset: u64,
        max_count: u32,
    ) {
        let res = self.resources.read().unwrap();
        if let (Some(ib), Some(cb)) = (
            res.buffers.get(indirect_buffer),
            res.buffers.get(count_buffer),
        ) {
            let ib_arc = Arc::clone(ib);
            let cb_arc = Arc::clone(cb);
            let ib_ref: &'a wgpu::Buffer =
                unsafe { &*(&*ib_arc as *const wgpu::Buffer) };
            let cb_ref: &'a wgpu::Buffer =
                unsafe { &*(&*cb_arc as *const wgpu::Buffer) };
            self.held_buffers.push(ib_arc);
            self.held_buffers.push(cb_arc);
            self.pass
                .multi_draw_indexed_indirect_count(ib_ref, indirect_offset, cb_ref, count_offset, max_count);
        }
    }
}

struct WgpuComputePass<'a> {
    pass: wgpu::ComputePass<'a>,
    resources: SharedResources,
    held_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    held_pipelines: Vec<Arc<wgpu::ComputePipeline>>,
}

impl<'a> RhiComputePass for WgpuComputePass<'a> {
    fn set_pipeline(&mut self, pipeline: ComputePipelineHandle) {
        let res = self.resources.read().unwrap();
        if let Some(p) = res.compute_pipelines.get(pipeline) {
            let p_arc = Arc::clone(p);
            let p_ref: &'a wgpu::ComputePipeline =
                unsafe { &*(&*p_arc as *const wgpu::ComputePipeline) };
            self.held_pipelines.push(p_arc);
            self.pass.set_pipeline(p_ref);
        }
    }

    fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle) {
        let res = self.resources.read().unwrap();
        if let Some(bg) = res.bind_groups.get(bind_group) {
            let bg_arc = Arc::clone(bg);
            let bg_ref: &'a wgpu::BindGroup =
                unsafe { &*(&*bg_arc as *const wgpu::BindGroup) };
            self.held_bind_groups.push(bg_arc);
            self.pass.set_bind_group(index, bg_ref, &[]);
        }
    }

    fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32) {
        self.pass.dispatch_workgroups(x, y, z);
    }
}

impl RhiCommandEncoder for WgpuCommandEncoder {
    fn begin_render_pass<'a>(
        &'a mut self,
        desc: &RenderPassDescriptor<'a>,
    ) -> Box<dyn RhiRenderPass + 'a> {
        let res = self.resources.read().unwrap();
        let color_attachments: Vec<Option<wgpu::RenderPassColorAttachment<'a>>> = desc
            .color_attachments
            .iter()
            .map(|att| {
                res.views.get(att.view).map(|view_arc| {
                    let view_ref: &'a wgpu::TextureView =
                        unsafe { &*(&**view_arc as *const wgpu::TextureView) };
                    wgpu::RenderPassColorAttachment {
                        view: view_ref,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: match att.load {
                                LoadOp::Load => wgpu::LoadOp::Load,
                                LoadOp::Clear(c) => wgpu::LoadOp::Clear(wgpu::Color {
                                    r: c[0] as f64,
                                    g: c[1] as f64,
                                    b: c[2] as f64,
                                    a: c[3] as f64,
                                }),
                            },
                            store: if att.store {
                                wgpu::StoreOp::Store
                            } else {
                                wgpu::StoreOp::Discard
                            },
                        },
                    }
                })
            })
            .collect();

        let depth_attachment = desc.depth_attachment.and_then(|da| {
            res.views.get(da.view).map(|view_arc| {
                let view_ref: &'a wgpu::TextureView =
                    unsafe { &*(&**view_arc as *const wgpu::TextureView) };
                wgpu::RenderPassDepthStencilAttachment {
                    view: view_ref,
                    depth_ops: Some(wgpu::Operations {
                        load: match da.depth_load {
                            LoadOp::Load => wgpu::LoadOp::Load,
                            LoadOp::Clear(v) => wgpu::LoadOp::Clear(v),
                        },
                        store: if da.depth_store {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    }),
                    stencil_ops: None,
                }
            })
        });

        drop(res);

        let encoder = self.encoder.as_mut().expect("encoder finished");
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(desc.label),
            color_attachments: &color_attachments,
            depth_stencil_attachment: depth_attachment,
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        Box::new(WgpuRenderPass {
            pass,
            resources: Arc::clone(&self.resources),
            held_bind_groups: Vec::new(),
            held_buffers: Vec::new(),
            held_pipelines: Vec::new(),
        })
    }

    fn begin_compute_pass<'a>(&'a mut self, label: &'a str) -> Box<dyn RhiComputePass + 'a> {
        let encoder = self.encoder.as_mut().expect("encoder finished");
        let pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(label),
            timestamp_writes: None,
        });
        Box::new(WgpuComputePass {
            pass,
            resources: Arc::clone(&self.resources),
            held_bind_groups: Vec::new(),
            held_pipelines: Vec::new(),
        })
    }

    fn clear_buffer(&mut self, buffer: BufferHandle, offset: u64, size: Option<u64>) {
        let res = self.resources.read().unwrap();
        if let (Some(enc), Some(buf)) = (self.encoder.as_mut(), res.buffers.get(buffer)) {
            enc.clear_buffer(buf, offset, size);
        }
    }

    fn copy_buffer_to_buffer(
        &mut self,
        src: BufferHandle,
        src_offset: u64,
        dst: BufferHandle,
        dst_offset: u64,
        size: u64,
    ) {
        let res = self.resources.read().unwrap();
        if let (Some(enc), Some(s), Some(d)) = (
            self.encoder.as_mut(),
            res.buffers.get(src),
            res.buffers.get(dst),
        ) {
            enc.copy_buffer_to_buffer(s, src_offset, d, dst_offset, size);
        }
    }

    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

impl RhiDevice for WgpuRhiDevice {
    fn caps(&self) -> DeviceCaps {
        self.caps
    }

    fn resize_surface(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.surface_config.width = width;
        self.surface_config.height = height;
        self.surface.configure(&self.device, &self.surface_config);
    }

    fn surface_size(&self) -> (u32, u32) {
        (self.surface_config.width, self.surface_config.height)
    }

    fn create_buffer(
        &mut self,
        desc: &BufferDescriptor<'_>,
        initial_data: Option<&[u8]>,
    ) -> BufferHandle {
        let init_len = initial_data.map(|b| b.len() as u64).unwrap_or(0);
        let raw_size = desc.size.max(init_len).max(16);
        let aligned_size = (raw_size + 3) & !3;
        let has_init = initial_data.is_some_and(|b| !b.is_empty());

        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(desc.label),
            size: aligned_size,
            usage: convert::buffer_usage(desc.usage),
            mapped_at_creation: has_init,
        });
        if let Some(bytes) = initial_data {
            if !bytes.is_empty() {
                let mut view = buf.slice(..).get_mapped_range_mut();
                view[..bytes.len()].copy_from_slice(bytes);
                drop(view);
                buf.unmap();
            }
        }
        self.resources.write().unwrap().buffers.insert(Arc::new(buf))
    }

    fn write_buffer(&mut self, buffer: BufferHandle, offset: u64, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let res = self.resources.read().unwrap();
        if let Some(buf) = res.buffers.get(buffer) {
            if offset + (data.len() as u64) <= buf.size() {
                self.queue.write_buffer(buf, offset, data);
            } else {
                log::warn!(
                    "write_buffer overrun prevented: offset={} len={} buf_size={}",
                    offset,
                    data.len(),
                    buf.size()
                );
            }
        }
    }

    fn destroy_buffer(&mut self, buffer: BufferHandle) {
        let mut res = self.resources.write().unwrap();
        if let Some(b) = res.buffers.remove(buffer) {
            res.retired_buffers.push(b);
        }
    }

    fn create_texture(&mut self, desc: &TextureDescriptor<'_>) -> TextureHandle {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(desc.label),
            size: wgpu::Extent3d {
                width: desc.width.max(1),
                height: desc.height.max(1),
                depth_or_array_layers: desc.depth_or_layers.max(1),
            },
            mip_level_count: desc.mip_levels.max(1),
            sample_count: 1,
            dimension: convert::texture_dimension(desc.dimension),
            format: convert::texture_format(desc.format),
            usage: convert::texture_usage(desc.usage),
            view_formats: &[],
        });
        self.resources.write().unwrap().textures.insert(Arc::new(tex))
    }

    fn write_texture_2d(
        &mut self,
        texture: TextureHandle,
        mip_level: u32,
        layer: u32,
        width: u32,
        height: u32,
        bytes_per_row: u32,
        data: &[u8],
    ) {
        let res = self.resources.read().unwrap();
        if let Some(tex) = res.textures.get(texture) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    fn write_texture_region_2d(
        &mut self,
        texture: TextureHandle,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        bytes_per_row: u32,
        data: &[u8],
    ) -> bool {
        if width == 0 || height == 0 || data.is_empty() {
            return true;
        }
        let res = self.resources.read().unwrap();
        if let Some(tex) = res.textures.get(texture) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        true
    }

    fn create_texture_view(&mut self, desc: &TextureViewDescriptor<'_>) -> TextureViewHandle {
        let res = self.resources.read().unwrap();
        let tex = &res.textures[desc.texture];
        let view = tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some(desc.label),
            format: None,
            dimension: Some(convert::view_dimension(desc.dimension)),
            aspect: wgpu::TextureAspect::All,
            base_mip_level: desc.base_mip_level,
            mip_level_count: Some(desc.mip_level_count),
            base_array_layer: desc.base_array_layer,
            array_layer_count: Some(desc.array_layer_count),
            usage: None,
        });
        drop(res);
        self.resources.write().unwrap().views.insert(Arc::new(view))
    }

    fn destroy_texture(&mut self, texture: TextureHandle) {
        let mut res = self.resources.write().unwrap();
        if let Some(t) = res.textures.remove(texture) {
            res.retired_textures.push(t);
        }
    }

    fn destroy_texture_view(&mut self, view: TextureViewHandle) {
        let mut res = self.resources.write().unwrap();
        if let Some(v) = res.views.remove(view) {
            res.retired_views.push(v);
        }
    }

    fn create_sampler(&mut self, desc: &SamplerDescriptor<'_>) -> SamplerHandle {
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(desc.label),
            address_mode_u: convert::address_mode(desc.address_mode),
            address_mode_v: convert::address_mode(desc.address_mode),
            address_mode_w: convert::address_mode(desc.address_mode),
            mag_filter: convert::filter_mode(desc.mag_filter),
            min_filter: convert::filter_mode(desc.min_filter),
            mipmap_filter: convert::filter_mode(desc.mipmap_filter),
            compare: desc.compare.map(convert::compare_func),
            ..Default::default()
        });
        self.resources.write().unwrap().samplers.insert(Arc::new(sampler))
    }

    fn create_shader_wgsl(&mut self, label: &str, wgsl: &str) -> Result<ShaderHandle, RhiError> {
        self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        if let Some(err) = pollster::block_on(self.device.pop_error_scope()) {
            log::warn!("WGSL shader '{label}' validation failed: {err}");
            return Err(RhiError::ShaderCompile(err.to_string()));
        }
        Ok(self.resources.write().unwrap().shaders.insert(Arc::new(module)))
    }

    fn create_bind_group_layout(
        &mut self,
        label: &str,
        entries: &[BindGroupLayoutEntry],
    ) -> BindGroupLayoutHandle {
        let wgpu_entries: Vec<wgpu::BindGroupLayoutEntry> = entries
            .iter()
            .map(|e| wgpu::BindGroupLayoutEntry {
                binding: e.binding,
                visibility: convert::shader_stages(e.visibility),
                ty: match e.kind {
                    BindingKind::UniformBuffer => wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    BindingKind::StorageBuffer { read_only } => wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    BindingKind::SampledTexture {
                        dimension,
                        filterable,
                    } => wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable },
                        view_dimension: convert::view_dimension(dimension),
                        multisampled: false,
                    },
                    BindingKind::DepthTexture { dimension } => wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: convert::view_dimension(dimension),
                        multisampled: false,
                    },
                    BindingKind::StorageTexture { format, dimension } => {
                        wgpu::BindingType::StorageTexture {
                            access: wgpu::StorageTextureAccess::WriteOnly,
                            format: convert::texture_format(format),
                            view_dimension: convert::view_dimension(dimension),
                        }
                    }
                    BindingKind::Sampler { comparison } => wgpu::BindingType::Sampler(if comparison {
                        wgpu::SamplerBindingType::Comparison
                    } else {
                        wgpu::SamplerBindingType::Filtering
                    }),
                },
                count: None,
            })
            .collect();

        let bgl = self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &wgpu_entries,
        });
        self.resources.write().unwrap().bg_layouts.insert(Arc::new(bgl))
    }

    fn create_bind_group(
        &mut self,
        label: &str,
        layout: BindGroupLayoutHandle,
        entries: &[BindGroupEntry],
    ) -> BindGroupHandle {
        let res = self.resources.read().unwrap();
        let wgpu_layout = &res.bg_layouts[layout];
        let wgpu_entries: Vec<wgpu::BindGroupEntry<'_>> = entries
            .iter()
            .map(|e| wgpu::BindGroupEntry {
                binding: e.binding,
                resource: match e.resource {
                    BindingResource::Buffer {
                        buffer,
                        offset,
                        size,
                    } => wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &res.buffers[buffer],
                        offset,
                        size: size.and_then(std::num::NonZeroU64::new),
                    }),
                    BindingResource::TextureView(v) => {
                        wgpu::BindingResource::TextureView(&res.views[v])
                    }
                    BindingResource::Sampler(s) => {
                        wgpu::BindingResource::Sampler(&res.samplers[s])
                    }
                },
            })
            .collect();

        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: wgpu_layout,
            entries: &wgpu_entries,
        });
        drop(res);
        self.resources.write().unwrap().bind_groups.insert(Arc::new(bg))
    }

    fn destroy_bind_group(&mut self, bg: BindGroupHandle) {
        let mut res = self.resources.write().unwrap();
        if let Some(b) = res.bind_groups.remove(bg) {
            res.retired_bind_groups.push(b);
        }
    }

    fn create_render_pipeline(&mut self, desc: &RenderPipelineDescriptor<'_>) -> RenderPipelineHandle {
        let res = self.resources.read().unwrap();
        let layouts: Vec<&wgpu::BindGroupLayout> = desc
            .layouts
            .iter()
            .map(|l| &*res.bg_layouts[*l])
            .collect();
        let pipeline_layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(desc.label),
                bind_group_layouts: &layouts,
                push_constant_ranges: &[],
            });

        let owned_attrs: Vec<Vec<wgpu::VertexAttribute>> = desc
            .vertex_buffers
            .iter()
            .map(|vb| {
                vb.attributes
                    .iter()
                    .map(|a| wgpu::VertexAttribute {
                        format: convert::vertex_format(a.format),
                        offset: a.offset,
                        shader_location: a.location,
                    })
                    .collect()
            })
            .collect();

        let buffers: Vec<wgpu::VertexBufferLayout<'_>> = desc
            .vertex_buffers
            .iter()
            .enumerate()
            .map(|(i, vb)| wgpu::VertexBufferLayout {
                array_stride: vb.array_stride,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &owned_attrs[i],
            })
            .collect();

        let targets: Vec<Option<wgpu::ColorTargetState>> = desc
            .color_targets
            .iter()
            .map(|t| {
                Some(wgpu::ColorTargetState {
                    format: convert::texture_format(t.format),
                    blend: convert::blend_state(t.blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })
            })
            .collect();

        let vs = &res.shaders[desc.vertex_shader];
        let frag_state = desc.fragment_shader.map(|fs| wgpu::FragmentState {
            module: &res.shaders[fs],
            entry_point: desc.fragment_entry,
            compilation_options: Default::default(),
            targets: &targets,
        });

        let rp = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(desc.label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: vs,
                entry_point: Some(desc.vertex_entry),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            fragment: frag_state,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: convert::cull_mode(desc.cull_mode),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: desc.depth_stencil.map(|ds| wgpu::DepthStencilState {
                format: convert::texture_format(ds.format),
                depth_write_enabled: ds.depth_write,
                depth_compare: convert::compare_func(ds.depth_compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        drop(res);
        self.resources.write().unwrap().render_pipelines.insert(Arc::new(rp))
    }

    fn create_compute_pipeline(
        &mut self,
        desc: &ComputePipelineDescriptor<'_>,
    ) -> ComputePipelineHandle {
        let res = self.resources.read().unwrap();
        let layouts: Vec<&wgpu::BindGroupLayout> = desc
            .layouts
            .iter()
            .map(|l| &*res.bg_layouts[*l])
            .collect();
        let pipeline_layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(desc.label),
                bind_group_layouts: &layouts,
                push_constant_ranges: &[],
            });
        let cp = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(desc.label),
                layout: Some(&pipeline_layout),
                module: &res.shaders[desc.shader],
                entry_point: Some(desc.entry_point),
                compilation_options: Default::default(),
                cache: None,
            });
        drop(res);
        self.resources.write().unwrap().compute_pipelines.insert(Arc::new(cp))
    }

    fn acquire_surface_view(&mut self) -> Result<TextureViewHandle, RhiError> {
        let frame_res = self.surface.get_current_texture();
        let frame = match frame_res {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Outdated) | Err(wgpu::SurfaceError::Lost) => {
                log::warn!("Surface lost or outdated, reconfiguring surface...");
                self.surface.configure(&self.device, &self.surface_config);
                self.surface
                    .get_current_texture()
                    .map_err(|e| RhiError::Surface(e.to_string()))?
            }
            Err(wgpu::SurfaceError::Timeout) => {
                return Err(RhiError::Surface("Surface acquire timed out".into()));
            }
            Err(wgpu::SurfaceError::OutOfMemory) => {
                return Err(RhiError::Surface("Surface out of memory".into()));
            }
            Err(e) => return Err(RhiError::Surface(e.to_string())),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let handle = self.resources.write().unwrap().views.insert(Arc::new(view));
        self.pending_surface_frame = Some((handle, frame));
        Ok(handle)
    }

    fn create_command_encoder(&mut self, label: &str) -> Box<dyn RhiCommandEncoder> {
        let encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        Box::new(WgpuCommandEncoder {
            encoder: Some(encoder),
            resources: Arc::clone(&self.resources),
        })
    }

    fn submit_and_present(
        &mut self,
        encoder: Box<dyn RhiCommandEncoder>,
        surface_view: TextureViewHandle,
    ) {
        let wgpu_enc = encoder
            .into_any()
            .downcast::<WgpuCommandEncoder>()
            .expect("RhiCommandEncoder did not originate from WgpuRhiDevice");
        let cmd = wgpu_enc.into_command_buffer();
        self.queue.submit(std::iter::once(cmd));
        if let Some((handle, frame)) = self.pending_surface_frame.take() {
            if handle == surface_view {
                self.resources.write().unwrap().views.remove(handle);
                frame.present();
            }
        }
        let mut res = self.resources.write().unwrap();
        res.retired_bind_groups.clear();
        res.retired_views.clear();
        res.retired_textures.clear();
        res.retired_buffers.clear();
    }
}
