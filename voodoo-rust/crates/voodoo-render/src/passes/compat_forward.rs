use crate::gpu_types::GpuMaterial;
use crate::mega_buffer::MegaGeometryPool;
use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::Mat4;
use voodoo_core::{Frustum, LightKind, Scene, VertexAnimMode};
use voodoo_rhi::*;

pub const COMPAT_MAX_DRAWS: usize = 512;

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct CompatFrameUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub cam_pos_time: [f32; 4],
    pub sun_dir_intensity: [f32; 4],
    pub sun_color_exposure: [f32; 4],
    pub point_pos_range: [f32; 4],
    pub point_color_intensity: [f32; 4],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct CompatDrawUniforms {
    pub model: [[f32; 4]; 4],
    pub base_color: [f32; 4],
    pub emissive_metallic_pad: [f32; 4],
    pub rough_flags_isortho: [f32; 4],
    pub anim_mode_speed_amp_freq: [f32; 4],
    pub sprite_uv_rect: [f32; 4],
    pub base_color_uv: [f32; 4],
    pub normal_uv: [f32; 4],
    pub roughness_uv: [f32; 4],
    pub metallic_uv: [f32; 4],
    pub ao_uv: [f32; 4],
    pub orm_uv: [f32; 4],
    pub displacement_uv: [f32; 4],
    pub uv_scale_offset: [f32; 4],
    pub texture_flags: [u32; 4],
    pub extra_texture_flags: [u32; 4],
    pub _align_pad: [[f32; 4]; 13], // 512 bytes, preserving uniform offset alignment
}

impl Default for CompatDrawUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}

struct CompatDrawCmd {
    first_index: u32,
    index_count: u32,
    base_vertex: i32,
}

pub struct CompatForwardPass {
    bgl: BindGroupLayoutHandle,
    pipeline: RenderPipelineHandle,
    frame_buf: BufferHandle,
    draws_buf: BufferHandle,
    sampler: SamplerHandle,
    material_sampler: SamplerHandle,
    bound_atlas: Option<TextureViewHandle>,
    bound_material_atlas: Option<TextureViewHandle>,
    bound_video_texture: Option<TextureViewHandle>,
    bound_camera_texture: Option<TextureViewHandle>,
    slot_bgs: Vec<BindGroupHandle>,
    draw_uniforms_scratch: Vec<CompatDrawUniforms>,
    cmds_scratch: Vec<CompatDrawCmd>,
}

impl CompatForwardPass {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let caps = rhi.caps();
        let bgl = rhi.create_bind_group_layout(
            "CompatForwardBGL",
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
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 5,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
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
                BindGroupLayoutEntry {
                    binding: 8,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 9,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
            ],
        );

        let shader = rhi
            .create_shader_wgsl(
                "compat_forward",
                include_str!("../shaders/compat_forward.wgsl"),
            )
            .expect("compat_forward.wgsl");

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
            label: "CompatForwardPipeline",
            layouts: &[bgl],
            vertex_shader: shader,
            vertex_entry: "vs_main",
            fragment_shader: Some(shader),
            fragment_entry: Some("fs_main"),
            vertex_buffers: &[VertexBufferLayoutDesc {
                array_stride: std::mem::size_of::<voodoo_gltf::PackedVertex>() as u64,
                attributes: &attrs,
            }],
            color_targets: &[ColorTargetDesc {
                format: caps.surface_format,
                blend: BlendMode::Opaque,
            }],
            depth_stencil: Some(DepthStencilDesc {
                format: TextureFormat::Depth32Float,
                depth_write: true,
                depth_compare: CompareFunction::Less,
            }),
            cull_mode: CullMode::Back,
        });

        let frame_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "CompatFrameUBO",
                size: std::mem::size_of::<CompatFrameUniforms>() as u64,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );

        let draws_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "CompatDrawsUBO",
                size: (COMPAT_MAX_DRAWS * std::mem::size_of::<CompatDrawUniforms>()) as u64,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );

        let sampler = rhi.create_sampler(&SamplerDescriptor {
            label: "CompatSpriteSampler",
            mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest,
            mipmap_filter: FilterMode::Nearest,
            address_mode: AddressMode::ClampToEdge,
            compare: None,
        });
        let material_sampler = rhi.create_sampler(&SamplerDescriptor {
            label: "CompatMaterialSampler",
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Nearest,
            address_mode: AddressMode::ClampToEdge,
            compare: None,
        });

        Self {
            bgl,
            pipeline,
            frame_buf,
            draws_buf,
            sampler,
            material_sampler,
            bound_atlas: None,
            bound_material_atlas: None,
            bound_video_texture: None,
            bound_camera_texture: None,
            slot_bgs: Vec::new(),
            draw_uniforms_scratch: Vec::with_capacity(64),
            cmds_scratch: Vec::with_capacity(64),
        }
    }

    fn ensure_slot_bind_groups(
        &mut self,
        rhi: &mut dyn RhiDevice,
        sprite_atlas_view: TextureViewHandle,
        material_atlas_view: TextureViewHandle,
        video_texture_view: TextureViewHandle,
        camera_texture_view: TextureViewHandle,
        needed_slots: usize,
    ) {
        if self.bound_atlas != Some(sprite_atlas_view)
            || self.bound_material_atlas != Some(material_atlas_view)
            || self.bound_video_texture != Some(video_texture_view)
            || self.bound_camera_texture != Some(camera_texture_view)
        {
            for bg in self.slot_bgs.drain(..) {
                rhi.destroy_bind_group(bg);
            }
            self.bound_atlas = Some(sprite_atlas_view);
            self.bound_material_atlas = Some(material_atlas_view);
            self.bound_video_texture = Some(video_texture_view);
            self.bound_camera_texture = Some(camera_texture_view);
        }
        let slot_stride = std::mem::size_of::<CompatDrawUniforms>() as u64;
        while self.slot_bgs.len() < needed_slots {
            let slot = self.slot_bgs.len();
            let bg = rhi.create_bind_group(
                "CompatDrawSlotBG",
                self.bgl,
                &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::Buffer {
                            buffer: self.frame_buf,
                            offset: 0,
                            size: Some(std::mem::size_of::<CompatFrameUniforms>() as u64),
                        },
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::Buffer {
                            buffer: self.draws_buf,
                            offset: (slot as u64) * slot_stride,
                            size: Some(slot_stride),
                        },
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: BindingResource::TextureView(sprite_atlas_view),
                    },
                    BindGroupEntry {
                        binding: 3,
                        resource: BindingResource::Sampler(self.sampler),
                    },
                    BindGroupEntry {
                        binding: 4,
                        resource: BindingResource::TextureView(material_atlas_view),
                    },
                    BindGroupEntry {
                        binding: 5,
                        resource: BindingResource::Sampler(self.material_sampler),
                    },
                    BindGroupEntry {
                        binding: 6,
                        resource: BindingResource::TextureView(video_texture_view),
                    },
                    BindGroupEntry {
                        binding: 7,
                        resource: BindingResource::Sampler(self.material_sampler),
                    },
                    BindGroupEntry {
                        binding: 8,
                        resource: BindingResource::TextureView(camera_texture_view),
                    },
                    BindGroupEntry {
                        binding: 9,
                        resource: BindingResource::Sampler(self.material_sampler),
                    },
                ],
            );
            self.slot_bgs.push(bg);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute(
        &mut self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        scene: &Scene,
        camera: &voodoo_core::CameraState,
        geometry: &mut MegaGeometryPool,
        materials: &[GpuMaterial],
        sprite_atlas_view: TextureViewHandle,
        material_atlas_view: TextureViewHandle,
        video_texture_view: TextureViewHandle,
        camera_texture_view: TextureViewHandle,
        surface_view: TextureViewHandle,
        depth_view: TextureViewHandle,
        exposure: f32,
    ) -> usize {
        let view = camera.view_matrix();
        let proj = camera.proj_matrix();
        let vp = proj * view;
        let frustum = Frustum::from_view_proj(vp);

        // Find primary directional light + optional brightest point light
        let mut sun_dir = [-0.45_f32, -0.82, -0.35, 3.2];
        let mut sun_color = [1.0_f32, 0.96, 0.88, exposure];
        let mut point_pos = [0.0_f32, 2.0, 0.0, 12.0];
        let mut point_col = [0.0_f32, 0.0, 0.0, 0.0];
        for l in scene.lights.values() {
            match l.kind {
                LightKind::Directional => {
                    sun_dir = [l.direction.x, l.direction.y, l.direction.z, l.intensity];
                    sun_color = [l.color.x, l.color.y, l.color.z, exposure];
                }
                LightKind::Point | LightKind::Spot => {
                    if l.intensity > point_col[3] {
                        point_pos = [l.position.x, l.position.y, l.position.z, l.range];
                        point_col = [l.color.x, l.color.y, l.color.z, l.intensity];
                    }
                }
            }
        }

        let frame_u = CompatFrameUniforms {
            view_proj: vp.to_cols_array_2d(),
            cam_pos_time: [
                camera.position.x,
                camera.position.y,
                camera.position.z,
                scene.time_sec,
            ],
            sun_dir_intensity: sun_dir,
            sun_color_exposure: sun_color,
            point_pos_range: point_pos,
            point_color_intensity: point_col,
        };
        rhi.write_buffer(self.frame_buf, 0, bytes_of(&frame_u));

        self.draw_uniforms_scratch.clear();
        self.cmds_scratch.clear();

        for inst in &scene.instances {
            if !inst.visible || self.cmds_scratch.len() >= COMPAT_MAX_DRAWS {
                continue;
            }
            let Some(lod0) = geometry.lod0_of(inst.mesh) else {
                continue;
            };
            if lod0.index_count == 0 {
                continue;
            }

            let mut world = scene.transforms.world(inst.entity).unwrap_or(Mat4::IDENTITY);
            if inst.sprite.enabled && inst.sprite.billboard_y {
                let (s, _, t) = world.to_scale_rotation_translation();
                let dx = camera.position.x - t.x;
                let dz = camera.position.z - t.z;
                let yaw = dx.atan2(dz);
                world = Mat4::from_scale_rotation_translation(
                    s,
                    glam::Quat::from_rotation_y(yaw),
                    t,
                );
            }

            // CPU Frustum culling
            let ws = inst.local_bounds.transformed(world);
            if !frustum.intersects_sphere(ws) {
                continue;
            }

            // CPU fallback for MorphTarget blending when SSBO vertex fetch isn't available
            if inst.vertex_anim.mode == VertexAnimMode::MorphTarget
                && inst.vertex_anim.morph_base_vertex >= 0
            {
                geometry.apply_cpu_morph(
                    rhi,
                    inst.mesh,
                    inst.vertex_anim.morph_base_vertex,
                    inst.vertex_anim.morph_weight,
                );
            }

            let mat = materials
                .get(inst.material.0 as usize)
                .or_else(|| materials.first())
                .copied()
                .unwrap_or(GpuMaterial {
                    base_color: [0.8, 0.82, 0.88, 1.0],
                    emissive_ior: [0.0, 0.0, 0.0, 1.5],
                    metallic_roughness_trans_pad: [0.15, 0.35, 0.0, 0.0],
                    base_color_uv: [0.0; 4],
                    normal_uv: [0.0; 4],
                    roughness_uv: [0.0; 4],
                    metallic_uv: [0.0; 4],
                    ao_uv: [0.0; 4],
                    orm_uv: [0.0; 4],
                    displacement_uv: [0.0; 4],
                    uv_scale_offset: [1.0, 1.0, 0.0, 0.0],
                    texture_flags: [0; 4],
                    extra_texture_flags: [0; 4],
                });

            self.draw_uniforms_scratch.push(CompatDrawUniforms {
                model: world.to_cols_array_2d(),
                base_color: mat.base_color,
                emissive_metallic_pad: [
                    mat.emissive_ior[0],
                    mat.emissive_ior[1],
                    mat.emissive_ior[2],
                    mat.metallic_roughness_trans_pad[0],
                ],
                rough_flags_isortho: [
                    mat.metallic_roughness_trans_pad[1],
                    if inst.sprite.enabled { 1.0 } else { 0.0 },
                    0.0,
                    0.0,
                ],
                anim_mode_speed_amp_freq: [
                    inst.vertex_anim.mode as u32 as f32,
                    inst.vertex_anim.speed,
                    inst.vertex_anim.amplitude,
                    inst.vertex_anim.frequency,
                ],
                sprite_uv_rect: inst.sprite.uv_rect(scene.time_sec),
                base_color_uv: mat.base_color_uv,
                normal_uv: mat.normal_uv,
                roughness_uv: mat.roughness_uv,
                metallic_uv: mat.metallic_uv,
                ao_uv: mat.ao_uv,
                orm_uv: mat.orm_uv,
                displacement_uv: mat.displacement_uv,
                uv_scale_offset: mat.uv_scale_offset,
                texture_flags: mat.texture_flags,
                extra_texture_flags: mat.extra_texture_flags,
                _align_pad: [[0.0; 4]; 13],
            });
            self.cmds_scratch.push(CompatDrawCmd {
                first_index: lod0.first_index,
                index_count: lod0.index_count,
                base_vertex: lod0.base_vertex,
            });
        }

        if !self.draw_uniforms_scratch.is_empty() {
            rhi.write_buffer(self.draws_buf, 0, cast_slice(&self.draw_uniforms_scratch));
        }
        let cmd_count = self.cmds_scratch.len();
        self.ensure_slot_bind_groups(rhi, sprite_atlas_view, material_atlas_view, video_texture_view, camera_texture_view, cmd_count);

        let color_attachments = [ColorAttachment {
            view: surface_view,
            load: LoadOp::Clear([0.04, 0.06, 0.10, 1.0]),
            store: true,
        }];
        let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
            label: "CompatForwardWebGL2",
            color_attachments: &color_attachments,
            depth_attachment: Some(DepthAttachment {
                view: depth_view,
                depth_load: LoadOp::Clear(1.0),
                depth_store: true,
            }),
        });

        if !self.cmds_scratch.is_empty() {
            rp.set_pipeline(self.pipeline);
            rp.set_vertex_buffer(0, geometry.vertex_buffer, 0);
            rp.set_index_buffer_u32(geometry.index_buffer, 0);
            for (slot, cmd) in self.cmds_scratch.iter().enumerate() {
                rp.set_bind_group(0, self.slot_bgs[slot]);
                rp.draw_indexed(cmd.index_count, 1, cmd.first_index, cmd.base_vertex, 0);
            }
        }
        cmd_count
    }
}
