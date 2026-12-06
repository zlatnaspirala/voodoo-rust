use crate::gpu_types::{GpuCascade, GpuShadowUniforms};
use bytemuck::{Pod, Zeroable, bytes_of};
use glam::{Mat4, Vec3};
use voodoo_core::CameraState;
use voodoo_gltf::PackedVertex;
use voodoo_rhi::*;

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct CascadeIndexUniform {
    index: u32,
    _pad: [u32; 3],
}

pub struct ShadowPass {
    pub csm_tex: TextureHandle,
    pub csm_array_view: TextureViewHandle,
    pub csm_slice_views: [TextureViewHandle; 4],
    pub cmp_sampler: SamplerHandle,
    pub raw_sampler: SamplerHandle,
    pub shadow_uniform_buf: BufferHandle,
    pub cascade_idx_bufs: [BufferHandle; 4],
    pub sdsm_bounds_buf: BufferHandle,

    sdsm_bgl: BindGroupLayoutHandle,
    sdsm_pipe: ComputePipelineHandle,
    csm_bgl: BindGroupLayoutHandle,
    csm_pipe: RenderPipelineHandle,

    contact_bgl: BindGroupLayoutHandle,
    contact_pipe: ComputePipelineHandle,
    pub contact_tex: TextureHandle,
    pub contact_view: TextureViewHandle,
    pub csm_res: u32,
}

impl ShadowPass {
    pub fn new(rhi: &mut dyn RhiDevice, width: u32, height: u32, csm_res: u32) -> Self {
        let csm_tex = rhi.create_texture(&TextureDescriptor {
            label: "CsmShadowAtlas",
            width: csm_res,
            height: csm_res,
            depth_or_layers: 4,
            mip_levels: 1,
            format: TextureFormat::Depth32Float,
            usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2Array,
        });
        let csm_array_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "CsmArrayView",
            texture: csm_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 4,
            dimension: TextureDimension::D2Array,
        });
        let csm_slice_views = [0, 1, 2, 3].map(|layer| {
            rhi.create_texture_view(&TextureViewDescriptor {
                label: "CsmSliceView",
                texture: csm_tex,
                base_mip_level: 0,
                mip_level_count: 1,
                base_array_layer: layer,
                array_layer_count: 1,
                dimension: TextureDimension::D2,
            })
        });

        let cmp_sampler = rhi.create_sampler(&SamplerDescriptor {
            label: "CsmCompareSampler",
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Nearest,
            address_mode: AddressMode::ClampToEdge,
            compare: Some(CompareFunction::LessEqual),
        });
        let raw_sampler = rhi.create_sampler(&SamplerDescriptor {
            label: "CsmRawSampler",
            mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest,
            mipmap_filter: FilterMode::Nearest,
            address_mode: AddressMode::ClampToEdge,
            compare: None,
        });

        let shadow_uniform_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "ShadowUniforms",
                size: std::mem::size_of::<GpuShadowUniforms>() as u64,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );
        let cascade_idx_bufs = [0_u32, 1, 2, 3].map(|index| {
            let u = CascadeIndexUniform { index, _pad: [0; 3] };
            rhi.create_buffer(
                &BufferDescriptor {
                    label: "CascadeIndex",
                    size: 16,
                    usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
                },
                Some(bytes_of(&u)),
            )
        });
        let sdsm_bounds_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "SdsmBounds",
                size: 16,
                usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
            },
            None,
        );

        let sdsm_bgl = rhi.create_bind_group_layout(
            "SdsmBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::DepthTexture {
                        dimension: TextureDimension::D2,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::StorageBuffer { read_only: false },
                },
            ],
        );
        let sdsm_shader = rhi
            .create_shader_wgsl("sdsm_reduce", include_str!("../shaders/sdsm_reduce.wgsl"))
            .expect("sdsm_reduce.wgsl");
        let sdsm_pipe = rhi.create_compute_pipeline(&ComputePipelineDescriptor {
            label: "SdsmReduce",
            layouts: &[sdsm_bgl],
            shader: sdsm_shader,
            entry_point: "cs_sdsm_bounds",
        });

        let csm_bgl = rhi.create_bind_group_layout(
            "CsmShadowBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::UniformBuffer,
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
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::StorageBuffer { read_only: true },
                },
            ],
        );
        let csm_shader = rhi
            .create_shader_wgsl("shadow_csm", include_str!("../shaders/shadow_csm.wgsl"))
            .expect("shadow_csm.wgsl");
        let pos_attr = [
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
        ];
        let csm_pipe = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "CsmShadowPipeline",
            layouts: &[csm_bgl],
            vertex_shader: csm_shader,
            vertex_entry: "vs_shadow",
            fragment_shader: None,
            fragment_entry: None,
            vertex_buffers: &[VertexBufferLayoutDesc {
                array_stride: std::mem::size_of::<PackedVertex>() as u64,
                attributes: &pos_attr,
            }],
            color_targets: &[],
            depth_stencil: Some(DepthStencilDesc {
                format: TextureFormat::Depth32Float,
                depth_write: true,
                depth_compare: CompareFunction::Less,
            }),
            cull_mode: CullMode::Front,
        });

        let contact_bgl = rhi.create_bind_group_layout(
            "ContactShadowsBGL",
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
                    kind: BindingKind::DepthTexture {
                        dimension: TextureDimension::D2,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::StorageTexture {
                        format: TextureFormat::R32Float,
                        dimension: TextureDimension::D2,
                    },
                },
            ],
        );
        let contact_shader = rhi
            .create_shader_wgsl("contact_shadows", include_str!("../shaders/contact_shadows.wgsl"))
            .expect("contact_shadows.wgsl");
        let contact_pipe = rhi.create_compute_pipeline(&ComputePipelineDescriptor {
            label: "ContactShadowsPipeline",
            layouts: &[contact_bgl],
            shader: contact_shader,
            entry_point: "cs_contact_shadows",
        });

        let (contact_tex, contact_view) = Self::create_contact_target(rhi, width, height);

        Self {
            csm_tex,
            csm_array_view,
            csm_slice_views,
            cmp_sampler,
            raw_sampler,
            shadow_uniform_buf,
            cascade_idx_bufs,
            sdsm_bounds_buf,
            sdsm_bgl,
            sdsm_pipe,
            csm_bgl,
            csm_pipe,
            contact_bgl,
            contact_pipe,
            contact_tex,
            contact_view,
            csm_res,
        }
    }

    fn create_contact_target(
        rhi: &mut dyn RhiDevice,
        width: u32,
        height: u32,
    ) -> (TextureHandle, TextureViewHandle) {
        let tex = rhi.create_texture(&TextureDescriptor {
            label: "ContactShadowTex",
            width: width.max(1),
            height: height.max(1),
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::R32Float,
            usage: TextureUsage::STORAGE_BINDING | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2,
        });
        let view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "ContactShadowView",
            texture: tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });
        (tex, view)
    }

    pub fn resize(&mut self, rhi: &mut dyn RhiDevice, width: u32, height: u32) {
        rhi.destroy_texture_view(self.contact_view);
        rhi.destroy_texture(self.contact_tex);
        let (t, v) = Self::create_contact_target(rhi, width, height);
        self.contact_tex = t;
        self.contact_view = v;
    }

    pub fn update_cascades(
        &self,
        rhi: &mut dyn RhiDevice,
        camera: &CameraState,
        sun_dir: Vec3,
        pcss_softness: f32,
        time_sec: f32,
    ) {
        let splits = [8.0_f32, 24.0, 68.0, 180.0];
        let mut cascades = [GpuCascade::default(); 4];
        let mut prev_split = camera.near;

        let dir = sun_dir.normalize_or_zero();
        let up = if dir.y.abs() > 0.95 { Vec3::X } else { Vec3::Y };

        for (i, &split_far) in splits.iter().enumerate() {
            let center = camera.position + camera.forward * ((prev_split + split_far) * 0.5);
            let half_ext = split_far * 0.85;

            // Texel-snapping in light space eliminates cascade swimming
            let light_view = Mat4::look_to_rh(center - dir * 120.0, dir, up);
            let texel_size = (half_ext * 2.0) / self.csm_res as f32;
            let mut snapped = light_view.transform_point3(center);
            snapped.x = (snapped.x / texel_size).floor() * texel_size;
            snapped.y = (snapped.y / texel_size).floor() * texel_size;
            let ortho = Mat4::orthographic_rh(
                -half_ext,
                half_ext,
                -half_ext,
                half_ext,
                1.0,
                260.0,
            );
            let lvp = ortho * light_view;
            cascades[i] = GpuCascade {
                light_view_proj: lvp.to_cols_array_2d(),
                split_depth_bias: [split_far, 0.0012 * (i as f32 + 1.0), 0.0, 0.0],
            };
            prev_split = split_far;
        }

        let u = GpuShadowUniforms {
            cascades,
            sun_dir_softness: [dir.x, dir.y, dir.z, pcss_softness],
            atlas_params: [self.csm_res as f32, 1.0 / self.csm_res as f32, time_sec, 0.0],
        };
        rhi.write_buffer(self.shadow_uniform_buf, 0, bytes_of(&u));
    }

    pub fn execute_sdsm_and_csm(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        depth_view: TextureViewHandle,
        instances_buf: BufferHandle,
        visible_indices_buf: BufferHandle,
        vertex_buf: BufferHandle,
        index_buf: BufferHandle,
        indirect_buf: BufferHandle,
        draw_count_buf: BufferHandle,
        instance_count: u32,
        width: u32,
        height: u32,
    ) {
        // 1. SDSM depth bounds reduction
        let init_bounds: [u32; 2] = [0x3f800000, 0];
        rhi.write_buffer(self.sdsm_bounds_buf, 0, bytes_of(&init_bounds));
        let sdsm_bg = rhi.create_bind_group(
            "SdsmBG",
            self.sdsm_bgl,
            &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(depth_view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Buffer {
                        buffer: self.sdsm_bounds_buf,
                        offset: 0,
                        size: None,
                    },
                },
            ],
        );
        {
            let mut cp = encoder.begin_compute_pass("SdsmDepthReduction");
            cp.set_pipeline(self.sdsm_pipe);
            cp.set_bind_group(0, sdsm_bg);
            cp.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        }
        rhi.destroy_bind_group(sdsm_bg);

        // 2. Render 4 CSM cascades via GPU indirect buffers
        let caps = rhi.caps();
        for c in 0..4 {
            let bg = rhi.create_bind_group(
                "CsmCascadeBG",
                self.csm_bgl,
                &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::Buffer {
                            buffer: self.shadow_uniform_buf,
                            offset: 0,
                            size: None,
                        },
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::Buffer {
                            buffer: self.cascade_idx_bufs[c],
                            offset: 0,
                            size: None,
                        },
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: BindingResource::Buffer {
                            buffer: instances_buf,
                            offset: 0,
                            size: None,
                        },
                    },
                    BindGroupEntry {
                        binding: 3,
                        resource: BindingResource::Buffer {
                            buffer: visible_indices_buf,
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
                ],
            );
            {
                let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: "CsmShadowCascade",
                    color_attachments: &[],
                    depth_attachment: Some(DepthAttachment {
                        view: self.csm_slice_views[c],
                        depth_load: LoadOp::Clear(1.0),
                        depth_store: true,
                    }),
                });
                if instance_count > 0 {
                    rp.set_pipeline(self.csm_pipe);
                    rp.set_bind_group(0, bg);
                    rp.set_vertex_buffer(0, vertex_buf, 0);
                    rp.set_index_buffer_u32(index_buf, 0);
                    if caps.multi_draw_indirect {
                        rp.multi_draw_indexed_indirect_count(
                            indirect_buf,
                            0,
                            draw_count_buf,
                            0,
                            instance_count,
                        );
                    } else {
                        let stride = std::mem::size_of::<DrawIndexedIndirectArgs>() as u64;
                        for i in 0..instance_count {
                            rp.draw_indexed_indirect(indirect_buf, i as u64 * stride);
                        }
                    }
                }
            }
            rhi.destroy_bind_group(bg);
        }
    }

    pub fn execute_contact_shadows(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        cam_buf: BufferHandle,
        depth_view: TextureViewHandle,
        width: u32,
        height: u32,
    ) {
        let bg = rhi.create_bind_group(
            "ContactShadowBG",
            self.contact_bgl,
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
                        buffer: self.shadow_uniform_buf,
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
                    resource: BindingResource::TextureView(self.contact_view),
                },
            ],
        );
        {
            let mut cp = encoder.begin_compute_pass("ContactShadows");
            cp.set_pipeline(self.contact_pipe);
            cp.set_bind_group(0, bg);
            cp.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        }
        rhi.destroy_bind_group(bg);
    }
}
