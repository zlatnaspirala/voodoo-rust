#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderTier {
    /// Native Vulkan/DX12/Metal or experimental WebGPU with subgroups + multi-draw indirect.
    Tier1SubgroupMdi,
    /// Standard WebGPU 1.0 / GLES 3.1+ fallback: compute culling + atomic compaction + per-bucket indirect draws.
    Tier2StandardIndirect,
    /// Compatibility direct-draw forward path for WebGL 2.0 (Android TV browsers/WebView), OpenGL ES 3.0, and SBCs without compute/SSBOs.
    Tier3DirectCompat,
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
    pub compute_supported: bool,
    pub indirect_draw_supported: bool,
    pub storage_buffers_in_vertex: bool,
    pub backend_name: &'static str,
    pub surface_format: crate::TextureFormat,
}

impl DeviceCaps {
    pub fn tier(&self) -> RenderTier {
        if !self.compute_supported
            || !self.indirect_draw_supported
            || !self.storage_buffers_in_vertex
            || !self.indirect_first_instance
        {
            RenderTier::Tier3DirectCompat
        } else if self.subgroups && self.multi_draw_indirect {
            RenderTier::Tier1SubgroupMdi
        } else {
            RenderTier::Tier2StandardIndirect
        }
    }
}
