pub mod gpu_types;
pub mod graph;
pub mod mega_buffer;
pub mod passes;
pub mod renderer;
pub mod render_target;
pub mod splat_pool;
pub mod sprite_atlas;
pub mod texture_atlas;
pub mod video_texture;

pub use gpu_types::*;
pub use mega_buffer::MegaGeometryPool;
pub use passes::CullModeKind;
pub use renderer::{RenderSettings, VoodooRenderer};
pub use render_target::{RenderTargetDescriptor, RenderTargetId, RenderTargetManager, RenderTargetSnapshot};
#[cfg(feature = "debug-stats")]
pub use renderer::RenderStats;
pub use splat_pool::SplatPool;
pub use video_texture::VideoTexture;
pub use sprite_atlas::generate_default_sprite_atlas;


#[cfg(test)]
mod material_shader_validation_tests {
    fn validate_wgsl(label: &str, source: &str) {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{label} WGSL parse failed: {}", error.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|error| panic!("{label} WGSL validation failed: {error}"));
    }

    #[test]
    fn pbr_material_shaders_validate() {
        validate_wgsl("forward_pbr", include_str!("shaders/forward_pbr.wgsl"));
        validate_wgsl("prepass", include_str!("shaders/prepass.wgsl"));
        validate_wgsl("compat_forward", include_str!("shaders/compat_forward.wgsl"));
    }
}
