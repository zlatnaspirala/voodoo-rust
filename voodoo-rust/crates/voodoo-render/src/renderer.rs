use crate::gpu_types::{GpuCameraUniforms, GpuInstance, GpuLight, GpuMaterial, GpuProbe};
use crate::graph::RenderGraph;
use crate::mega_buffer::MegaGeometryPool;
use crate::passes::*;
use crate::splat_pool::SplatPool;
use bytemuck::{bytes_of, cast_slice};
use glam::Mat4;
use voodoo_core::{CameraState, CameraUpdateMode, Frustum, LightKind, Scene};
use voodoo_gltf::{PbrMaterialAsset, PbrMaterialTextureSet};
use std::collections::HashMap;
use voodoo_rhi::*;

#[derive(Debug, Clone)]
pub struct RenderSettings {
    pub enable_hiz_occlusion: bool,
    pub enable_ssr: bool,
    pub enable_contact_shadows: bool,
    pub enable_planar_water: bool,
    pub enable_postfx: bool,
    pub enable_bloom: bool,
    pub enable_fxaa: bool,
    pub enable_motion_blur: bool,
    pub pcss_softness: f32,
    pub bloom_strength: f32,
    pub motion_blur_strength: f32,
    pub exposure: f32,
    pub cull_mode: CullModeKind,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            enable_hiz_occlusion: false,
            enable_ssr: true,
            enable_contact_shadows: true,
            enable_planar_water: true,
            enable_postfx: true,
            enable_bloom: true,
            enable_fxaa: true,
            enable_motion_blur: true,
            pcss_softness: 1.5,
            bloom_strength: 0.45,
            motion_blur_strength: 0.5,
            exposure: 1.15,
            cull_mode: CullModeKind::LodBuckets,
        }
    }
}

#[cfg(feature = "debug-stats")]
#[derive(Debug, Clone, Default)]
pub struct RenderStats {
    pub tier: &'static str,
    pub backend: &'static str,
    pub subgroups_active: bool,
    pub mdi_active: bool,
    pub total_instances: usize,
    pub splat_count: usize,
    pub light_count: usize,
    pub pass_count: usize,
}

struct FrameTargets {
    width: u32,
    height: u32,
    depth_tex: TextureHandle,
    depth_view: TextureViewHandle,
    normal_rough_tex: TextureHandle,
    normal_rough_view: TextureViewHandle,
    motion_tex: TextureHandle,
    motion_view: TextureViewHandle,
    hiz_tex: TextureHandle,
    hiz_full_view: TextureViewHandle,
    hiz_mip_views: Vec<TextureViewHandle>,
    hdr_tex: TextureHandle,
    hdr_view: TextureViewHandle,
    ssr_tex: Option<TextureHandle>,
    ssr_view: Option<TextureViewHandle>,
    ssr_hist_tex: Option<TextureHandle>,
    ssr_hist_view: Option<TextureViewHandle>,
    ssr_composite_tex: Option<TextureHandle>,
    ssr_composite_view: Option<TextureViewHandle>,
    post_ldr_tex: TextureHandle,
    post_ldr_view: TextureViewHandle,
}

impl FrameTargets {
    fn create(rhi: &mut dyn RhiDevice, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);

        let depth_tex = rhi.create_texture(&TextureDescriptor {
            label: "DepthBuffer",
            width: w,
            height: h,
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Depth32Float,
            usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2,
        });
        let depth_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "DepthView",
            texture: depth_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });

        let normal_rough_tex = rhi.create_texture(&TextureDescriptor {
            label: "NormalRoughness",
            width: w,
            height: h,
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2,
        });
        let normal_rough_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "NormalRoughnessView",
            texture: normal_rough_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });

        let motion_tex = rhi.create_texture(&TextureDescriptor {
            label: "MotionVectors",
            width: w,
            height: h,
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Rg16Float,
            usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2,
        });
        let motion_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "MotionView",
            texture: motion_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });

        // Mip 0 covers each 2x2 depth block; ceil division preserves odd edge pixels.
        let hiz_w = w.div_ceil(2).max(1);
        let hiz_h = h.div_ceil(2).max(1);
        let hiz_mips = ((hiz_w.max(hiz_h) as f32).log2().floor() as u32 + 1).clamp(1, 8);
        let hiz_tex = rhi.create_texture(&TextureDescriptor {
            label: "HiZPyramid",
            width: hiz_w,
            height: hiz_h,
            depth_or_layers: 1,
            mip_levels: hiz_mips,
            format: TextureFormat::Rg32Float,
            usage: TextureUsage::STORAGE_BINDING | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2,
        });
        let hiz_full_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "HiZFullView",
            texture: hiz_tex,
            base_mip_level: 0,
            mip_level_count: hiz_mips,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });
        let hiz_mip_views = (0..hiz_mips)
            .map(|mip| {
                rhi.create_texture_view(&TextureViewDescriptor {
                    label: "HiZMipView",
                    texture: hiz_tex,
                    base_mip_level: mip,
                    mip_level_count: 1,
                    base_array_layer: 0,
                    array_layer_count: 1,
                    dimension: TextureDimension::D2,
                })
            })
            .collect();

        let make_hdr = |rhi: &mut dyn RhiDevice, label: &str| {
            let tex = rhi.create_texture(&TextureDescriptor {
                label,
                width: w,
                height: h,
                depth_or_layers: 1,
                mip_levels: 1,
                format: TextureFormat::Rgba16Float,
                usage: TextureUsage::RENDER_TARGET
                    | TextureUsage::STORAGE_BINDING
                    | TextureUsage::SAMPLED,
                dimension: TextureDimension::D2,
            });
            let view = rhi.create_texture_view(&TextureViewDescriptor {
                label,
                texture: tex,
                base_mip_level: 0,
                mip_level_count: 1,
                base_array_layer: 0,
                array_layer_count: 1,
                dimension: TextureDimension::D2,
            });
            (tex, view)
        };

        let (hdr_tex, hdr_view) = make_hdr(rhi, "SceneHDR");

        let surface_fmt = rhi.caps().surface_format;
        let post_ldr_tex = rhi.create_texture(&TextureDescriptor {
            label: "PostFxLDR",
            width: w,
            height: h,
            depth_or_layers: 1,
            mip_levels: 1,
            format: surface_fmt,
            usage: TextureUsage::RENDER_TARGET | TextureUsage::SAMPLED,
            dimension: TextureDimension::D2,
        });
        let post_ldr_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "PostFxLDRView",
            texture: post_ldr_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });

        Self {
            width: w,
            height: h,
            depth_tex,
            depth_view,
            normal_rough_tex,
            normal_rough_view,
            motion_tex,
            motion_view,
            hiz_tex,
            hiz_full_view,
            hiz_mip_views,
            hdr_tex,
            hdr_view,
            ssr_tex: None,
            ssr_view: None,
            ssr_hist_tex: None,
            ssr_hist_view: None,
            ssr_composite_tex: None,
            ssr_composite_view: None,
            post_ldr_tex,
            post_ldr_view,
        }
    }

    /// Lazily creates the full-resolution SSR output and temporal history targets.
    /// They remain cached after first use to avoid allocation churn when SSR is toggled.
    fn ensure_ssr_targets(&mut self, rhi: &mut dyn RhiDevice) {
        if self.ssr_view.is_some() && self.ssr_hist_view.is_some() {
            return;
        }

        let width = self.width.div_ceil(2).max(1);
        let height = self.height.div_ceil(2).max(1);
        let create_hdr = |rhi: &mut dyn RhiDevice, label: &str| {
            let texture = rhi.create_texture(&TextureDescriptor {
                label,
                width,
                height,
                depth_or_layers: 1,
                mip_levels: 1,
                format: TextureFormat::Rgba16Float,
                usage: TextureUsage::RENDER_TARGET
                    | TextureUsage::STORAGE_BINDING
                    | TextureUsage::SAMPLED,
                dimension: TextureDimension::D2,
            });
            let view = rhi.create_texture_view(&TextureViewDescriptor {
                label,
                texture,
                base_mip_level: 0,
                mip_level_count: 1,
                base_array_layer: 0,
                array_layer_count: 1,
                dimension: TextureDimension::D2,
            });
            (texture, view)
        };

        if self.ssr_view.is_none() {
            let (texture, view) = create_hdr(rhi, "SceneSSR");
            self.ssr_tex = Some(texture);
            self.ssr_view = Some(view);
        }
        if self.ssr_hist_view.is_none() {
            let (texture, view) = create_hdr(rhi, "SceneSSRHistoryHalf");
            self.ssr_hist_tex = Some(texture);
            self.ssr_hist_view = Some(view);
        }
        if self.ssr_composite_view.is_none() {
            let texture = rhi.create_texture(&TextureDescriptor {
                label: "SceneSSRComposite", width: self.width, height: self.height,
                depth_or_layers: 1, mip_levels: 1, format: TextureFormat::Rgba16Float,
                usage: TextureUsage::STORAGE_BINDING | TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET,
                dimension: TextureDimension::D2,
            });
            let view = rhi.create_texture_view(&TextureViewDescriptor {
                label: "SceneSSRCompositeView", texture, base_mip_level: 0, mip_level_count: 1,
                base_array_layer: 0, array_layer_count: 1, dimension: TextureDimension::D2,
            });
            self.ssr_composite_tex = Some(texture);
            self.ssr_composite_view = Some(view);
        }
    }

    fn destroy(self, rhi: &mut dyn RhiDevice) {
        rhi.destroy_texture_view(self.depth_view);
        rhi.destroy_texture(self.depth_tex);
        rhi.destroy_texture_view(self.normal_rough_view);
        rhi.destroy_texture(self.normal_rough_tex);
        rhi.destroy_texture_view(self.motion_view);
        rhi.destroy_texture(self.motion_tex);
        for v in self.hiz_mip_views {
            rhi.destroy_texture_view(v);
        }
        rhi.destroy_texture_view(self.hiz_full_view);
        rhi.destroy_texture(self.hiz_tex);
        rhi.destroy_texture_view(self.hdr_view);
        rhi.destroy_texture(self.hdr_tex);
        if let Some(view) = self.ssr_view {
            rhi.destroy_texture_view(view);
        }
        if let Some(texture) = self.ssr_tex {
            rhi.destroy_texture(texture);
        }
        if let Some(view) = self.ssr_hist_view {
            rhi.destroy_texture_view(view);
        }
        if let Some(texture) = self.ssr_hist_tex {
            rhi.destroy_texture(texture);
        }
        if let Some(view) = self.ssr_composite_view { rhi.destroy_texture_view(view); }
        if let Some(texture) = self.ssr_composite_tex { rhi.destroy_texture(texture); }
        rhi.destroy_texture_view(self.post_ldr_view);
        rhi.destroy_texture(self.post_ldr_tex);
    }
}

const MAX_GPU_INSTANCES: usize = 16384;
const MAX_GPU_LIGHTS: usize = 256;
const MAX_GPU_PROBES: usize = 32;

struct GpuDrivenPipeline {
    cam_buf: BufferHandle,
    instances_buf: BufferHandle,
    materials_buf: BufferHandle,
    lights_buf: BufferHandle,
    probes_buf: BufferHandle,
    targets: Option<FrameTargets>,
    hiz_valid: bool,
    cull_pass: CullPass,
    prepass: PrePass,
    hiz_pass: HiZPass,
    shadow_pass: ShadowPass,
    lighting_pass: LightingPass,
    reflection_pass: ReflectionPass,
    splat_pass: SplatPass,
    postfx_pass: PostFxPass,
    gpu_instances_scratch: Vec<GpuInstance>,
    gpu_lights_scratch: Vec<GpuLight>,
    gpu_probes_scratch: Vec<GpuProbe>,
    uploaded_lights: Vec<GpuLight>,
    uploaded_probes: Vec<GpuProbe>,
}

struct CompatPipelineState {
    depth_tex: TextureHandle,
    depth_view: TextureViewHandle,
    pass: CompatForwardPass,
    splat_pass: CompatSplatPass,
}

impl CompatPipelineState {
    fn create_depth(rhi: &mut dyn RhiDevice, w: u32, h: u32) -> (TextureHandle, TextureViewHandle) {
        let depth_tex = rhi.create_texture(&TextureDescriptor {
            label: "CompatDepthBuffer",
            width: w.max(1),
            height: h.max(1),
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Depth32Float,
            usage: TextureUsage::RENDER_TARGET,
            dimension: TextureDimension::D2,
        });
        let depth_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "CompatDepthView",
            texture: depth_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });
        (depth_tex, depth_view)
    }
}

enum ActiveBackendPath {
    GpuDriven(Box<GpuDrivenPipeline>),
    Tier3Compat(CompatPipelineState),
}

pub struct VoodooRenderer {
    pub settings: RenderSettings,
    #[cfg(feature = "debug-stats")]
    pub stats: RenderStats,
    pub geometry: MegaGeometryPool,
    pub splats: SplatPool,
    materials: Vec<GpuMaterial>,
    sprite_atlas_tex: TextureHandle,
    sprite_atlas_view: TextureViewHandle,
    material_atlas_tex: TextureHandle,
    material_atlas_view: TextureViewHandle,
    material_atlas_width: u32,
    material_atlas_height: u32,
    material_atlas_sampler: SamplerHandle,
    video_texture: crate::video_texture::VideoTexture,
    prev_view_proj: Mat4,
    backend_path: ActiveBackendPath,
    graph: RenderGraph,
    render_targets: crate::render_target::RenderTargetManager,
    camera_pass: Option<CompatForwardPass>,
    camera_targets_by_name: HashMap<String, crate::render_target::RenderTargetId>,
    camera_last_update: HashMap<String, f32>,
    camera_material_targets: HashMap<voodoo_core::MaterialId, String>,
}

impl VoodooRenderer {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let (w, h) = rhi.surface_size();
        let caps = rhi.caps();
        let geometry = MegaGeometryPool::new(rhi);
        let splats = SplatPool::new(rhi, caps.tier() != RenderTier::Tier3DirectCompat);

        let default_mat = GpuMaterial {
            base_color: [0.8, 0.82, 0.88, 1.0],
            emissive_ior: [0.0, 0.0, 0.0, 1.5],
            metallic_roughness_trans_pad: [0.15, 0.35, 0.0, 0.0],
            base_color_uv: [0.0; 4],
            normal_uv: [0.0; 4],
            roughness_uv: [0.0; 4],
            metallic_uv: [0.0; 4],
            ao_uv: [0.0; 4],
            orm_uv: [0.0; 4],
            displacement_uv: [0.0; 4],
            uv_scale_offset: [1.0, 1.0, 0.0, 0.0],
            texture_flags: [0; 4],
            extra_texture_flags: [0; 4],
        };

        let (atlas_w, atlas_h, atlas_rgba) = crate::sprite_atlas::generate_default_sprite_atlas();
        let sprite_atlas_tex = rhi.create_texture(&TextureDescriptor {
            label: "SpriteAtlasRGBA8",
            width: atlas_w,
            height: atlas_h,
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsage::SAMPLED | TextureUsage::COPY_DST,
            dimension: TextureDimension::D2,
        });
        rhi.write_texture_2d(
            sprite_atlas_tex,
            0,
            0,
            atlas_w,
            atlas_h,
            atlas_w * 4,
            &atlas_rgba,
        );
        let sprite_atlas_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "SpriteAtlasView",
            texture: sprite_atlas_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });

        // White fallback atlas keeps all material texture bindings valid before maps are assigned.
        let material_atlas_tex = rhi.create_texture(&TextureDescriptor {
            label: "MaterialTextureAtlas",
            width: 1,
            height: 1,
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsage::SAMPLED | TextureUsage::COPY_DST,
            dimension: TextureDimension::D2,
        });
        rhi.write_texture_2d(material_atlas_tex, 0, 0, 1, 1, 4, &[255, 255, 255, 255]);
        let material_atlas_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "MaterialTextureAtlasView",
            texture: material_atlas_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });
        let material_atlas_sampler = rhi.create_sampler(&SamplerDescriptor {
            label: "MaterialTextureAtlasSampler",
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Nearest,
            address_mode: AddressMode::ClampToEdge,
            compare: None,
        });
        let video_texture = crate::video_texture::VideoTexture::new(rhi, 1, 1);

        let backend_path = if caps.tier() == RenderTier::Tier3DirectCompat {
            let (depth_tex, depth_view) = CompatPipelineState::create_depth(rhi, w, h);
            let pass = CompatForwardPass::new(rhi);
            let splat_pass = CompatSplatPass::new(rhi);
            ActiveBackendPath::Tier3Compat(CompatPipelineState {
                depth_tex,
                depth_view,
                pass,
                splat_pass,
            })
        } else {
            let cam_buf = rhi.create_buffer(
                &BufferDescriptor {
                    label: "CameraUniforms",
                    size: std::mem::size_of::<GpuCameraUniforms>() as u64,
                    usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
                },
                None,
            );
            let instances_buf = rhi.create_buffer(
                &BufferDescriptor {
                    label: "GpuInstances",
                    size: (MAX_GPU_INSTANCES * std::mem::size_of::<GpuInstance>()) as u64,
                    usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
                },
                None,
            );
            let materials_buf = rhi.create_buffer(
                &BufferDescriptor {
                    label: "GpuMaterials",
                    size: 1024 * std::mem::size_of::<GpuMaterial>() as u64,
                    usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
                },
                Some(bytes_of(&default_mat)),
            );
            let lights_buf = rhi.create_buffer(
                &BufferDescriptor {
                    label: "GpuLights",
                    size: (MAX_GPU_LIGHTS * std::mem::size_of::<GpuLight>()) as u64,
                    usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
                },
                None,
            );
            let probes_buf = rhi.create_buffer(
                &BufferDescriptor {
                    label: "GpuProbes",
                    size: (MAX_GPU_PROBES * std::mem::size_of::<GpuProbe>()) as u64,
                    usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
                },
                None,
            );

            ActiveBackendPath::GpuDriven(Box::new(GpuDrivenPipeline {
                cam_buf,
                instances_buf,
                materials_buf,
                lights_buf,
                probes_buf,
                targets: Some(FrameTargets::create(rhi, w, h)),
                hiz_valid: false,
                cull_pass: CullPass::new(rhi, MAX_GPU_INSTANCES as u32),
                prepass: PrePass::new(rhi),
                hiz_pass: HiZPass::new(rhi),
                shadow_pass: ShadowPass::new(rhi, w, h, 2048),
                lighting_pass: LightingPass::new(rhi),
                reflection_pass: ReflectionPass::new(rhi),
                splat_pass: SplatPass::new(rhi),
                postfx_pass: PostFxPass::new(rhi),
                gpu_instances_scratch: Vec::with_capacity(256),
                gpu_lights_scratch: Vec::with_capacity(32),
                gpu_probes_scratch: Vec::with_capacity(8),
                uploaded_lights: Vec::with_capacity(32),
                uploaded_probes: Vec::with_capacity(8),
            }))
        };

        #[cfg(feature = "debug-stats")]
        let stats = RenderStats {
            tier: match caps.tier() {
                RenderTier::Tier1SubgroupMdi => "Tier 1 (Subgroups + MDI)",
                RenderTier::Tier2StandardIndirect => "Tier 2 (Standard Indirect)",
                RenderTier::Tier3DirectCompat => "Tier 3 (WebGL2 / GLES3 Compat)",
            },
            backend: caps.backend_name,
            subgroups_active: caps.subgroups,
            mdi_active: caps.multi_draw_indirect,
            ..Default::default()
        };

        Self {
            settings: RenderSettings::default(),
            #[cfg(feature = "debug-stats")]
            stats,
            geometry,
            splats,
            materials: vec![default_mat],
            sprite_atlas_tex,
            sprite_atlas_view,
            material_atlas_tex,
            material_atlas_view,
            material_atlas_width: 1,
            material_atlas_height: 1,
            material_atlas_sampler,
            video_texture,
            prev_view_proj: Mat4::IDENTITY,
            backend_path,
            graph: RenderGraph::new(),
            render_targets: crate::render_target::RenderTargetManager::default(),
            camera_pass: None,
            camera_targets_by_name: HashMap::new(),
            camera_last_update: HashMap::new(),
            camera_material_targets: HashMap::new(),
        }
    }

    /// Access the renderer-owned off-screen target manager.
    pub fn render_targets(&self) -> &crate::render_target::RenderTargetManager {
        &self.render_targets
    }

    /// Mutate off-screen targets. All operations must use this renderer's RHI device.
    pub fn render_targets_mut(&mut self) -> &mut crate::render_target::RenderTargetManager {
        &mut self.render_targets
    }

    /// Release camera/effect targets before the RHI device is destroyed.
    pub fn clear_render_targets(&mut self, rhi: &mut dyn RhiDevice) {
        self.render_targets.clear(rhi);
        self.camera_targets_by_name.clear();
        self.camera_last_update.clear();
    }

    /// Upload the newest RGBA8 frame for the currently selected video material source.
    /// The GPU allocation is reused while dimensions remain unchanged.
    pub fn upload_video_frame(
        &mut self,
        rhi: &mut dyn RhiDevice,
        width: u32,
        height: u32,
        sequence: u64,
        rgba8: &[u8],
    ) -> bool {
        self.video_texture.upload_rgba8(rhi, width, height, sequence, rgba8)
    }

    pub fn video_texture_view(&self) -> TextureViewHandle {
        self.video_texture.view()
    }

    /// Assigns a named scene-camera output to a material. The current renderer binds one
    /// shared camera-target view per frame; materials may share that target.
    pub fn set_material_camera_target(
        &mut self,
        rhi: &mut dyn RhiDevice,
        mat_id: voodoo_core::MaterialId,
        target: Option<String>,
    ) {
        let Some(material) = self.materials.get_mut(mat_id.0 as usize) else { return; };
        if let Some(target) = target.filter(|value| !value.trim().is_empty()) {
            let conflict = self.camera_material_targets.iter()
                .any(|(other_id, existing)| *other_id != mat_id && existing != &target);
            if conflict {
                log::warn!("[Render] Only one shared camera render target can be sampled by materials in this renderer pass; ignoring the additional target '{target}'.");
                material.extra_texture_flags[3] &= !4;
                self.camera_material_targets.remove(&mat_id);
            } else {
                material.extra_texture_flags[3] |= 4;
                self.camera_material_targets.insert(mat_id, target);
            }
        } else {
            material.extra_texture_flags[3] &= !4;
            self.camera_material_targets.remove(&mat_id);
        }
        if let ActiveBackendPath::GpuDriven(gpu) = &self.backend_path {
            rhi.write_buffer(gpu.materials_buf, 0, cast_slice(&self.materials));
        }
    }

    fn camera_material_texture_view(&self) -> TextureViewHandle {
        self.camera_material_targets.values().min()
            .and_then(|target| self.camera_render_target_view(target))
            .unwrap_or_else(|| self.video_texture.view())
    }

    /// Toggle live video sampling on a material. Bit 0 of extra_texture_flags.w remains
    /// reserved for DirectX normal maps; bit 1 selects the shared video texture.
    pub fn set_material_video_enabled(
        &mut self,
        rhi: &mut dyn RhiDevice,
        mat_id: voodoo_core::MaterialId,
        enabled: bool,
    ) {
        let Some(material) = self.materials.get_mut(mat_id.0 as usize) else { return; };
        if enabled {
            material.extra_texture_flags[3] |= 2;
        } else {
            material.extra_texture_flags[3] &= !2;
        }
        if let ActiveBackendPath::GpuDriven(gpu) = &self.backend_path {
            rhi.write_buffer(gpu.materials_buf, 0, cast_slice(&self.materials));
        }
    }

    /// Replaces the engine-wide sprite-sheet texture atlas with custom RGBA8 pixel data.
    pub fn upload_sprite_atlas(
        &mut self,
        rhi: &mut dyn RhiDevice,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        let w = width.max(1);
        let h = height.max(1);
        rhi.destroy_texture_view(self.sprite_atlas_view);
        rhi.destroy_texture(self.sprite_atlas_tex);
        self.sprite_atlas_tex = rhi.create_texture(&TextureDescriptor {
            label: "SpriteAtlasCustomRGBA8",
            width: w,
            height: h,
            depth_or_layers: 1,
            mip_levels: 1,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsage::SAMPLED | TextureUsage::COPY_DST,
            dimension: TextureDimension::D2,
        });
        rhi.write_texture_2d(self.sprite_atlas_tex, 0, 0, w, h, w * 4, rgba);
        self.sprite_atlas_view = rhi.create_texture_view(&TextureViewDescriptor {
            label: "SpriteAtlasCustomView",
            texture: self.sprite_atlas_tex,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
            dimension: TextureDimension::D2,
        });
    }

    pub fn push_material(
        &mut self,
        rhi: &mut dyn RhiDevice,
        mat: &PbrMaterialAsset,
    ) -> voodoo_core::MaterialId {
        let idx = self.materials.len() as u32;
        self.materials.push(GpuMaterial {
            base_color: mat.base_color,
            emissive_ior: [mat.emissive[0], mat.emissive[1], mat.emissive[2], mat.ior],
            metallic_roughness_trans_pad: [mat.metallic, mat.roughness, mat.transmission, 0.0],
            base_color_uv: [0.0; 4],
            normal_uv: [0.0; 4],
            roughness_uv: [0.0; 4],
            metallic_uv: [0.0; 4],
            ao_uv: [0.0; 4],
            orm_uv: [0.0; 4],
            displacement_uv: [0.0; 4],
            uv_scale_offset: [1.0, 1.0, 0.0, 0.0],
            texture_flags: [0; 4],
            extra_texture_flags: [0; 4],
        });
        if let ActiveBackendPath::GpuDriven(gpu) = &self.backend_path {
            rhi.write_buffer(gpu.materials_buf, 0, cast_slice(&self.materials));
        }
        voodoo_core::MaterialId(idx)
    }

    /// Replaces the shared material texture atlas and updates per-material UV regions.
    /// Texture paths remain project-relative; missing atlas entries simply disable that map.
    pub fn upload_material_texture_atlas(
        &mut self,
        rhi: &mut dyn RhiDevice,
        atlas: &crate::texture_atlas::PackedTextureAtlas,
        material_sets: &HashMap<voodoo_core::MaterialId, PbrMaterialTextureSet>,
    ) {
        let width = atlas.width.max(1);
        let height = atlas.height.max(1);
        if atlas.rgba8.len() != width as usize * height as usize * 4 {
            return;
        }

        // Keep the atlas texture/view handles stable when its dimensions are unchanged.
        // Updating pixels in place preserves the renderer's cached bind groups.
        if width != self.material_atlas_width || height != self.material_atlas_height {
            rhi.destroy_texture_view(self.material_atlas_view);
            rhi.destroy_texture(self.material_atlas_tex);
            self.material_atlas_tex = rhi.create_texture(&TextureDescriptor {
                label: "MaterialTextureAtlas",
                width,
                height,
                depth_or_layers: 1,
                mip_levels: 1,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsage::SAMPLED | TextureUsage::COPY_DST,
                dimension: TextureDimension::D2,
            });
            self.material_atlas_view = rhi.create_texture_view(&TextureViewDescriptor {
                label: "MaterialTextureAtlasView",
                texture: self.material_atlas_tex,
                base_mip_level: 0,
                mip_level_count: 1,
                base_array_layer: 0,
                array_layer_count: 1,
                dimension: TextureDimension::D2,
            });
            self.material_atlas_width = width;
            self.material_atlas_height = height;
        }
        rhi.write_texture_2d(
            self.material_atlas_tex,
            0,
            0,
            width,
            height,
            width * 4,
            &atlas.rgba8,
        );

        for (material_id, textures) in material_sets {
            let Some(material) = self.materials.get_mut(material_id.0 as usize) else {
                continue;
            };
            let region = |path: &Option<String>| -> ([f32; 4], u32) {
                path.as_ref()
                    .and_then(|key| atlas.regions.get(key))
                    .map(|entry| (entry.uv_rect, 1))
                    .unwrap_or(([0.0; 4], 0))
            };
            let (base, has_base) = region(&textures.base_color);
            let (normal, has_normal) = region(&textures.normal);
            let (rough, has_rough) = region(&textures.roughness);
            let (metal, has_metal) = region(&textures.metallic);
            let (ao, has_ao) = region(&textures.ao);
            let (orm, has_orm) = region(&textures.orm);
            let (displacement, has_displacement) = region(&textures.displacement);
            material.base_color_uv = base;
            material.normal_uv = normal;
            material.roughness_uv = rough;
            material.metallic_uv = metal;
            material.ao_uv = ao;
            material.orm_uv = orm;
            material.displacement_uv = displacement;
            let scale = if textures.uv_scale == [0.0, 0.0] {
                [1.0, 1.0]
            } else {
                textures.uv_scale
            };
            material.uv_scale_offset = [
                scale[0],
                scale[1],
                textures.uv_offset[0],
                textures.uv_offset[1],
            ];
            material.texture_flags = [has_base, has_normal, has_rough, has_metal];
            material.extra_texture_flags = [
                has_ao,
                has_orm,
                has_displacement,
                (if matches!(textures.normal_map_type, voodoo_gltf::NormalMapType::DirectX) { 1 } else { 0 })
                    | (material.extra_texture_flags[3] & 6),
            ];
        }

        if let ActiveBackendPath::GpuDriven(gpu) = &self.backend_path {
            rhi.write_buffer(gpu.materials_buf, 0, cast_slice(&self.materials));
        }
    }

    /// Updates an existing PBR material slot live and uploads the modified materials buffer.
    pub fn update_material(
        &mut self,
        rhi: &mut dyn RhiDevice,
        mat_id: voodoo_core::MaterialId,
        base_color: [f32; 4],
        metallic: f32,
        roughness: f32,
        emissive: [f32; 3],
    ) {
        let idx = mat_id.0 as usize;
        let Some(mat) = self.materials.get_mut(idx) else {
            return;
        };
        mat.base_color = base_color;
        mat.emissive_ior[0] = emissive[0];
        mat.emissive_ior[1] = emissive[1];
        mat.emissive_ior[2] = emissive[2];
        mat.metallic_roughness_trans_pad[0] = metallic.clamp(0.0, 1.0);
        mat.metallic_roughness_trans_pad[1] = roughness.clamp(0.04, 1.0);
        if let ActiveBackendPath::GpuDriven(gpu) = &self.backend_path {
            rhi.write_buffer(gpu.materials_buf, 0, cast_slice(&self.materials));
        }
    }

    pub fn material_snapshot(
        &self,
        mat_id: voodoo_core::MaterialId,
    ) -> Option<([f32; 4], f32, f32, [f32; 3])> {
        let m = self.materials.get(mat_id.0 as usize)?;
        Some((
            m.base_color,
            m.metallic_roughness_trans_pad[0],
            m.metallic_roughness_trans_pad[1],
            [m.emissive_ior[0], m.emissive_ior[1], m.emissive_ior[2]],
        ))
    }

    pub fn resize(&mut self, rhi: &mut dyn RhiDevice, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        rhi.resize_surface(width, height);
        match &mut self.backend_path {
            ActiveBackendPath::GpuDriven(gpu) => {
                if let Some(old) = gpu.targets.take() {
                    old.destroy(rhi);
                }
                gpu.targets = Some(FrameTargets::create(rhi, width, height));
                gpu.hiz_valid = false;
                gpu.shadow_pass.resize(rhi, width, height);
                gpu.reflection_pass.resize(rhi, width, height);
            }
            ActiveBackendPath::Tier3Compat(compat) => {
                rhi.destroy_texture_view(compat.depth_view);
                rhi.destroy_texture(compat.depth_tex);
                let (dt, dv) = CompatPipelineState::create_depth(rhi, width, height);
                compat.depth_tex = dt;
                compat.depth_view = dv;
            }
        }
    }

    /// Returns the sampleable output of a named scene camera target.
    pub fn camera_render_target_view(&self, target: &str) -> Option<TextureViewHandle> {
        let id = self.camera_targets_by_name.get(target)?;
        self.render_targets.color_view(*id)
    }

    /// Forces a manually updated camera target to render on the next frame.
    pub fn mark_camera_target_dirty(&mut self, target: &str) {
        self.camera_last_update.remove(target);
    }

    fn render_scene_camera_targets(
        &mut self,
        rhi: &mut dyn RhiDevice,
        scene: &Scene,
        encoder: &mut dyn RhiCommandEncoder,
    ) {
        let cameras: Vec<_> = scene.scene_cameras.iter()
            .map(|(entity, camera)| (entity, camera.clone()))
            .collect();
        let live_targets: std::collections::HashSet<String> = cameras
            .iter()
            .map(|(_, camera)| camera.target.clone())
            .filter(|target| !target.trim().is_empty())
            .collect();
        let stale_targets: Vec<String> = self.camera_targets_by_name.keys()
            .filter(|target| !live_targets.contains(*target))
            .cloned()
            .collect();
        let mut materials_changed = false;
        for target in stale_targets {
            if let Some(id) = self.camera_targets_by_name.remove(&target) {
                self.render_targets.remove(rhi, id);
            }
            self.camera_last_update.remove(&target);
            let stale_materials: Vec<_> = self.camera_material_targets.iter()
                .filter_map(|(material_id, assigned)| (assigned == &target).then_some(*material_id))
                .collect();
            for material_id in stale_materials {
                self.camera_material_targets.remove(&material_id);
                if let Some(material) = self.materials.get_mut(material_id.0 as usize) {
                    material.extra_texture_flags[3] &= !4;
                    materials_changed = true;
                }
            }
        }
        if materials_changed {
            if let ActiveBackendPath::GpuDriven(gpu) = &self.backend_path {
                rhi.write_buffer(gpu.materials_buf, 0, cast_slice(&self.materials));
            }
        }

        let color_format = rhi.caps().surface_format;

        for (entity, camera_data) in cameras {
            if !camera_data.enabled
                || !scene.entities.get(entity).is_some_and(|meta| meta.active)
                || camera_data.target.trim().is_empty()
            {
                continue;
            }
            let width = camera_data.width.max(1);
            let height = camera_data.height.max(1);
            let descriptor = crate::render_target::RenderTargetDescriptor {
                width,
                height,
                color_format,
                depth_format: Some(TextureFormat::Depth32Float),
            };
            let (target_id, recreated) = if let Some(id) = self.camera_targets_by_name.get(&camera_data.target).copied() {
                let recreated = self.render_targets.resize(rhi, id, descriptor);
                (id, recreated)
            } else {
                let id = self.render_targets.create(rhi, descriptor);
                self.camera_targets_by_name.insert(camera_data.target.clone(), id);
                (id, true)
            };

            let last_update = self.camera_last_update.get(&camera_data.target).copied();
            let should_update = recreated || match camera_data.update_mode {
                CameraUpdateMode::EveryFrame => true,
                CameraUpdateMode::Interval { seconds } => last_update
                    .map(|last| scene.time_sec - last >= seconds.max(0.001))
                    .unwrap_or(true),
                CameraUpdateMode::Manual => last_update.is_none(),
            };
            if !should_update {
                continue;
            }

            let world = scene.transforms.world(entity).unwrap_or(Mat4::IDENTITY);
            let camera: CameraState = camera_data.camera_state(world, width, height);
            let Some(target) = self.render_targets.snapshot(target_id) else { continue; };
            let Some(depth_view) = target.depth_view else { continue; };

            if self.camera_pass.is_none() {
                self.camera_pass = Some(CompatForwardPass::new(rhi));
            }
            self.camera_pass.as_mut().expect("camera pass initialized").execute(
                rhi,
                encoder,
                scene,
                &camera,
                &mut self.geometry,
                &self.materials,
                self.sprite_atlas_view,
                self.material_atlas_view,
                self.video_texture.view(),
                self.video_texture.view(),
                target.color_view,
                depth_view,
                self.settings.exposure,
            );
            self.camera_last_update.insert(camera_data.target, scene.time_sec);
        }
    }

    pub fn render_frame(
        &mut self,
        rhi: &mut dyn RhiDevice,
        scene: &Scene,
        surface_view: TextureViewHandle,
        encoder: &mut dyn RhiCommandEncoder,
    ) {
        self.geometry.flush(rhi);
        self.graph.clear();
        self.render_scene_camera_targets(rhi, scene, encoder);
        let camera_material_view = self.camera_material_texture_view();

        match &mut self.backend_path {
            ActiveBackendPath::Tier3Compat(compat) => {
                let mut drawn = 0;
                self.graph.record("CompatForwardWebGL2", encoder, |enc| {
                    drawn = compat.pass.execute(
                        rhi,
                        enc,
                        scene,
                        &scene.camera,
                        &mut self.geometry,
                        &self.materials,
                        self.sprite_atlas_view,
                        self.material_atlas_view,
                        self.video_texture.view(),
                        camera_material_view,
                        surface_view,
                        compat.depth_view,
                        self.settings.exposure,
                    )
                });
                let mut splat_drawn = 0;
                if !scene.splat_instances.is_empty() {
                    self.graph.record("CompatGaussianSplats", encoder, |enc| {
                        splat_drawn = compat.splat_pass.execute(
                            rhi,
                            enc,
                            scene,
                            &mut self.splats,
                            surface_view,
                            compat.depth_view,
                            self.settings.exposure,
                        );
                    });
                }
                #[cfg(feature = "debug-stats")]
                {
                    self.stats.total_instances = drawn;
                    self.stats.splat_count = splat_drawn as usize;
                    self.stats.light_count = scene.lights.len();
                    self.stats.pass_count = self.graph.executed_passes().len();
                }
            }
            ActiveBackendPath::GpuDriven(gpu) => {
                // SSR is optional. Avoid allocating its two full-resolution HDR targets
                // until the feature is enabled for the first time.
                if self.settings.enable_ssr {
                    if let Some(targets) = gpu.targets.as_mut() {
                        targets.ensure_ssr_targets(rhi);
                    }
                }

                // Water is optional scene content. Keep its half-resolution reflection
                // target unallocated until an enabled water plane is actually present.
                if self.settings.enable_planar_water {
                    if let Some(water) = scene.water.as_ref() {
                        if water.enabled {
                            if let Some(targets) = gpu.targets.as_ref() {
                                gpu.reflection_pass.ensure_planar_target(
                                    rhi,
                                    targets.width,
                                    targets.height,
                                );
                            }
                        }
                    }
                }

                let Some(targets) = gpu.targets.as_ref() else {
                    return;
                };

                // 1. Upload Camera Uniforms
                let view = scene.camera.view_matrix();
                let proj = scene.camera.proj_matrix();
                let vp = proj * view;
                let frustum = Frustum::from_view_proj(vp);
                let cam_u = GpuCameraUniforms {
                    view: view.to_cols_array_2d(),
                    proj: proj.to_cols_array_2d(),
                    view_proj: vp.to_cols_array_2d(),
                    inv_view_proj: vp.inverse().to_cols_array_2d(),
                    prev_view_proj: self.prev_view_proj.to_cols_array_2d(),
                    frustum_planes: frustum.planes.map(|p| p.to_array()),
                    position_time: [
                        scene.camera.position.x,
                        scene.camera.position.y,
                        scene.camera.position.z,
                        scene.time_sec,
                    ],
                    screen_near_far: [
                        targets.width as f32,
                        targets.height as f32,
                        scene.camera.near,
                        scene.camera.far,
                    ],
                };
                rhi.write_buffer(gpu.cam_buf, 0, bytes_of(&cam_u));
                self.prev_view_proj = vp;

                // 2. Upload flat SoA GpuInstances (zero per-frame heap allocation)
                gpu.gpu_instances_scratch.clear();
                let inst_cap = scene.instances.len().min(MAX_GPU_INSTANCES);
                if gpu.gpu_instances_scratch.capacity() < inst_cap {
                    gpu.gpu_instances_scratch.reserve(inst_cap);
                }
                for inst in scene.instances.iter().take(MAX_GPU_INSTANCES) {
                    let mut world = scene.transforms.world(inst.entity).unwrap_or(Mat4::IDENTITY);
                    let mut prev = scene.transforms.prev_world(inst.entity).unwrap_or(world);
                    if inst.sprite.enabled && inst.sprite.billboard_y {
                        let (s, _, t) = world.to_scale_rotation_translation();
                        let dx = scene.camera.position.x - t.x;
                        let dz = scene.camera.position.z - t.z;
                        let yaw = dx.atan2(dz);
                        world = Mat4::from_scale_rotation_translation(
                            s,
                            glam::Quat::from_rotation_y(yaw),
                            t,
                        );
                        prev = world;
                    }
                    let ws = inst.local_bounds.transformed(world);
                    let base_vtx = self.geometry.base_vertex_of(inst.mesh);
                    let has_morph = inst.vertex_anim.morph_base_vertex >= 0;
                    let morph_delta = if has_morph {
                        (inst.vertex_anim.morph_base_vertex - base_vtx) as f32
                    } else {
                        0.0
                    };
                    let flags = if inst.visible { 1 } else { 0 }
                        | if inst.cast_shadows { 2 } else { 0 }
                        | if inst.sprite.enabled { 4 } else { 0 };
                    gpu.gpu_instances_scratch.push(GpuInstance {
                        model: world.to_cols_array_2d(),
                        prev_model: prev.to_cols_array_2d(),
                        world_sphere: [ws.center.x, ws.center.y, ws.center.z, ws.radius],
                        anim_mode_speed_amp_freq: [
                            inst.vertex_anim.mode as u32 as f32,
                            inst.vertex_anim.speed,
                            inst.vertex_anim.amplitude,
                            inst.vertex_anim.frequency,
                        ],
                        morph_weight_delta_pad: [
                            inst.vertex_anim.morph_weight,
                            morph_delta,
                            if has_morph { 1.0 } else { 0.0 },
                            0.0,
                        ],
                        sprite_uv_rect: inst.sprite.uv_rect(scene.time_sec),
                        mesh_id: inst.mesh.0,
                        material_id: inst.material.0,
                        flags,
                        _pad: 0,
                    });
                }
                let instance_count = gpu.gpu_instances_scratch.len() as u32;
                let draw_capacity = if self.settings.cull_mode == CullModeKind::Meshlet64 {
                    gpu.gpu_instances_scratch
                        .iter()
                        .map(|inst| self.geometry.meshlet_count_of(inst.mesh_id).max(1))
                        .sum::<usize>()
                        .min(u32::MAX as usize) as u32
                } else {
                    instance_count
                };
                gpu.cull_pass.ensure_draw_capacity(rhi, draw_capacity);
                if !gpu.gpu_instances_scratch.is_empty() {
                    rhi.write_buffer(
                        gpu.instances_buf,
                        0,
                        cast_slice(&gpu.gpu_instances_scratch),
                    );
                }

                // 3. Upload flat Lights & Probes (zero-alloc scratch + dirty skip)
                let mut sun_dir = glam::Vec3::new(-0.45, -0.82, -0.35).normalize();
                gpu.gpu_lights_scratch.clear();
                for (_, l) in scene.lights.iter().take(MAX_GPU_LIGHTS) {
                    if l.kind == LightKind::Directional {
                        sun_dir = l.direction;
                    }
                    gpu.gpu_lights_scratch.push(GpuLight {
                        position_range: [l.position.x, l.position.y, l.position.z, l.range],
                        direction_kind: [
                            l.direction.x,
                            l.direction.y,
                            l.direction.z,
                            l.kind as u32 as f32,
                        ],
                        color_intensity: [l.color.x, l.color.y, l.color.z, l.intensity],
                        cone_shadow: [
                            l.inner_cone_cos,
                            l.outer_cone_cos,
                            if l.casts_shadows { 1.0 } else { 0.0 },
                            l.volumetric_scattering,
                        ],
                    });
                }
                let light_count = gpu.gpu_lights_scratch.len() as u32;
                if gpu.uploaded_lights != gpu.gpu_lights_scratch {
                    if !gpu.gpu_lights_scratch.is_empty() {
                        rhi.write_buffer(
                            gpu.lights_buf,
                            0,
                            cast_slice(&gpu.gpu_lights_scratch),
                        );
                    }
                    gpu.uploaded_lights.clear();
                    gpu.uploaded_lights.extend_from_slice(&gpu.gpu_lights_scratch);
                }

                gpu.gpu_probes_scratch.clear();
                for p in scene.probes.values().take(MAX_GPU_PROBES) {
                    gpu.gpu_probes_scratch.push(GpuProbe {
                        position_intensity: [
                            p.position.x,
                            p.position.y,
                            p.position.z,
                            p.intensity,
                        ],
                        box_extents_parallax: [
                            p.box_extents.x,
                            p.box_extents.y,
                            p.box_extents.z,
                            if p.parallax_corrected { 1.0 } else { 0.0 },
                        ],
                    });
                }
                if gpu.uploaded_probes != gpu.gpu_probes_scratch {
                    if !gpu.gpu_probes_scratch.is_empty() {
                        rhi.write_buffer(
                            gpu.probes_buf,
                            0,
                            cast_slice(&gpu.gpu_probes_scratch),
                        );
                    }
                    gpu.uploaded_probes.clear();
                    gpu.uploaded_probes.extend_from_slice(&gpu.gpu_probes_scratch);
                }

                gpu.shadow_pass.update_cascades(
                    rhi,
                    &scene.camera,
                    sun_dir,
                    self.settings.pcss_softness,
                    scene.time_sec,
                );

                // 4. Execute RenderGraph DAG
                self.graph.record("GPUCullAndLOD", encoder, |enc| {
                    gpu.cull_pass.execute(
                        rhi,
                        enc,
                        gpu.cam_buf,
                        gpu.instances_buf,
                        self.geometry.mesh_desc_buffer,
                        self.geometry.meshlet_buffer,
                        targets.hiz_full_view,
                        instance_count,
                        draw_capacity,
                        targets.hiz_mip_views.len() as u32,
                        self.settings.enable_hiz_occlusion && gpu.hiz_valid,
                        self.settings.cull_mode,
                    );
                });

                self.graph.record("DepthNormalMotionPrePass", encoder, |enc| {
                    gpu.prepass.execute(
                        rhi,
                        enc,
                        gpu.cam_buf,
                        gpu.instances_buf,
                        gpu.cull_pass.visible_indices_buf,
                        gpu.materials_buf,
                        self.geometry.vertex_buffer,
                        self.sprite_atlas_view,
                        self.material_atlas_view,
                        self.material_atlas_sampler,
                        self.geometry.index_buffer,
                        gpu.cull_pass.indirect_buf,
                        gpu.cull_pass.draw_count_buf,
                        instance_count,
                        draw_capacity,
                        targets.normal_rough_view,
                        targets.motion_view,
                        targets.depth_view,
                    );
                });

                if self.settings.enable_hiz_occlusion || self.settings.enable_ssr {
                    self.graph.record("HiZBuild", encoder, |enc| {
                        gpu.hiz_pass.execute(
                            rhi,
                            enc,
                            targets.depth_view,
                            &targets.hiz_mip_views,
                            targets.width,
                            targets.height,
                        );
                    });
                    // SSR consumes the pyramid independently of occlusion culling.
                    gpu.hiz_valid = self.settings.enable_hiz_occlusion;
                } else {
                    gpu.hiz_valid = false;
                }

                self.graph.record("SdsmAndCsmShadows", encoder, |enc| {
                    gpu.shadow_pass.execute_sdsm_and_csm(
                        rhi,
                        enc,
                        targets.depth_view,
                        gpu.instances_buf,
                        gpu.cull_pass.visible_indices_buf,
                        self.geometry.vertex_buffer,
                        self.geometry.index_buffer,
                        gpu.cull_pass.indirect_buf,
                        gpu.cull_pass.draw_count_buf,
                        instance_count,
                        draw_capacity,
                        targets.width,
                        targets.height,
                    );
                });

                if self.settings.enable_contact_shadows {
                    self.graph.record("ContactShadows", encoder, |enc| {
                        gpu.shadow_pass.execute_contact_shadows(
                            rhi,
                            enc,
                            gpu.cam_buf,
                            targets.depth_view,
                            targets.width,
                            targets.height,
                        );
                    });
                }

                self.graph.record("ClusterLightCull", encoder, |enc| {
                    gpu.lighting_pass.execute_cluster_cull(
                        rhi,
                        enc,
                        gpu.cam_buf,
                        gpu.lights_buf,
                        light_count,
                    );
                });

                self.graph.record("ClusteredForwardPBR", encoder, |enc| {
                    gpu.lighting_pass.execute_forward_pbr(
                        rhi,
                        enc,
                        gpu.cam_buf,
                        gpu.instances_buf,
                        gpu.cull_pass.visible_indices_buf,
                        gpu.materials_buf,
                        gpu.lights_buf,
                        gpu.shadow_pass.shadow_uniform_buf,
                        gpu.shadow_pass.csm_array_view,
                        gpu.shadow_pass.cmp_sampler,
                        gpu.shadow_pass.contact_view,
                        self.geometry.vertex_buffer,
                        self.sprite_atlas_view,
                        self.material_atlas_view,
                        self.material_atlas_sampler,
                        self.video_texture.view(),
                        self.material_atlas_sampler,
                        camera_material_view,
                        self.material_atlas_sampler,
                        self.geometry.index_buffer,
                        gpu.cull_pass.indirect_buf,
                        gpu.cull_pass.draw_count_buf,
                        instance_count,
                        draw_capacity,
                        targets.hdr_view,
                        targets.depth_view,
                    );
                });

                let final_hdr_view = if self.settings.enable_ssr {
                    self.graph.record("HiZStochasticSSR", encoder, |enc| {
                        gpu.reflection_pass.execute_ssr(
                            rhi,
                            enc,
                            gpu.cam_buf,
                            gpu.probes_buf,
                            targets.depth_view,
                            targets.hiz_full_view,
                            targets.normal_rough_view,
                            targets.motion_view,
                            targets.hdr_view,
                            targets.ssr_hist_view.expect("SSR history target initialized"),
                            targets.ssr_view.expect("SSR output target initialized"),
                            targets.ssr_composite_view.expect("SSR composite target initialized"),
                            targets.width,
                            targets.height,
                        );
                    });
                    targets.ssr_composite_view.expect("SSR composite target initialized")
                } else {
                    targets.hdr_view
                };

                if self.settings.enable_planar_water {
                    if let Some(water) = &scene.water {
                        self.graph.record("PlanarWater", encoder, |enc| {
                            gpu.reflection_pass.execute_planar_water(
                                rhi,
                                enc,
                                gpu.cam_buf,
                                water,
                                final_hdr_view,
                                targets.depth_view,
                            );
                        });
                    }
                }

                let visible_splats = if !scene.splat_instances.is_empty() {
                    self.splats.prepare_gpu_driven(rhi, scene, view, vp)
                } else {
                    0
                };
                if visible_splats > 0 {
                    self.graph.record("GaussianSplats", encoder, |enc| {
                        gpu.splat_pass.execute(
                            rhi,
                            enc,
                            gpu.cam_buf,
                            &self.splats,
                            visible_splats,
                            final_hdr_view,
                            targets.depth_view,
                        );
                    });
                }

                self.graph.record("PostFxPipeline", encoder, |enc| {
                    gpu.postfx_pass.execute(
                        rhi,
                        enc,
                        final_hdr_view,
                        targets.motion_view,
                        targets.post_ldr_view,
                        surface_view,
                        targets.width,
                        targets.height,
                        self.settings.bloom_strength,
                        self.settings.exposure,
                        self.settings.motion_blur_strength,
                        self.settings.enable_postfx,
                        self.settings.enable_bloom,
                        self.settings.enable_fxaa,
                        self.settings.enable_motion_blur,
                    );
                });

                #[cfg(feature = "debug-stats")]
                {
                    self.stats.total_instances = instance_count as usize;
                    self.stats.splat_count = visible_splats as usize;
                    self.stats.light_count = light_count as usize;
                    self.stats.pass_count = self.graph.executed_passes().len();
                }

                if self.settings.enable_ssr {
                    if let Some(targets_mut) = gpu.targets.as_mut() {
                        if targets_mut.ssr_view.is_some() && targets_mut.ssr_hist_view.is_some() {
                            std::mem::swap(&mut targets_mut.ssr_tex, &mut targets_mut.ssr_hist_tex);
                            std::mem::swap(&mut targets_mut.ssr_view, &mut targets_mut.ssr_hist_view);
                        }
                    }
                }
            }
        }
    }
}
