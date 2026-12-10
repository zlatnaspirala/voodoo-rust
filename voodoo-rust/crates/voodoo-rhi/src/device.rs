use crate::caps::DeviceCaps;
use crate::handles::*;
use crate::types::*;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RhiError {
    #[error("GPU adapter not found")]
    NoAdapter,
    #[error("GPU device initialization failed: {0}")]
    DeviceInit(String),
    #[error("Shader compilation failed: {0}")]
    ShaderCompile(String),
    #[error("Invalid handle used in RHI call")]
    InvalidHandle,
    #[error("Surface error: {0}")]
    Surface(String),
}

pub trait RhiRenderPass {
    fn set_pipeline(&mut self, pipeline: RenderPipelineHandle);
    fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle);
    fn set_vertex_buffer(&mut self, slot: u32, buffer: BufferHandle, offset: u64);
    fn set_index_buffer_u32(&mut self, buffer: BufferHandle, offset: u64);
    fn draw(&mut self, vertices: u32, instances: u32, first_vertex: u32, first_instance: u32);
    fn draw_indexed(&mut self, indices: u32, instances: u32, first_index: u32, base_vertex: i32, first_instance: u32);
    fn draw_indexed_indirect(&mut self, indirect_buffer: BufferHandle, indirect_offset: u64);
    fn multi_draw_indexed_indirect_count(
        &mut self,
        indirect_buffer: BufferHandle,
        indirect_offset: u64,
        count_buffer: BufferHandle,
        count_offset: u64,
        max_count: u32,
    );
}

pub trait RhiComputePass {
    fn set_pipeline(&mut self, pipeline: ComputePipelineHandle);
    fn set_bind_group(&mut self, index: u32, bind_group: BindGroupHandle);
    fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32);
}

pub trait RhiCommandEncoder {
    fn begin_render_pass<'a>(
        &'a mut self,
        desc: &RenderPassDescriptor<'a>,
    ) -> Box<dyn RhiRenderPass + 'a>;

    fn begin_compute_pass<'a>(&'a mut self, label: &'a str) -> Box<dyn RhiComputePass + 'a>;

    fn clear_buffer(&mut self, buffer: BufferHandle, offset: u64, size: Option<u64>);

    fn copy_buffer_to_buffer(
        &mut self,
        src: BufferHandle,
        src_offset: u64,
        dst: BufferHandle,
        dst_offset: u64,
        size: u64,
    );

    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any>;
}

/// GPU device used by the frame owner on the thread that created it.
///
/// The trait deliberately has no `Send`/`Sync` bounds: browser GPU devices and
/// surfaces are thread-affine, and the engine does not transfer devices across
/// threads. Backends that support cross-thread resource access can provide that
/// separately without making it a requirement for every implementation.
pub trait RhiDevice {
    fn caps(&self) -> DeviceCaps;
    fn resize_surface(&mut self, width: u32, height: u32);
    fn surface_size(&self) -> (u32, u32);

    fn create_buffer(&mut self, desc: &BufferDescriptor<'_>, initial_data: Option<&[u8]>) -> BufferHandle;
    fn write_buffer(&mut self, buffer: BufferHandle, offset: u64, data: &[u8]);
    fn destroy_buffer(&mut self, buffer: BufferHandle);

    fn create_texture(&mut self, desc: &TextureDescriptor<'_>) -> TextureHandle;
    fn write_texture_2d(
        &mut self,
        texture: TextureHandle,
        mip_level: u32,
        layer: u32,
        width: u32,
        height: u32,
        bytes_per_row: u32,
        data: &[u8],
    );
    fn write_texture_region_2d(
        &mut self,
        _texture: TextureHandle,
        _x: u32,
        _y: u32,
        _width: u32,
        _height: u32,
        _bytes_per_row: u32,
        _data: &[u8],
    ) -> bool {
        false
    }
    fn create_texture_view(&mut self, desc: &TextureViewDescriptor<'_>) -> TextureViewHandle;
    fn destroy_texture(&mut self, texture: TextureHandle);
    fn destroy_texture_view(&mut self, view: TextureViewHandle);

    fn create_sampler(&mut self, desc: &SamplerDescriptor<'_>) -> SamplerHandle;
    fn create_shader_wgsl(&mut self, label: &str, wgsl: &str) -> Result<ShaderHandle, RhiError>;
    fn create_bind_group_layout(
        &mut self,
        label: &str,
        entries: &[BindGroupLayoutEntry],
    ) -> BindGroupLayoutHandle;
    fn create_bind_group(
        &mut self,
        label: &str,
        layout: BindGroupLayoutHandle,
        entries: &[BindGroupEntry],
    ) -> BindGroupHandle;
    fn destroy_bind_group(&mut self, bg: BindGroupHandle);

    fn create_render_pipeline(&mut self, desc: &RenderPipelineDescriptor<'_>) -> RenderPipelineHandle;
    fn create_compute_pipeline(&mut self, desc: &ComputePipelineDescriptor<'_>) -> ComputePipelineHandle;

    fn acquire_surface_view(&mut self) -> Result<TextureViewHandle, RhiError>;
    fn create_command_encoder(&mut self, label: &str) -> Box<dyn RhiCommandEncoder>;
    fn submit_and_present(
        &mut self,
        encoder: Box<dyn RhiCommandEncoder>,
        surface_view: TextureViewHandle,
    );
}
