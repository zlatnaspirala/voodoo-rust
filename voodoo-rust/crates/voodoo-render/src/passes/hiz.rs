use voodoo_rhi::*;

pub struct HiZPass {
    pub bgl_from_depth: BindGroupLayoutHandle,
    pub bgl_downsample: BindGroupLayoutHandle,
    pub pipe_from_depth: ComputePipelineHandle,
    pub pipe_downsample: ComputePipelineHandle,
}

impl HiZPass {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let bgl_from_depth = rhi.create_bind_group_layout(
            "HiZFromDepthBGL",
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
                    kind: BindingKind::StorageTexture {
                        format: TextureFormat::Rg32Float,
                        dimension: TextureDimension::D2,
                    },
                },
            ],
        );

        let bgl_downsample = rhi.create_bind_group_layout(
            "HiZDownsampleBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: false,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::COMPUTE,
                    kind: BindingKind::StorageTexture {
                        format: TextureFormat::Rg32Float,
                        dimension: TextureDimension::D2,
                    },
                },
            ],
        );

        let depth_shader = rhi
            .create_shader_wgsl("hiz_from_depth", include_str!("../shaders/hiz_from_depth.wgsl"))
            .expect("hiz_from_depth.wgsl compile");
        let downsample_shader = rhi
            .create_shader_wgsl("hiz_downsample", include_str!("../shaders/hiz_downsample.wgsl"))
            .expect("hiz_downsample.wgsl compile");

        let pipe_from_depth = rhi.create_compute_pipeline(&ComputePipelineDescriptor {
            label: "HiZFromDepth",
            layouts: &[bgl_from_depth],
            shader: depth_shader,
            entry_point: "cs_from_depth",
        });
        let pipe_downsample = rhi.create_compute_pipeline(&ComputePipelineDescriptor {
            label: "HiZDownsample",
            layouts: &[bgl_downsample],
            shader: downsample_shader,
            entry_point: "cs_downsample",
        });

        Self {
            bgl_from_depth,
            bgl_downsample,
            pipe_from_depth,
            pipe_downsample,
        }
    }

    pub fn execute(
        &self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        depth_view: TextureViewHandle,
        hiz_mips: &[TextureViewHandle],
        width: u32,
        height: u32,
    ) {
        if hiz_mips.is_empty() {
            return;
        }
        let mut w = width.div_ceil(2).max(1);
        let mut h = height.div_ceil(2).max(1);

        let bg0 = rhi.create_bind_group(
            "HiZMip0BG",
            self.bgl_from_depth,
            &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(depth_view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(hiz_mips[0]),
                },
            ],
        );
        {
            let mut cp = encoder.begin_compute_pass("HiZBuildMip0");
            cp.set_pipeline(self.pipe_from_depth);
            cp.set_bind_group(0, bg0);
            cp.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        rhi.destroy_bind_group(bg0);

        for mip in 1..hiz_mips.len() {
            w = (w / 2).max(1);
            h = (h / 2).max(1);
            let bg = rhi.create_bind_group(
                "HiZMipBG",
                self.bgl_downsample,
                &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::TextureView(hiz_mips[mip - 1]),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::TextureView(hiz_mips[mip]),
                    },
                ],
            );
            {
                let mut cp = encoder.begin_compute_pass("HiZDownsampleMip");
                cp.set_pipeline(self.pipe_downsample);
                cp.set_bind_group(0, bg);
                cp.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
            }
            rhi.destroy_bind_group(bg);
        }
    }
}
