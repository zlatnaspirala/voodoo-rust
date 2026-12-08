use crate::gpu_types::GpuCullUniforms;
use bytemuck::bytes_of;
use voodoo_rhi::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CullModeKind {
    /// Selects one of four simplified index buckets for each visible instance.
    LodBuckets,
    /// Emits indirect draws for visible 64-vertex / 124-triangle meshlet clusters.
    Meshlet64,
}

pub struct CullPass {
    pub bgl: BindGroupLayoutHandle,
    pub pipeline_standard: ComputePipelineHandle,
    pub pipeline_subgroup: Option<ComputePipelineHandle>,
    pub params_buf: BufferHandle,
    pub indirect_buf: BufferHandle,
    pub visible_indices_buf: BufferHandle,
    pub draw_count_buf: BufferHandle,
    pub max_instances: u32,
    pub max_draws: u32,
}

impl CullPass {
    pub fn new(rhi: &mut dyn RhiDevice, max_instances: u32) -> Self {
        let caps = rhi.caps();
        let bgl = rhi.create_bind_group_layout(
            "CullPassBGL",
            &[
                BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::COMPUTE, kind: BindingKind::UniformBuffer },
                BindGroupLayoutEntry { binding: 1, visibility: ShaderStages::COMPUTE, kind: BindingKind::UniformBuffer },
                BindGroupLayoutEntry { binding: 2, visibility: ShaderStages::COMPUTE, kind: BindingKind::StorageBuffer { read_only: true } },
                BindGroupLayoutEntry { binding: 3, visibility: ShaderStages::COMPUTE, kind: BindingKind::StorageBuffer { read_only: true } },
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::SampledTexture { dimension: TextureDimension::D2, filterable: false },
                },
                BindGroupLayoutEntry { binding: 5, visibility: ShaderStages::COMPUTE, kind: BindingKind::StorageBuffer { read_only: false } },
                BindGroupLayoutEntry { binding: 6, visibility: ShaderStages::COMPUTE, kind: BindingKind::StorageBuffer { read_only: false } },
                BindGroupLayoutEntry { binding: 7, visibility: ShaderStages::COMPUTE, kind: BindingKind::StorageBuffer { read_only: false } },
                BindGroupLayoutEntry { binding: 8, visibility: ShaderStages::COMPUTE, kind: BindingKind::StorageBuffer { read_only: true } },
            ],
        );

        let std_shader = rhi
            .create_shader_wgsl("cull_lod_indirect", include_str!("../shaders/cull_lod_indirect.wgsl"))
            .expect("cull_lod_indirect.wgsl compile");
        let pipeline_standard = rhi.create_compute_pipeline(&ComputePipelineDescriptor {
            label: "CullLodStandard",
            layouts: &[bgl],
            shader: std_shader,
            entry_point: "cs_cull_standard",
        });

        let pipeline_subgroup = if caps.subgroups {
            rhi.create_shader_wgsl("cull_lod_subgroup", include_str!("../shaders/cull_lod_subgroup.wgsl"))
                .ok()
                .map(|sg_shader| {
                    rhi.create_compute_pipeline(&ComputePipelineDescriptor {
                        label: "CullLodSubgroup",
                        layouts: &[bgl],
                        shader: sg_shader,
                        entry_point: "cs_cull_subgroup",
                    })
                })
        } else {
            None
        };

        let params_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "CullParams",
                size: std::mem::size_of::<GpuCullUniforms>() as u64,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );
        let max_draws = max_instances.max(1);
        let indirect_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "IndirectDrawArgs",
                size: max_draws as u64 * std::mem::size_of::<DrawIndexedIndirectArgs>() as u64,
                usage: BufferUsage::STORAGE | BufferUsage::INDIRECT | BufferUsage::COPY_DST,
            },
            None,
        );
        let visible_indices_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "VisibleInstanceIndices",
                size: max_draws as u64 * 4,
                usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
            },
            None,
        );
        let draw_count_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "IndirectDrawCount",
                size: 16,
                usage: BufferUsage::STORAGE | BufferUsage::INDIRECT | BufferUsage::COPY_DST,
            },
            None,
        );

        Self {
            bgl,
            pipeline_standard,
            pipeline_subgroup,
            params_buf,
            indirect_buf,
            visible_indices_buf,
            draw_count_buf,
            max_instances,
            max_draws,
        }
    }

    pub fn ensure_draw_capacity(&mut self, rhi: &mut dyn RhiDevice, requested: u32) {
        let requested = requested.max(1);
        if requested <= self.max_draws {
            return;
        }
        let new_capacity = requested.max(self.max_draws.saturating_mul(2));
        rhi.destroy_buffer(self.indirect_buf);
        rhi.destroy_buffer(self.visible_indices_buf);
        self.indirect_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "IndirectDrawArgs",
                size: new_capacity as u64 * std::mem::size_of::<DrawIndexedIndirectArgs>() as u64,
                usage: BufferUsage::STORAGE | BufferUsage::INDIRECT | BufferUsage::COPY_DST,
            },
            None,
        );
        self.visible_indices_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "VisibleInstanceIndices",
                size: new_capacity as u64 * 4,
                usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
            },
            None,
        );
        self.max_draws = new_capacity;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        cam_buf: BufferHandle,
        instances_buf: BufferHandle,
        meshes_buf: BufferHandle,
        meshlets_buf: BufferHandle,
        hiz_view: TextureViewHandle,
        instance_count: u32,
        draw_capacity: u32,
        hiz_mips: u32,
        enable_hiz: bool,
        mode: CullModeKind,
    ) {
        let count = instance_count.min(self.max_instances);
        if count == 0 {
            encoder.clear_buffer(self.draw_count_buf, 0, Some(16));
            return;
        }
        let uniforms = GpuCullUniforms {
            instance_count: count,
            hiz_mip_count: hiz_mips.max(1),
            enable_hiz: enable_hiz as u32,
            cull_mode: match mode {
                CullModeKind::LodBuckets => 0,
                CullModeKind::Meshlet64 => 1,
            },
            max_draw_count: self.max_draws.min(draw_capacity.max(1)),
            _pad: [0; 3],
        };
        rhi.write_buffer(self.params_buf, 0, bytes_of(&uniforms));
        encoder.clear_buffer(self.draw_count_buf, 0, Some(16));
        let clear_bytes = uniforms.max_draw_count as u64 * std::mem::size_of::<DrawIndexedIndirectArgs>() as u64;
        encoder.clear_buffer(self.indirect_buf, 0, Some(clear_bytes));

        let bg = rhi.create_bind_group(
            "CullPassBG",
            self.bgl,
            &[
                BindGroupEntry { binding: 0, resource: BindingResource::Buffer { buffer: self.params_buf, offset: 0, size: None } },
                BindGroupEntry { binding: 1, resource: BindingResource::Buffer { buffer: cam_buf, offset: 0, size: None } },
                BindGroupEntry { binding: 2, resource: BindingResource::Buffer { buffer: instances_buf, offset: 0, size: None } },
                BindGroupEntry { binding: 3, resource: BindingResource::Buffer { buffer: meshes_buf, offset: 0, size: None } },
                BindGroupEntry { binding: 4, resource: BindingResource::TextureView(hiz_view) },
                BindGroupEntry { binding: 5, resource: BindingResource::Buffer { buffer: self.indirect_buf, offset: 0, size: None } },
                BindGroupEntry { binding: 6, resource: BindingResource::Buffer { buffer: self.visible_indices_buf, offset: 0, size: None } },
                BindGroupEntry { binding: 7, resource: BindingResource::Buffer { buffer: self.draw_count_buf, offset: 0, size: None } },
                BindGroupEntry { binding: 8, resource: BindingResource::Buffer { buffer: meshlets_buf, offset: 0, size: None } },
            ],
        );

        {
            let mut cp = encoder.begin_compute_pass("GPUCullAndLOD");
            let pipe = if mode == CullModeKind::Meshlet64 {
                self.pipeline_standard
            } else {
                self.pipeline_subgroup.unwrap_or(self.pipeline_standard)
            };
            cp.set_pipeline(pipe);
            cp.set_bind_group(0, bg);
            cp.dispatch_workgroups(count.div_ceil(64), 1, 1);
        }
        rhi.destroy_bind_group(bg);
    }
}
