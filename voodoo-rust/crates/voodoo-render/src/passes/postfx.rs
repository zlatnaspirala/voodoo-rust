use crate::gpu_types::GpuPostFxUniforms;
use bytemuck::bytes_of;
use voodoo_rhi::*;

pub struct PostFxPass {
    bgl: BindGroupLayoutHandle,
    pipeline: RenderPipelineHandle,
    fxaa_bgl: BindGroupLayoutHandle,
    fxaa_pipeline: RenderPipelineHandle,
    uniform_buf: BufferHandle,
    sampler: SamplerHandle,
}

impl PostFxPass {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let caps = rhi.caps();
        let bgl = rhi.create_bind_group_layout(
            "PostFxBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
            ],
        );
        let shader = rhi
            .create_shader_wgsl("postfx", include_str!("../shaders/postfx_bloom_tonemap.wgsl"))
            .expect("postfx_bloom_tonemap.wgsl");
        let pipeline = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "PostFxPipeline",
            layouts: &[bgl],
            vertex_shader: shader,
            vertex_entry: "vs_fullscreen",
            fragment_shader: Some(shader),
            fragment_entry: Some("fs_postfx"),
            vertex_buffers: &[],
            color_targets: &[ColorTargetDesc {
                format: caps.surface_format,
                blend: BlendMode::Opaque,
            }],
            depth_stencil: None,
            cull_mode: CullMode::None,
        });

        let fxaa_bgl = rhi.create_bind_group_layout(
            "PostFxFxaaBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
            ],
        );
        let fxaa_shader = rhi
            .create_shader_wgsl("postfx_fxaa", include_str!("../shaders/postfx_fxaa.wgsl"))
            .expect("postfx_fxaa.wgsl");
        let fxaa_pipeline = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "PostFxFxaaPipeline",
            layouts: &[fxaa_bgl],
            vertex_shader: fxaa_shader,
            vertex_entry: "vs_fullscreen",
            fragment_shader: Some(fxaa_shader),
            fragment_entry: Some("fs_fxaa"),
            vertex_buffers: &[],
            color_targets: &[ColorTargetDesc {
                format: caps.surface_format,
                blend: BlendMode::Opaque,
            }],
            depth_stencil: None,
            cull_mode: CullMode::None,
        });

        let uniform_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "PostFxUniforms",
                size: std::mem::size_of::<GpuPostFxUniforms>() as u64,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );
        let sampler = rhi.create_sampler(&SamplerDescriptor {
            label: "PostFxLinearSampler",
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            address_mode: AddressMode::ClampToEdge,
            compare: None,
        });

        Self {
            bgl,
            pipeline,
            fxaa_bgl,
            fxaa_pipeline,
            uniform_buf,
            sampler,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        hdr_view: TextureViewHandle,
        motion_view: TextureViewHandle,
        ldr_view: TextureViewHandle,
        surface_view: TextureViewHandle,
        width: u32,
        height: u32,
        bloom_strength: f32,
        exposure: f32,
        motion_blur_strength: f32,
        enable_postfx: bool,
        enable_bloom: bool,
        enable_fxaa: bool,
        enable_motion_blur: bool,
    ) {
        let u = GpuPostFxUniforms {
            screen_bloom_exposure_gamma: [width as f32, height as f32, bloom_strength, exposure],
            flags: [
                enable_bloom as u32,
                enable_fxaa as u32,
                enable_motion_blur as u32,
                enable_postfx as u32,
            ],
            motion_params: [motion_blur_strength, 0.0, 0.0, 0.0],
        };
        rhi.write_buffer(self.uniform_buf, 0, bytes_of(&u));

        let run_fxaa = enable_postfx && enable_fxaa;
        let stage1_target = if run_fxaa { ldr_view } else { surface_view };

        let bg = rhi.create_bind_group(
            "PostFxBG",
            self.bgl,
            &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::Buffer {
                        buffer: self.uniform_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(hdr_view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Sampler(self.sampler),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::TextureView(motion_view),
                },
            ],
        );

        let color_attachments = [ColorAttachment {
            view: stage1_target,
            load: LoadOp::Clear([0.0, 0.0, 0.0, 1.0]),
            store: true,
        }];
        {
            let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                label: "PostFxMotionBlurBloomAgX",
                color_attachments: &color_attachments,
                depth_attachment: None,
            });
            rp.set_pipeline(self.pipeline);
            rp.set_bind_group(0, bg);
            rp.draw(3, 1, 0, 0);
        }
        rhi.destroy_bind_group(bg);

        if run_fxaa {
            let fxaa_bg = rhi.create_bind_group(
                "PostFxFxaaBG",
                self.fxaa_bgl,
                &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::Buffer {
                            buffer: self.uniform_buf,
                            offset: 0,
                            size: None,
                        },
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::TextureView(ldr_view),
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: BindingResource::Sampler(self.sampler),
                    },
                ],
            );
            let fxaa_attachments = [ColorAttachment {
                view: surface_view,
                load: LoadOp::Clear([0.0, 0.0, 0.0, 1.0]),
                store: true,
            }];
            {
                let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: "PostFxFXAA",
                    color_attachments: &fxaa_attachments,
                    depth_attachment: None,
                });
                rp.set_pipeline(self.fxaa_pipeline);
                rp.set_bind_group(0, fxaa_bg);
                rp.draw(3, 1, 0, 0);
            }
            rhi.destroy_bind_group(fxaa_bg);
        }
    }
}
