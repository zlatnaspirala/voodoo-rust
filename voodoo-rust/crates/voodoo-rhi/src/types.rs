use crate::handles::{
    BindGroupLayoutHandle, BufferHandle, ShaderHandle, TextureHandle, TextureViewHandle,
};
use bitflags::bitflags;
use bytemuck::{Pod, Zeroable};

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct BufferUsage: u32 {
        const VERTEX   = 1 << 0;
        const INDEX    = 1 << 1;
        const UNIFORM  = 1 << 2;
        const STORAGE  = 1 << 3;
        const INDIRECT = 1 << 4;
        const COPY_SRC = 1 << 5;
        const COPY_DST = 1 << 6;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TextureUsage: u32 {
        const SAMPLED         = 1 << 0;
        const STORAGE_BINDING = 1 << 1;
        const RENDER_TARGET   = 1 << 2;
        const COPY_SRC        = 1 << 3;
        const COPY_DST        = 1 << 4;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ShaderStages: u32 {
        const VERTEX   = 1 << 0;
        const FRAGMENT = 1 << 1;
        const COMPUTE  = 1 << 2;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureFormat {
    Bgra8UnormSrgb,
    Rgba8UnormSrgb,
    Rgba8Unorm,
    Rgba16Float,
    Rg16Float,
    Rg32Float,
    R32Float,
    Depth32Float,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureDimension {
    D2,
    D2Array,
    D3,
    Cube,
}

#[derive(Debug, Clone, Copy)]
pub struct TextureDescriptor<'a> {
    pub label: &'a str,
    pub width: u32,
    pub height: u32,
    pub depth_or_layers: u32,
    pub mip_levels: u32,
    pub format: TextureFormat,
    pub usage: TextureUsage,
    pub dimension: TextureDimension,
}

#[derive(Debug, Clone, Copy)]
pub struct TextureViewDescriptor<'a> {
    pub label: &'a str,
    pub texture: TextureHandle,
    pub base_mip_level: u32,
    pub mip_level_count: u32,
    pub base_array_layer: u32,
    pub array_layer_count: u32,
    pub dimension: TextureDimension,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    Nearest,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressMode {
    ClampToEdge,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareFunction {
    Less,
    LessEqual,
    GreaterEqual,
}

#[derive(Debug, Clone, Copy)]
pub struct SamplerDescriptor<'a> {
    pub label: &'a str,
    pub mag_filter: FilterMode,
    pub min_filter: FilterMode,
    pub mipmap_filter: FilterMode,
    pub address_mode: AddressMode,
    pub compare: Option<CompareFunction>,
}

#[derive(Debug, Clone, Copy)]
pub struct BufferDescriptor<'a> {
    pub label: &'a str,
    pub size: u64,
    pub usage: BufferUsage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingKind {
    UniformBuffer,
    StorageBuffer { read_only: bool },
    SampledTexture { dimension: TextureDimension, filterable: bool },
    DepthTexture { dimension: TextureDimension },
    StorageTexture { format: TextureFormat, dimension: TextureDimension },
    Sampler { comparison: bool },
}

#[derive(Debug, Clone, Copy)]
pub struct BindGroupLayoutEntry {
    pub binding: u32,
    pub visibility: ShaderStages,
    pub kind: BindingKind,
}

#[derive(Debug, Clone, Copy)]
pub enum BindingResource {
    Buffer {
        buffer: BufferHandle,
        offset: u64,
        size: Option<u64>,
    },
    TextureView(TextureViewHandle),
    Sampler(crate::handles::SamplerHandle),
}

#[derive(Debug, Clone, Copy)]
pub struct BindGroupEntry {
    pub binding: u32,
    pub resource: BindingResource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexFormat {
    Float32x2,
    Float32x3,
    Float32x4,
    Uint32,
}

#[derive(Debug, Clone, Copy)]
pub struct VertexAttributeDesc {
    pub location: u32,
    pub offset: u64,
    pub format: VertexFormat,
}

#[derive(Debug, Clone, Copy)]
pub struct VertexBufferLayoutDesc<'a> {
    pub array_stride: u64,
    pub attributes: &'a [VertexAttributeDesc],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CullMode {
    None,
    Front,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendMode {
    Opaque,
    Alpha,
    PremultipliedAlpha,
    Additive,
}

#[derive(Debug, Clone, Copy)]
pub struct ColorTargetDesc {
    pub format: TextureFormat,
    pub blend: BlendMode,
}

#[derive(Debug, Clone, Copy)]
pub struct DepthStencilDesc {
    pub format: TextureFormat,
    pub depth_write: bool,
    pub depth_compare: CompareFunction,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderPipelineDescriptor<'a> {
    pub label: &'a str,
    pub layouts: &'a [BindGroupLayoutHandle],
    pub vertex_shader: ShaderHandle,
    pub vertex_entry: &'a str,
    pub fragment_shader: Option<ShaderHandle>,
    pub fragment_entry: Option<&'a str>,
    pub vertex_buffers: &'a [VertexBufferLayoutDesc<'a>],
    pub color_targets: &'a [ColorTargetDesc],
    pub depth_stencil: Option<DepthStencilDesc>,
    pub cull_mode: CullMode,
}

#[derive(Debug, Clone, Copy)]
pub struct ComputePipelineDescriptor<'a> {
    pub label: &'a str,
    pub layouts: &'a [BindGroupLayoutHandle],
    pub shader: ShaderHandle,
    pub entry_point: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub enum LoadOp<T> {
    Load,
    Clear(T),
}

#[derive(Debug, Clone, Copy)]
pub struct ColorAttachment {
    pub view: TextureViewHandle,
    pub load: LoadOp<[f32; 4]>,
    pub store: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct DepthAttachment {
    pub view: TextureViewHandle,
    pub depth_load: LoadOp<f32>,
    pub depth_store: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderPassDescriptor<'a> {
    pub label: &'a str,
    pub color_attachments: &'a [ColorAttachment],
    pub depth_attachment: Option<DepthAttachment>,
}

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct DrawIndexedIndirectArgs {
    pub index_count: u32,
    pub instance_count: u32,
    pub first_index: u32,
    pub base_vertex: i32,
    pub first_instance: u32,
}
