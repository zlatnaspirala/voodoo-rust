use voodoo_gltf::PackedVertex;
use voodoo_rhi::*;

pub struct PrePass {
    pub bgl: BindGroupLayoutHandle,
    pub pipeline: RenderPipelineHandle,
}

impl PrePass {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let bgl = rhi.create_bind_group_layout(
            "PrePassBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX | ShaderStages::FRAGMENT,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 5,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 6,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 7,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
            ],
        );

        let shader = rhi
            .create_shader_wgsl("prepass", include_str!("../shaders/prepass.wgsl"))
            .expect("prepass.wgsl compile");

        let attrs = [
            VertexAttributeDesc {
                location: 0,
                offset: 0,
                format: VertexFormat::Float32x3,
            },
            VertexAttributeDesc {
                location: 1,
                offset: 12,
                format: VertexFormat::Float32x3,
            },
            VertexAttributeDesc {
                location: 2,
                offset: 24,
                format: VertexFormat::Float32x4,
            },
            VertexAttributeDesc {
                location: 3,
                offset: 40,
                format: VertexFormat::Float32x2,
            },
        ];

        let pipeline = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "PrePassPipeline",
            layouts: &[bgl],
            vertex_shader: shader,
            vertex_entry: "vs_main",
            fragment_shader: Some(shader),
            fragment_entry: Some("fs_main"),
            vertex_buffers: &[VertexBufferLayoutDesc {
                array_stride: std::mem::size_of::<PackedVertex>() as u64,
                attributes: &attrs,
            }],
            color_targets: &[
                ColorTargetDesc {
                    format: TextureFormat::Rgba16Float,
                    blend: BlendMode::Opaque,
                },
                ColorTargetDesc {
                    format: TextureFormat::Rg16Float,
                    blend: BlendMode::Opaque,
                },
            ],
            depth_stencil: Some(DepthStencilDesc {
                format: TextureFormat::Depth32Float,
                depth_write: true,
                depth_compare: CompareFunction::Less,
            }),
            cull_mode: CullMode::Back,
        });

        Self { bgl, pipeline }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        cam_buf: BufferHandle,
        instances_buf: BufferHandle,
        visible_indices_buf: BufferHandle,
        materials_buf: BufferHandle,
        vertex_buf: BufferHandle,
        sprite_atlas_view: TextureViewHandle,
        material_atlas_view: TextureViewHandle,
        material_atlas_sampler: SamplerHandle,
        index_buf: BufferHandle,
        indirect_buf: BufferHandle,
        draw_count_buf: BufferHandle,
        _instance_count: u32,
        draw_capacity: u32,
        normal_rough_view: TextureViewHandle,
        motion_view: TextureViewHandle,
        depth_view: TextureViewHandle,
    ) {
        let bg = rhi.create_bind_group(
            "PrePassBG",
            self.bgl,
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
                        buffer: instances_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Buffer {
                        buffer: visible_indices_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Buffer {
                        buffer: materials_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::Buffer {
                        buffer: vertex_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 5,
                    resource: BindingResource::TextureView(sprite_atlas_view),
                },
                BindGroupEntry {
                    binding: 6,
                    resource: BindingResource::TextureView(material_atlas_view),
                },
                BindGroupEntry {
                    binding: 7,
                    resource: BindingResource::Sampler(material_atlas_sampler),
                },
            ],
        );

        let caps = rhi.caps();
        let color_attachments = [
            ColorAttachment {
                view: normal_rough_view,
                load: LoadOp::Clear([0.5, 0.5, 0.5, 0.0]),
                store: true,
            },
            ColorAttachment {
                view: motion_view,
                load: LoadOp::Clear([0.0, 0.0, 0.0, 0.0]),
                store: true,
            },
        ];
        {
            let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                label: "DepthNormalMotionPrePass",
                color_attachments: &color_attachments,
                depth_attachment: Some(DepthAttachment {
                    view: depth_view,
                    depth_load: LoadOp::Clear(1.0),
                    depth_store: true,
                }),
            });
            if draw_capacity > 0 {
                rp.set_pipeline(self.pipeline);
                rp.set_bind_group(0, bg);
                rp.set_vertex_buffer(0, vertex_buf, 0);
                rp.set_index_buffer_u32(index_buf, 0);
                if caps.multi_draw_indirect {
                    rp.multi_draw_indexed_indirect_count(
                        indirect_buf,
                        0,
                        draw_count_buf,
                        0,
                        draw_capacity,
                    );
                } else {
                    let stride = std::mem::size_of::<DrawIndexedIndirectArgs>() as u64;
                    for i in 0..draw_capacity {
                        rp.draw_indexed_indirect(indirect_buf, i as u64 * stride);
                    }
                }
            }
        }
        rhi.destroy_bind_group(bg);
    }
}
