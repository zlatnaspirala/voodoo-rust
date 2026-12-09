use crate::splat_pool::{CompatSplatVertex, SplatPool};
use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use voodoo_core::{ProjectionMode, Scene};
use voodoo_rhi::*;

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct CompatSplatCamera {
    view: [[f32; 4]; 4],
    proj: [[f32; 4]; 4],
    screen_exposure_ortho: [f32; 4],
}

pub struct SplatPass {
    bgl: BindGroupLayoutHandle,
    pipeline: RenderPipelineHandle,
}

impl SplatPass {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let bgl = rhi.create_bind_group_layout(
            "GaussianSplatBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX,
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
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
            ],
        );

        let shader = rhi
            .create_shader_wgsl("gaussian_splat", include_str!("../shaders/gaussian_splat.wgsl"))
            .expect("gaussian_splat.wgsl");

        let pipeline = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "GaussianSplatPipeline",
            layouts: &[bgl],
            vertex_shader: shader,
            vertex_entry: "vs_main",
            fragment_shader: Some(shader),
            fragment_entry: Some("fs_main"),
            vertex_buffers: &[],
            color_targets: &[ColorTargetDesc {
                format: TextureFormat::Rgba16Float,
                blend: BlendMode::PremultipliedAlpha,
            }],
            depth_stencil: Some(DepthStencilDesc {
                format: TextureFormat::Depth32Float,
                depth_write: false,
                depth_compare: CompareFunction::LessEqual,
            }),
            cull_mode: CullMode::None,
        });

        Self { bgl, pipeline }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        cam_buf: BufferHandle,
        splats: &SplatPool,
        visible_count: u32,
        hdr_view: TextureViewHandle,
        depth_view: TextureViewHandle,
    ) {
        if visible_count == 0 {
            return;
        }
        let bg = rhi.create_bind_group(
            "GaussianSplatBG",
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
                        buffer: splats.splats_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Buffer {
                        buffer: splats.instances_buf,
                        offset: 0,
                        size: None,
                    },
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Buffer {
                        buffer: splats.sorted_refs_buf,
                        offset: 0,
                        size: None,
                    },
                },
            ],
        );

        let color_attachments = [ColorAttachment {
            view: hdr_view,
            load: LoadOp::Load,
            store: true,
        }];
        {
            let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                label: "GaussianSplatPass",
                color_attachments: &color_attachments,
                depth_attachment: Some(DepthAttachment {
                    view: depth_view,
                    depth_load: LoadOp::Load,
                    depth_store: true,
                }),
            });
            rp.set_pipeline(self.pipeline);
            rp.set_bind_group(0, bg);
            rp.draw(6, visible_count, 0, 0);
        }
        rhi.destroy_bind_group(bg);
    }
}

pub struct CompatSplatPass {
    _bgl: BindGroupLayoutHandle,
    bg: BindGroupHandle,
    pipeline: RenderPipelineHandle,
    cam_buf: BufferHandle,
    vbo: BufferHandle,
    ibo: BufferHandle,
    vbo_cap: usize,
    ibo_cap: usize,
    verts_scratch: Vec<CompatSplatVertex>,
    indices_scratch: Vec<u32>,
}

impl CompatSplatPass {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let caps = rhi.caps();
        let bgl = rhi.create_bind_group_layout(
            "CompatSplatBGL",
            &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX,
                kind: BindingKind::UniformBuffer,
            }],
        );
        let shader = rhi
            .create_shader_wgsl("compat_splat", include_str!("../shaders/compat_splat.wgsl"))
            .expect("compat_splat.wgsl");

        let attrs = [
            VertexAttributeDesc {
                location: 0,
                offset: 0,
                format: VertexFormat::Float32x4,
            },
            VertexAttributeDesc {
                location: 1,
                offset: 16,
                format: VertexFormat::Float32x4,
            },
            VertexAttributeDesc {
                location: 2,
                offset: 32,
                format: VertexFormat::Float32x4,
            },
            VertexAttributeDesc {
                location: 3,
                offset: 48,
                format: VertexFormat::Float32x4,
            },
        ];

        let pipeline = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "CompatSplatPipeline",
            layouts: &[bgl],
            vertex_shader: shader,
            vertex_entry: "vs_main",
            fragment_shader: Some(shader),
            fragment_entry: Some("fs_main"),
            vertex_buffers: &[VertexBufferLayoutDesc {
                array_stride: std::mem::size_of::<CompatSplatVertex>() as u64,
                attributes: &attrs,
            }],
            color_targets: &[ColorTargetDesc {
                format: caps.surface_format,
                blend: BlendMode::PremultipliedAlpha,
            }],
            depth_stencil: Some(DepthStencilDesc {
                format: TextureFormat::Depth32Float,
                depth_write: false,
                depth_compare: CompareFunction::LessEqual,
            }),
            cull_mode: CullMode::None,
        });

        let cam_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "CompatSplatCamUBO",
                size: std::mem::size_of::<CompatSplatCamera>() as u64,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );
        let bg = rhi.create_bind_group(
            "CompatSplatBG",
            bgl,
            &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::Buffer {
                    buffer: cam_buf,
                    offset: 0,
                    size: None,
                },
            }],
        );

        let init_v = 1024usize;
        let init_i = 1536usize;
        let vbo = rhi.create_buffer(
            &BufferDescriptor {
                label: "CompatSplatVBO",
                size: (init_v * std::mem::size_of::<CompatSplatVertex>()) as u64,
                usage: BufferUsage::VERTEX | BufferUsage::COPY_DST,
            },
            None,
        );
        let ibo = rhi.create_buffer(
            &BufferDescriptor {
                label: "CompatSplatIBO",
                size: (init_i * std::mem::size_of::<u32>()) as u64,
                usage: BufferUsage::INDEX | BufferUsage::COPY_DST,
            },
            None,
        );

        Self {
            _bgl: bgl,
            bg,
            pipeline,
            cam_buf,
            vbo,
            ibo,
            vbo_cap: init_v,
            ibo_cap: init_i,
            verts_scratch: Vec::new(),
            indices_scratch: Vec::new(),
        }
    }

    pub fn execute(
        &mut self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        scene: &Scene,
        splats: &mut SplatPool,
        surface_view: TextureViewHandle,
        depth_view: TextureViewHandle,
        exposure: f32,
    ) -> u32 {
        let view = scene.camera.view_matrix();
        let proj = scene.camera.proj_matrix();
        let vp = proj * view;
        let count = splats.prepare_compat_quads(
            scene,
            view,
            vp,
            &mut self.verts_scratch,
            &mut self.indices_scratch,
        );
        if count == 0 {
            return 0;
        }

        let (w, h) = rhi.surface_size();
        let cam_u = CompatSplatCamera {
            view: view.to_cols_array_2d(),
            proj: proj.to_cols_array_2d(),
            screen_exposure_ortho: [
                w.max(1) as f32,
                h.max(1) as f32,
                exposure,
                if scene.camera.projection == ProjectionMode::Orthographic {
                    1.0
                } else {
                    0.0
                },
            ],
        };
        rhi.write_buffer(self.cam_buf, 0, bytes_of(&cam_u));

        if self.verts_scratch.len() > self.vbo_cap {
            let new_cap = self.verts_scratch.len().next_power_of_two();
            rhi.destroy_buffer(self.vbo);
            self.vbo = rhi.create_buffer(
                &BufferDescriptor {
                    label: "CompatSplatVBO",
                    size: (new_cap * std::mem::size_of::<CompatSplatVertex>()) as u64,
                    usage: BufferUsage::VERTEX | BufferUsage::COPY_DST,
                },
                None,
            );
            self.vbo_cap = new_cap;
        }
        if self.indices_scratch.len() > self.ibo_cap {
            let new_cap = self.indices_scratch.len().next_power_of_two();
            rhi.destroy_buffer(self.ibo);
            self.ibo = rhi.create_buffer(
                &BufferDescriptor {
                    label: "CompatSplatIBO",
                    size: (new_cap * std::mem::size_of::<u32>()) as u64,
                    usage: BufferUsage::INDEX | BufferUsage::COPY_DST,
                },
                None,
            );
            self.ibo_cap = new_cap;
        }

        rhi.write_buffer(self.vbo, 0, cast_slice(&self.verts_scratch));
        rhi.write_buffer(self.ibo, 0, cast_slice(&self.indices_scratch));

        let color_attachments = [ColorAttachment {
            view: surface_view,
            load: LoadOp::Load,
            store: true,
        }];
        {
            let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                label: "CompatGaussianSplats",
                color_attachments: &color_attachments,
                depth_attachment: Some(DepthAttachment {
                    view: depth_view,
                    depth_load: LoadOp::Load,
                    depth_store: false,
                }),
            });
            rp.set_pipeline(self.pipeline);
            rp.set_bind_group(0, self.bg);
            rp.set_vertex_buffer(0, self.vbo, 0);
            rp.set_index_buffer_u32(self.ibo, 0);
            rp.draw_indexed(self.indices_scratch.len() as u32, 1, 0, 0, 0);
        }
        count
    }
}
