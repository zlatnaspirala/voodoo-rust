use slotmap::new_key_type;

new_key_type! {
    pub struct BufferHandle;
    pub struct TextureHandle;
    pub struct TextureViewHandle;
    pub struct SamplerHandle;
    pub struct ShaderHandle;
    pub struct BindGroupLayoutHandle;
    pub struct BindGroupHandle;
    pub struct RenderPipelineHandle;
    pub struct ComputePipelineHandle;
}
