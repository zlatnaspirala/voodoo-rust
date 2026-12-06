use crate::gpu_types::GpuPostFxUniforms;
use bytemuck::bytes_of;
use voodoo_rhi::*;

pub struct PostFxPass {
    bgl: BindGroupLayoutHandle,
    pipeline: RenderPipelineHandle,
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
            uniform_buf,
            sampler,
        }
    }

    pub fn execute(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        hdr_view: TextureViewHandle,
        surface_view: TextureViewHandle,
        width: u32,
        height: u32,
        bloom_strength: f32,
        exposure: f32,
        enable_bloom: bool,
    ) {
        let u = GpuPostFxUniforms {
            screen_bloom_exposure_gamma: [width as f32, height as f32, bloom_strength, exposure],
            flags: [enable_bloom as u32, 0, 0, 0],
        };
        rhi.write_buffer(self.uniform_buf, 0, bytes_of(&u));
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
            ],
        );

        let color_attachments = [ColorAttachment {
            view: surface_view,
            load: LoadOp::Clear([0.0, 0.0, 0.0, 1.0]),
            store: true,
        }];
        {
            let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                label: "PostFxBloomAgX",
                color_attachments: &color_attachments,
                depth_attachment: None,
            });
            rp.set_pipeline(self.pipeline);
            rp.set_bind_group(0, bg);
            rp.draw(3, 1, 0, 0);
        }
        rhi.destroy_bind_group(bg);
    }
}
