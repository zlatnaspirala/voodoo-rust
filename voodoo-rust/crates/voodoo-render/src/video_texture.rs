//! Reusable GPU storage for frames produced by runtime video sources.
//!
//! The texture/view pair is retained across frame uploads. It is recreated only when source
//! dimensions change; ordinary frames update the existing allocation in place.

use voodoo_rhi::*;

pub struct VideoTexture {
    texture: TextureHandle,
    view: TextureViewHandle,
    width: u32,
    height: u32,
    sequence: u64,
}

impl VideoTexture {
    pub fn new(rhi: &mut dyn RhiDevice, width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let texture = rhi.create_texture(&TextureDescriptor {
            label: "VideoTextureRGBA8",
            width,
            height,
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsage::SAMPLED | TextureUsage::COPY_DST,
            dimension: TextureDimension::D2,
        });
        let view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "VideoTextureView",
            texture,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });
        rhi.write_texture_2d(texture, 0, 0, width, height, width * 4, &vec![0; width as usize * height as usize * 4]);
        Self { texture, view, width, height, sequence: 0 }
    }

    pub fn upload_rgba8(
        &mut self,
        rhi: &mut dyn RhiDevice,
        width: u32,
        height: u32,
        sequence: u64,
        rgba8: &[u8],
    ) -> bool {
        let width = width.max(1);
        let height = height.max(1);
        if rgba8.len() != width as usize * height as usize * 4 || sequence <= self.sequence {
            return false;
        }
        if width != self.width || height != self.height {
            rhi.destroy_texture_view(self.view);
            rhi.destroy_texture(self.texture);
            self.texture = rhi.create_texture(&TextureDescriptor {
                label: "VideoTextureRGBA8",
                width,
                height,
                depth_or_layers: 1,
                mip_levels: 1,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsage::SAMPLED | TextureUsage::COPY_DST,
                dimension: TextureDimension::D2,
            });
            self.view = rhi.create_texture_view(&TextureViewDescriptor {
                label: "VideoTextureView",
                texture: self.texture,
                base_mip_level: 0,
                mip_level_count: 1,
                base_array_layer: 0,
                array_layer_count: 1,
                dimension: TextureDimension::D2,
            });
            self.width = width;
            self.height = height;
        }
        rhi.write_texture_2d(self.texture, 0, 0, width, height, width * 4, rgba8);
        self.sequence = sequence;
        true
    }

    pub fn view(&self) -> TextureViewHandle { self.view }
    pub fn texture(&self) -> TextureHandle { self.texture }
    pub fn dimensions(&self) -> (u32, u32) { (self.width, self.height) }
    pub fn sequence(&self) -> u64 { self.sequence }

    pub fn destroy(self, rhi: &mut dyn RhiDevice) {
        rhi.destroy_texture_view(self.view);
        rhi.destroy_texture(self.texture);
    }
}
