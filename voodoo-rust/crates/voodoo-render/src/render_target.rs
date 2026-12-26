//! Renderer-owned, sampleable off-screen render targets.
//!
//! The manager keeps texture/view handles stable until a target's dimensions or formats
//! change. GPU resources are explicitly destroyed through the owning RHI device; this is
//! intentional because RHI handles are device/thread-affine and cannot be dropped safely.

use std::collections::BTreeMap;
use voodoo_rhi::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RenderTargetId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderTargetDescriptor {
    pub width: u32,
    pub height: u32,
    pub color_format: TextureFormat,
    pub depth_format: Option<TextureFormat>,
}

impl Default for RenderTargetDescriptor {
    fn default() -> Self {
        Self {
            width: 512,
            height: 512,
            color_format: TextureFormat::Rgba8Unorm,
            depth_format: Some(TextureFormat::Depth32Float),
        }
    }
}

impl RenderTargetDescriptor {
    fn normalized(self) -> Self {
        Self {
            width: self.width.max(1),
            height: self.height.max(1),
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RenderTargetSnapshot {
    pub id: RenderTargetId,
    pub descriptor: RenderTargetDescriptor,
    pub color_texture: TextureHandle,
    pub color_view: TextureViewHandle,
    pub depth_texture: Option<TextureHandle>,
    pub depth_view: Option<TextureViewHandle>,
}

struct RenderTarget {
    descriptor: RenderTargetDescriptor,
    color_texture: TextureHandle,
    color_view: TextureViewHandle,
    depth_texture: Option<TextureHandle>,
    depth_view: Option<TextureViewHandle>,
}

impl RenderTarget {
    fn create(rhi: &mut dyn RhiDevice, descriptor: RenderTargetDescriptor) -> Self {
        let descriptor = descriptor.normalized();
        let color_texture = rhi.create_texture(&TextureDescriptor {
            label: "VoodooRenderTargetColor",
            width: descriptor.width,
            height: descriptor.height,
            depth_or_layers: 1,
            mip_levels: 1,
            format: descriptor.color_format,
            usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2,
        });
        let color_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "VoodooRenderTargetColorView",
            texture: color_texture,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });

        let (depth_texture, depth_view) = if let Some(format) = descriptor.depth_format {
            let texture = rhi.create_texture(&TextureDescriptor {
                label: "VoodooRenderTargetDepth",
                width: descriptor.width,
                height: descriptor.height,
                depth_or_layers: 1,
                mip_levels: 1,
                format,
                usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
                dimension: TextureDimension::D2,
            });
            let view = rhi.create_texture_view(&TextureViewDescriptor {
                label: "VoodooRenderTargetDepthView",
                texture,
                base_mip_level: 0,
                mip_level_count: 1,
                base_array_layer: 0,
                array_layer_count: 1,
                dimension: TextureDimension::D2,
            });
            (Some(texture), Some(view))
        } else {
            (None, None)
        };

        Self {
            descriptor,
            color_texture,
            color_view,
            depth_texture,
            depth_view,
        }
    }

    fn snapshot(&self, id: RenderTargetId) -> RenderTargetSnapshot {
        RenderTargetSnapshot {
            id,
            descriptor: self.descriptor,
            color_texture: self.color_texture,
            color_view: self.color_view,
            depth_texture: self.depth_texture,
            depth_view: self.depth_view,
        }
    }

    fn destroy(self, rhi: &mut dyn RhiDevice) {
        rhi.destroy_texture_view(self.color_view);
        rhi.destroy_texture(self.color_texture);
        if let Some(view) = self.depth_view {
            rhi.destroy_texture_view(view);
        }
        if let Some(texture) = self.depth_texture {
            rhi.destroy_texture(texture);
        }
    }
}

/// Owns off-screen targets for cameras, mirrors, portals and other scene effects.
///
/// A target must not be sampled while it is bound as the active render destination. Call
/// `can_sample_while_rendering` before building a pass that reads another target's output.
#[derive(Default)]
pub struct RenderTargetManager {
    next_id: u64,
    targets: BTreeMap<RenderTargetId, RenderTarget>,
}

impl RenderTargetManager {
    pub fn create(
        &mut self,
        rhi: &mut dyn RhiDevice,
        descriptor: RenderTargetDescriptor,
    ) -> RenderTargetId {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let id = RenderTargetId(self.next_id);
        self.targets.insert(id, RenderTarget::create(rhi, descriptor));
        id
    }

    /// Returns true when the target was recreated. Unchanged descriptors preserve all handles.
    pub fn resize(
        &mut self,
        rhi: &mut dyn RhiDevice,
        id: RenderTargetId,
        descriptor: RenderTargetDescriptor,
    ) -> bool {
        let descriptor = descriptor.normalized();
        let Some(target) = self.targets.get(&id) else {
            return false;
        };
        if target.descriptor == descriptor {
            return false;
        }
        let replacement = RenderTarget::create(rhi, descriptor);
        let old = self.targets.insert(id, replacement).expect("target checked above");
        old.destroy(rhi);
        true
    }

    pub fn snapshot(&self, id: RenderTargetId) -> Option<RenderTargetSnapshot> {
        self.targets.get(&id).map(|target| target.snapshot(id))
    }

    pub fn color_view(&self, id: RenderTargetId) -> Option<TextureViewHandle> {
        self.targets.get(&id).map(|target| target.color_view)
    }

    pub fn depth_view(&self, id: RenderTargetId) -> Option<TextureViewHandle> {
        self.targets.get(&id).and_then(|target| target.depth_view)
    }

    /// Rejects sampling from the target currently used as a color or depth attachment.
    pub fn can_sample_while_rendering(
        &self,
        active_target: RenderTargetId,
        sampled_view: TextureViewHandle,
    ) -> bool {
        let Some(active) = self.targets.get(&active_target) else {
            return false;
        };
        sampled_view != active.color_view
            && active.depth_view != Some(sampled_view)
    }

    pub fn remove(&mut self, rhi: &mut dyn RhiDevice, id: RenderTargetId) -> bool {
        let Some(target) = self.targets.remove(&id) else {
            return false;
        };
        target.destroy(rhi);
        true
    }

    /// Releases every target. Call before destroying the RHI device.
    pub fn clear(&mut self, rhi: &mut dyn RhiDevice) {
        let targets = std::mem::take(&mut self.targets);
        for (_, target) in targets {
            target.destroy(rhi);
        }
    }

    pub fn len(&self) -> usize {
        self.targets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_normalization_clamps_zero_dimensions() {
        let descriptor = RenderTargetDescriptor {
            width: 0,
            height: 0,
            color_format: TextureFormat::Rgba8Unorm,
            depth_format: None,
        }
        .normalized();
        assert_eq!(descriptor.width, 1);
        assert_eq!(descriptor.height, 1);
    }
}
