use crate::convert;
use voodoo_rhi::*;
use slotmap::SlotMap;
use wgpu::util::DeviceExt;

#[derive(Clone, Default)]
struct WgpuResources {
    buffers: SlotMap<BufferHandle, wgpu::Buffer>,
    textures: SlotMap<TextureHandle, wgpu::Texture>,
    views: SlotMap<TextureViewHandle, wgpu::TextureView>,
    samplers: SlotMap<SamplerHandle, wgpu::Sampler>,
    shaders: SlotMap<ShaderHandle, wgpu::ShaderModule>,
    bg_layouts: SlotMap<BindGroupLayoutHandle, wgpu::BindGroupLayout>,
    bind_groups: SlotMap<BindGroupHandle, wgpu::BindGroup>,
    render_pipelines: SlotMap<RenderPipelineHandle, wgpu::RenderPipeline>,
    compute_pipelines: SlotMap<ComputePipelineHandle, wgpu::ComputePipeline>,
}

pub struct WgpuRhiDevice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    caps: DeviceCaps,
    resources: WgpuResources,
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
        // Notice: SurfaceTarget is consumed once; on desktop/mobile `Arc<Window>` is cloneable via Window handle,
        // so probing `Backends::PRIMARY | Backends::GL` in a single Instance cleanly ranks Vulkan/Metal/DX12
        // ahead of OpenGL ES 3 / WebGL2 while still guaranteeing an automatic fallback adapter on Android TV
        // boxes or Raspberry Pi boards lacking full Vulkan drivers.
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
            resources: WgpuResources::default(),
            pending_surface_frame: None,
        })
    }
}

struct WgpuCommandEncoder {
    encoder: Option<wgpu::CommandEncoder>,
    resources: WgpuResources,
}

impl WgpuCommandEncoder {
    fn into_command_buffer(mut self) -> wgpu::CommandBuffer {
        self.encoder.take().expect("encoder already finished").finish()
    }
}

struct WgpuRenderPass<'a> {
    pass: wgpu::RenderPass<'a>,
    resources: &'a WgpuResources,
}

impl<'a> RhiRenderPass for WgpuRenderPass<'a> {
    fn set_pipeline(&mut self, pipeline: RenderPipelineHandle) {
        if let Some(p) = self.resources.render_pipelines.get(pipeline) {
            self.pass.set_pipeline(p);
        }
    }

    fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle) {
        if let Some(bg) = self.resources.bind_groups.get(bind_group) {
            self.pass.set_bind_group(index, bg, &[]);
        }
    }

    fn set_vertex_buffer(&mut self, slot: u32, buffer: BufferHandle, offset: u64) {
        if let Some(buf) = self.resources.buffers.get(buffer) {
            self.pass.set_vertex_buffer(slot, buf.slice(offset..));
        }
    }

    fn set_index_buffer_u32(&mut self, buffer: BufferHandle, offset: u64) {
        if let Some(buf) = self.resources.buffers.get(buffer) {
            self.pass
                .set_index_buffer(buf.slice(offset..), wgpu::IndexFormat::Uint32);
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
        if let Some(buf) = self.resources.buffers.get(indirect_buffer) {
            self.pass.draw_indexed_indirect(buf, indirect_offset);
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
        if let (Some(ib), Some(cb)) = (
            self.resources.buffers.get(indirect_buffer),
            self.resources.buffers.get(count_buffer),
        ) {
            self.pass
                .multi_draw_indexed_indirect_count(ib, indirect_offset, cb, count_offset, max_count);
        }
    }
}

struct WgpuComputePass<'a> {
    pass: wgpu::ComputePass<'a>,
    resources: &'a WgpuResources,
}

impl<'a> RhiComputePass for WgpuComputePass<'a> {
    fn set_pipeline(&mut self, pipeline: ComputePipelineHandle) {
        if let Some(p) = self.resources.compute_pipelines.get(pipeline) {
            self.pass.set_pipeline(p);
        }
    }

    fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle) {
        if let Some(bg) = self.resources.bind_groups.get(bind_group) {
            self.pass.set_bind_group(index, bg, &[]);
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
        let color_attachments: Vec<Option<wgpu::RenderPassColorAttachment<'a>>> = desc
            .color_attachments
            .iter()
            .map(|att| {
                self.resources.views.get(att.view).map(|view| {
                    wgpu::RenderPassColorAttachment {
                        view,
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
            self.resources
                .views
                .get(da.view)
                .map(|view| wgpu::RenderPassDepthStencilAttachment {
                    view,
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
                })
        });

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
            resources: &self.resources,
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
            resources: &self.resources,
        })
    }

    fn clear_buffer(&mut self, buffer: BufferHandle, offset: u64, size: Option<u64>) {
        if let (Some(enc), Some(buf)) = (self.encoder.as_mut(), self.resources.buffers.get(buffer)) {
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
        if let (Some(enc), Some(s), Some(d)) = (
            self.encoder.as_mut(),
            self.resources.buffers.get(src),
            self.resources.buffers.get(dst),
        ) {
            enc.copy_buffer_to_buffer(s, src_offset, d, dst_offset, size);
        }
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
        let buf = match initial_data {
            Some(bytes) => self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(desc.label),
                contents: bytes,
                usage: convert::buffer_usage(desc.usage),
            }),
            None => self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(desc.label),
                size: desc.size.max(16),
                usage: convert::buffer_usage(desc.usage),
                mapped_at_creation: false,
            }),
        };
        self.resources.buffers.insert(buf)
    }

    fn write_buffer(&mut self, buffer: BufferHandle, offset: u64, data: &[u8]) {
        if let Some(buf) = self.resources.buffers.get(buffer) {
            self.queue.write_buffer(buf, offset, data);
        }
    }

    fn destroy_buffer(&mut self, buffer: BufferHandle) {
        self.resources.buffers.remove(buffer);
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
        self.resources.textures.insert(tex)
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
        if let Some(tex) = self.resources.textures.get(texture) {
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

    fn create_texture_view(&mut self, desc: &TextureViewDescriptor<'_>) -> TextureViewHandle {
        let tex = &self.resources.textures[desc.texture];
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
        self.resources.views.insert(view)
    }

    fn destroy_texture(&mut self, texture: TextureHandle) {
        self.resources.textures.remove(texture);
    }

    fn destroy_texture_view(&mut self, view: TextureViewHandle) {
        self.resources.views.remove(view);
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
        self.resources.samplers.insert(sampler)
    }

    fn create_shader_wgsl(&mut self, label: &str, wgsl: &str) -> Result<ShaderHandle, RhiError> {
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        Ok(self.resources.shaders.insert(module))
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
        self.resources.bg_layouts.insert(bgl)
    }

    fn create_bind_group(
        &mut self,
        label: &str,
        layout: BindGroupLayoutHandle,
        entries: &[BindGroupEntry],
    ) -> BindGroupHandle {
        let wgpu_layout = &self.resources.bg_layouts[layout];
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
                        buffer: &self.resources.buffers[buffer],
                        offset,
                        size: size.and_then(std::num::NonZeroU64::new),
                    }),
                    BindingResource::TextureView(v) => {
                        wgpu::BindingResource::TextureView(&self.resources.views[v])
                    }
                    BindingResource::Sampler(s) => {
                        wgpu::BindingResource::Sampler(&self.resources.samplers[s])
                    }
                },
            })
            .collect();

        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: wgpu_layout,
            entries: &wgpu_entries,
        });
        self.resources.bind_groups.insert(bg)
    }

    fn destroy_bind_group(&mut self, bg: BindGroupHandle) {
        self.resources.bind_groups.remove(bg);
    }

    fn create_render_pipeline(&mut self, desc: &RenderPipelineDescriptor<'_>) -> RenderPipelineHandle {
        let layouts: Vec<&wgpu::BindGroupLayout> = desc
            .layouts
            .iter()
            .map(|l| &self.resources.bg_layouts[*l])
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

        let vs = &self.resources.shaders[desc.vertex_shader];
        let frag_state = desc.fragment_shader.map(|fs| wgpu::FragmentState {
            module: &self.resources.shaders[fs],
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
        self.resources.render_pipelines.insert(rp)
    }

    fn create_compute_pipeline(
        &mut self,
        desc: &ComputePipelineDescriptor<'_>,
    ) -> ComputePipelineHandle {
        let layouts: Vec<&wgpu::BindGroupLayout> = desc
            .layouts
            .iter()
            .map(|l| &self.resources.bg_layouts[*l])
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
                module: &self.resources.shaders[desc.shader],
                entry_point: Some(desc.entry_point),
                compilation_options: Default::default(),
                cache: None,
            });
        self.resources.compute_pipelines.insert(cp)
    }

    fn acquire_surface_view(&mut self) -> Result<TextureViewHandle, RhiError> {
        let frame = self
            .surface
            .get_current_texture()
            .map_err(|e| RhiError::Surface(e.to_string()))?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let handle = self.resources.views.insert(view);
        self.pending_surface_frame = Some((handle, frame));
        Ok(handle)
    }

    fn create_command_encoder(&mut self, label: &str) -> Box<dyn RhiCommandEncoder> {
        let encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        Box::new(WgpuCommandEncoder {
            encoder: Some(encoder),
            resources: self.resources.clone(),
        })
    }

    fn submit_and_present(
        &mut self,
        encoder: Box<dyn RhiCommandEncoder>,
        surface_view: TextureViewHandle,
    ) {
        // Safety/Downcast: WgpuRhiDevice only accepts encoders it created.
        let raw = Box::into_raw(encoder) as *mut WgpuCommandEncoder;
        let wgpu_enc = unsafe { Box::from_raw(raw) };
        let cmd = wgpu_enc.into_command_buffer();
        self.queue.submit(std::iter::once(cmd));
        if let Some((handle, frame)) = self.pending_surface_frame.take() {
            if handle == surface_view {
                self.resources.views.remove(handle);
                frame.present();
            }
        }
    }
}
