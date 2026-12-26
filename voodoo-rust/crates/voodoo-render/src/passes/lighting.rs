use bytemuck::{Pod, Zeroable, bytes_of};
use voodoo_gltf::PackedVertex;
use voodoo_rhi::*;

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct ClusterHeader {
    light_count: u32,
    _pad: [u32; 3],
}

pub struct LightingPass {
    cluster_bgl: BindGroupLayoutHandle,
    cluster_pipe: ComputePipelineHandle,
    cluster_header_buf: BufferHandle,
    pub cluster_masks_buf: BufferHandle,

    forward_bgl: BindGroupLayoutHandle,
    forward_pipe: RenderPipelineHandle,
}

impl LightingPass {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let cluster_header_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "ClusterHeader",
                size: 16,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );
        // 16 * 9 * 24 = 3456 clusters * 16 bytes
        let cluster_masks_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "ClusterLightMasks",
                size: 16 * 9 * 24 * 16,
                usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
            },
            None,
        );

        let cluster_bgl = rhi.create_bind_group_layout(
            "ClusterCullBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::StorageBuffer { read_only: false },
                },
            ],
        );
        let cluster_shader = rhi
            .create_shader_wgsl("cluster_lights", include_str!("../shaders/cluster_lights.wgsl"))
            .expect("cluster_lights.wgsl");
        let cluster_pipe = rhi.create_compute_pipeline(&ComputePipelineDescriptor {
            label: "ClusterLightCull",
            layouts: &[cluster_bgl],
            shader: cluster_shader,
            entry_point: "cs_cluster_lights",
        });

        let forward_bgl = rhi.create_bind_group_layout(
            "ForwardPbrBGL",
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
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 5,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 6,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 7,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::DepthTexture {
                        dimension: TextureDimension::D2Array,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 8,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: true },
                },
                BindGroupLayoutEntry {
                    binding: 10,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 11,
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
                BindGroupLayoutEntry {
                    binding: 12,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 13,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 14,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
                BindGroupLayoutEntry {
                    binding: 15,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 16,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
                BindGroupLayoutEntry {
                    binding: 17,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 18,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
            ],
        );

        let forward_shader = rhi
            .create_shader_wgsl("forward_pbr", include_str!("../shaders/forward_pbr.wgsl"))
            .expect("forward_pbr.wgsl");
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
        let forward_pipe = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "ForwardPbrPipeline",
            layouts: &[forward_bgl],
            vertex_shader: forward_shader,
            vertex_entry: "vs_main",
            fragment_shader: Some(forward_shader),
            fragment_entry: Some("fs_main"),
            vertex_buffers: &[VertexBufferLayoutDesc {
                array_stride: std::mem::size_of::<PackedVertex>() as u64,
                attributes: &attrs,
            }],
            color_targets: &[ColorTargetDesc {
                format: TextureFormat::Rgba16Float,
                blend: BlendMode::Opaque,
            }],
            depth_stencil: Some(DepthStencilDesc {
                format: TextureFormat::Depth32Float,
                depth_write: false,
                depth_compare: CompareFunction::LessEqual,
            }),
            cull_mode: CullMode::Back,
        });

        Self {
            cluster_bgl,
            cluster_pipe,
            cluster_header_buf,
            cluster_masks_buf,
            forward_bgl,
            forward_pipe,
        }
    }

    pub fn execute_cluster_cull(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        cam_buf: BufferHandle,
        lights_buf: BufferHandle,
        light_count: u32,
    ) {
        let header = ClusterHeader {
            light_count,
            _pad: [0; 3],
        };
        rhi.write_buffer(self.cluster_header_buf, 0, bytes_of(&header));
        let bg = rhi.create_bind_group(
            "ClusterCullBG",
            self.cluster_bgl,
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
                        buffer: self.cluster_header_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Buffer {
                        buffer: lights_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Buffer {
                        buffer: self.cluster_masks_buf,
                        offset: 0,
                        size: None,
                    },
                },
            ],
        );
        {
            let mut cp = encoder.begin_compute_pass("ClusterLightCull");
            cp.set_pipeline(self.cluster_pipe);
            cp.set_bind_group(0, bg);
            cp.dispatch_workgroups(4, 3, 6);
        }
        rhi.destroy_bind_group(bg);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute_forward_pbr(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        cam_buf: BufferHandle,
        instances_buf: BufferHandle,
        visible_indices_buf: BufferHandle,
        materials_buf: BufferHandle,
        lights_buf: BufferHandle,
        shadow_uniform_buf: BufferHandle,
        csm_array_view: TextureViewHandle,
        csm_cmp_sampler: SamplerHandle,
        contact_view: TextureViewHandle,
        vertex_buf: BufferHandle,
        sprite_atlas_view: TextureViewHandle,
        material_atlas_view: TextureViewHandle,
        material_atlas_sampler: SamplerHandle,
        video_texture_view: TextureViewHandle,
        video_sampler: SamplerHandle,
        camera_texture_view: TextureViewHandle,
        camera_sampler: SamplerHandle,
        index_buf: BufferHandle,
        indirect_buf: BufferHandle,
        draw_count_buf: BufferHandle,
        _instance_count: u32,
        draw_capacity: u32,
        hdr_view: TextureViewHandle,
        depth_view: TextureViewHandle,
    ) {
        let bg = rhi.create_bind_group(
            "ForwardPbrBG",
            self.forward_bgl,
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
                        buffer: lights_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 5,
                    resource: BindingResource::Buffer {
                        buffer: self.cluster_masks_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 6,
                    resource: BindingResource::Buffer {
                        buffer: shadow_uniform_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 7,
                    resource: BindingResource::TextureView(csm_array_view),
                },
                BindGroupEntry {
                    binding: 8,
                    resource: BindingResource::Sampler(csm_cmp_sampler),
                },
                BindGroupEntry {
                    binding: 10,
                    resource: BindingResource::TextureView(contact_view),
                },
                BindGroupEntry {
                    binding: 11,
                    resource: BindingResource::Buffer {
                        buffer: vertex_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 12,
                    resource: BindingResource::TextureView(sprite_atlas_view),
                },
                BindGroupEntry {
                    binding: 13,
                    resource: BindingResource::TextureView(material_atlas_view),
                },
                BindGroupEntry {
                    binding: 14,
                    resource: BindingResource::Sampler(material_atlas_sampler),
                },
                BindGroupEntry {
                    binding: 15,
                    resource: BindingResource::TextureView(video_texture_view),
                },
                BindGroupEntry {
                    binding: 16,
                    resource: BindingResource::Sampler(video_sampler),
                },
                BindGroupEntry {
                    binding: 17,
                    resource: BindingResource::TextureView(camera_texture_view),
                },
                BindGroupEntry {
                    binding: 18,
                    resource: BindingResource::Sampler(camera_sampler),
                },
            ],
        );

        let caps = rhi.caps();
        let color_attachments = [ColorAttachment {
            view: hdr_view,
            load: LoadOp::Clear([0.04, 0.06, 0.10, 1.0]),
            store: true,
        }];
        {
            let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                label: "ClusteredForwardPBR",
                color_attachments: &color_attachments,
                depth_attachment: Some(DepthAttachment {
                    view: depth_view,
                    depth_load: LoadOp::Load,
                    depth_store: true,
                }),
            });
            if draw_capacity > 0 {
                rp.set_pipeline(self.forward_pipe);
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
