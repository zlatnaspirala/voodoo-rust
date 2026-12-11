use crate::gpu_types::GpuWaterUniforms;
use bytemuck::bytes_of;
use voodoo_core::WaterPlaneData;
use voodoo_rhi::*;

pub struct ReflectionPass {
    ssr_bgl: BindGroupLayoutHandle,
    ssr_pipe: ComputePipelineHandle,

    water_bgl: BindGroupLayoutHandle,
    water_pipe: RenderPipelineHandle,
    water_uniform_buf: BufferHandle,
    water_sampler: SamplerHandle,
    pub planar_tex: Option<TextureHandle>,
    pub planar_view: Option<TextureViewHandle>,
}

impl ReflectionPass {
    pub fn new(rhi: &mut dyn RhiDevice, width: u32, height: u32) -> Self {
        let ssr_bgl = rhi.create_bind_group_layout(
            "SsrHiZBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::DepthTexture {
                        dimension: TextureDimension::D2,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 5,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 6,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 7,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 8,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::StorageTexture {
                        format: TextureFormat::Rgba16Float,
                        dimension: TextureDimension::D2,
                    },
                },
            ],
        );

        let ssr_shader = rhi
            .create_shader_wgsl("ssr_hiz", include_str!("../shaders/ssr_hiz.wgsl"))
            .expect("ssr_hiz.wgsl");
        let ssr_pipe = rhi.create_compute_pipeline(&ComputePipelineDescriptor {
            label: "SsrHiZPipeline",
            layouts: &[ssr_bgl],
            shader: ssr_shader,
            entry_point: "cs_ssr_hiz",
        });

        let water_bgl = rhi.create_bind_group_layout(
            "WaterPlanarBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX | ShaderStages::FRAGMENT,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::VERTEX | ShaderStages::FRAGMENT,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
            ],
        );
        let water_shader = rhi
            .create_shader_wgsl("water_planar", include_str!("../shaders/water_planar.wgsl"))
            .expect("water_planar.wgsl");
        let water_pipe = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "WaterPlanarPipeline",
            layouts: &[water_bgl],
            vertex_shader: water_shader,
            vertex_entry: "vs_water",
            fragment_shader: Some(water_shader),
            fragment_entry: Some("fs_water"),
            vertex_buffers: &[],
            color_targets: &[ColorTargetDesc {
                format: TextureFormat::Rgba16Float,
                blend: BlendMode::Alpha,
            }],
            depth_stencil: Some(DepthStencilDesc {
                format: TextureFormat::Depth32Float,
                depth_write: false,
                depth_compare: CompareFunction::LessEqual,
            }),
            cull_mode: CullMode::None,
        });

        let water_uniform_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "WaterUniforms",
                size: std::mem::size_of::<GpuWaterUniforms>() as u64,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );
        let water_sampler = rhi.create_sampler(&SamplerDescriptor {
            label: "WaterSampler",
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            address_mode: AddressMode::ClampToEdge,
            compare: None,
        });

        Self {
            ssr_bgl,
            ssr_pipe,
            water_bgl,
            water_pipe,
            water_uniform_buf,
            water_sampler,
            planar_tex: None,
            planar_view: None,
        }
    }

    fn create_planar_target(
        rhi: &mut dyn RhiDevice,
        width: u32,
        height: u32,
    ) -> (TextureHandle, TextureViewHandle) {
        let tex = rhi.create_texture(&TextureDescriptor {
            label: "PlanarReflectionTex",
            width: (width / 2).max(1),
            height: (height / 2).max(1),
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2,
        });
        let view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "PlanarReflectionView",
            texture: tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });
        (tex, view)
    }

    /// Allocates the half-resolution water reflection target only when a scene needs water.
    pub fn ensure_planar_target(
        &mut self,
        rhi: &mut dyn RhiDevice,
        width: u32,
        height: u32,
    ) {
        if self.planar_view.is_some() {
            return;
        }
        let (texture, view) = Self::create_planar_target(rhi, width, height);
        self.planar_tex = Some(texture);
        self.planar_view = Some(view);
    }

    pub fn resize(&mut self, rhi: &mut dyn RhiDevice, width: u32, height: u32) {
        if self.planar_view.is_none() {
            return;
        }
        if let Some(view) = self.planar_view.take() {
            rhi.destroy_texture_view(view);
        }
        if let Some(texture) = self.planar_tex.take() {
            rhi.destroy_texture(texture);
        }
        let (texture, view) = Self::create_planar_target(rhi, width, height);
        self.planar_tex = Some(texture);
        self.planar_view = Some(view);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute_ssr(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        cam_buf: BufferHandle,
        probes_buf: BufferHandle,
        depth_view: TextureViewHandle,
        hiz_view: TextureViewHandle,
        normal_rough_view: TextureViewHandle,
        motion_view: TextureViewHandle,
        scene_hdr_view: TextureViewHandle,
        history_ssr_view: TextureViewHandle,
        ssr_out_view: TextureViewHandle,
        width: u32,
        height: u32,
    ) {
        let bg = rhi.create_bind_group(
            "SsrHiZBG",
            self.ssr_bgl,
            &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::Buffer {
                        buffer: cam_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Buffer {
                        buffer: probes_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(depth_view),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::TextureView(hiz_view),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::TextureView(normal_rough_view),
                },
                BindGroupEntry {
                    binding: 5,
                    resource: BindingResource::TextureView(motion_view),
                },
                BindGroupEntry {
                    binding: 6,
                    resource: BindingResource::TextureView(scene_hdr_view),
                },
                BindGroupEntry {
                    binding: 7,
                    resource: BindingResource::TextureView(history_ssr_view),
                },
                BindGroupEntry {
                    binding: 8,
                    resource: BindingResource::TextureView(ssr_out_view),
                },
            ],
        );
        {
            let mut cp = encoder.begin_compute_pass("HiZStochasticSSR");
            cp.set_pipeline(self.ssr_pipe);
            cp.set_bind_group(0, bg);
            cp.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        }
        rhi.destroy_bind_group(bg);
    }

    pub fn execute_planar_water(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        cam_buf: BufferHandle,
        water: &WaterPlaneData,
        target_hdr_view: TextureViewHandle,
        depth_view: TextureViewHandle,
    ) {
        if !water.enabled {
            return;
        }
        let Some(planar_view) = self.planar_view else {
            return;
        };
        // Clear planar reflection buffer with horizon sky gradient until mirrored pass populates it
        let clear_attachments = [ColorAttachment {
            view: planar_view,
            load: LoadOp::Clear([0.24, 0.36, 0.56, 1.0]),
            store: true,
        }];
        {
            let _rp = encoder.begin_render_pass(&RenderPassDescriptor {
                label: "PlanarWaterClear",
                color_attachments: &clear_attachments,
                depth_attachment: None,
            });
        }

        let u = GpuWaterUniforms {
            plane_height_size_scale_speed: [
                water.height,
                water.size,
                water.wave_scale,
                water.wave_speed,
            ],
            shallow_color_dist: [
                water.shallow_color.x,
                water.shallow_color.y,
                water.shallow_color.z,
                water.distortion,
            ],
            deep_color_enabled: [water.deep_color.x, water.deep_color.y, water.deep_color.z, 1.0],
        };
        rhi.write_buffer(self.water_uniform_buf, 0, bytes_of(&u));

        let bg = rhi.create_bind_group(
            "WaterPlanarBG",
            self.water_bgl,
            &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::Buffer {
                        buffer: cam_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Buffer {
                        buffer: self.water_uniform_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(planar_view),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Sampler(self.water_sampler),
                },
            ],
        );

        let water_attachments = [ColorAttachment {
            view: target_hdr_view,
            load: LoadOp::Load,
            store: true,
        }];
        {
            let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                label: "WaterPlanarPass",
                color_attachments: &water_attachments,
                depth_attachment: Some(DepthAttachment {
                    view: depth_view,
                    depth_load: LoadOp::Load,
                    depth_store: true,
                }),
            });
            rp.set_pipeline(self.water_pipe);
            rp.set_bind_group(0, bg);
            rp.draw(6, 1, 0, 0);
        }
        rhi.destroy_bind_group(bg);
    }
}
