#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderTier {
    /// Native Vulkan/DX12/Metal or experimental WebGPU with subgroups + multi-draw indirect.
    Tier1SubgroupMdi,
    /// Standard WebGPU 1.0 fallback: compute culling + atomic compaction + per-bucket indirect draws.
    Tier2StandardIndirect,
}

#[derive(Debug, Clone, Copy)]
pub struct DeviceCaps {
    pub subgroups: bool,
    pub subgroup_min_size: u32,
    pub subgroup_max_size: u32,
    pub multi_draw_indirect: bool,
    pub indirect_first_instance: bool,
    pub float32_filterable: bool,
    pub timestamp_query: bool,
    pub surface_format: crate::TextureFormat,
}

impl DeviceCaps {
    pub fn tier(&self) -> RenderTier {
        if self.subgroups && self.multi_draw_indirect {
            RenderTier::Tier1SubgroupMdi
        } else {
            RenderTier::Tier2StandardIndirect
        }
    }
}
