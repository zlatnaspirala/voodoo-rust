use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use egui::{ClippedPrimitive, ImageData, TextureId, epaint::Primitive};
use voodoo_rhi::*;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct ScreenUniform {
    size: [f32; 2],
    _pad: [f32; 2],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct EguiVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: u32,
}

struct GpuTexEntry {
    tex: TextureHandle,
    view: TextureViewHandle,
    bg: BindGroupHandle,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

struct EguiDrawCmd {
    bg: BindGroupHandle,
    index_offset: u32,
    index_count: u32,
    base_vertex: i32,
}

pub struct EguiRhiRenderer {
    bgl: BindGroupLayoutHandle,
    pipeline: RenderPipelineHandle,
    uniform_buf: BufferHandle,
    sampler: SamplerHandle,
    textures: HashMap<TextureId, GpuTexEntry>,
    vb: BufferHandle,
    ib: BufferHandle,
    vb_cap_bytes: u64,
    ib_cap_bytes: u64,
    verts_scratch: Vec<EguiVertex>,
    indices_scratch: Vec<u32>,
    cmds_scratch: Vec<EguiDrawCmd>,
    tex_rgba_scratch: Vec<u8>,
}

impl EguiRhiRenderer {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let caps = rhi.caps();
        let bgl = rhi.create_bind_group_layout(
            "EguiBGL",
            &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX,
                    kind: BindingKind::UniformBuffer,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::SampledTexture {
                        dimension: TextureDimension::D2,
                        filterable: true,
                    },
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    kind: BindingKind::Sampler { comparison: false },
                },
            ],
        );
        let shader = rhi
            .create_shader_wgsl("egui", include_str!("egui.wgsl"))
            .expect("egui.wgsl");
        let attrs = [
            VertexAttributeDesc {
                location: 0,
                offset: 0,
                format: VertexFormat::Float32x2,
            },
            VertexAttributeDesc {
                location: 1,
                offset: 8,
                format: VertexFormat::Float32x2,
            },
            VertexAttributeDesc {
                location: 2,
                offset: 16,
                format: VertexFormat::Uint32,
            },
        ];
        let pipeline = rhi.create_render_pipeline(&RenderPipelineDescriptor {
            label: "EguiPipeline",
            layouts: &[bgl],
            vertex_shader: shader,
            vertex_entry: "vs_egui",
            fragment_shader: Some(shader),
            fragment_entry: Some("fs_egui"),
            vertex_buffers: &[VertexBufferLayoutDesc {
                array_stride: std::mem::size_of::<EguiVertex>() as u64,
                attributes: &attrs,
            }],
            color_targets: &[ColorTargetDesc {
                format: caps.surface_format,
                blend: BlendMode::PremultipliedAlpha,
            }],
            depth_stencil: None,
            cull_mode: CullMode::None,
        });
        let uniform_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "EguiScreenUniform",
                size: 16,
                usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
            },
            None,
        );
        let sampler = rhi.create_sampler(&SamplerDescriptor {
            label: "EguiSampler",
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Nearest,
            address_mode: AddressMode::ClampToEdge,
            compare: None,
        });
        let vb_cap_bytes = 2 * 1024 * 1024;
        let ib_cap_bytes = 1024 * 1024;
        let vb = rhi.create_buffer(
            &BufferDescriptor {
                label: "EguiVB",
                size: vb_cap_bytes,
                usage: BufferUsage::VERTEX | BufferUsage::COPY_DST,
            },
            None,
        );
        let ib = rhi.create_buffer(
            &BufferDescriptor {
                label: "EguiIB",
                size: ib_cap_bytes,
                usage: BufferUsage::INDEX | BufferUsage::COPY_DST,
            },
            None,
        );

        Self {
            bgl,
            pipeline,
            uniform_buf,
            sampler,
            textures: HashMap::new(),
            vb,
            ib,
            vb_cap_bytes,
            ib_cap_bytes,
            verts_scratch: Vec::with_capacity(4096),
            indices_scratch: Vec::with_capacity(8192),
            cmds_scratch: Vec::with_capacity(64),
            tex_rgba_scratch: Vec::with_capacity(4096),
        }
    }

    pub fn update_textures(&mut self, rhi: &mut dyn RhiDevice, delta: &egui::TexturesDelta) {
        for (id, image_delta) in &delta.set {
            self.tex_rgba_scratch.clear();
            match &image_delta.image {
                ImageData::Color(c) => {
                    let needed = c.pixels.len() * 4;
                    let extra = needed.saturating_sub(self.tex_rgba_scratch.capacity());
                    if extra > 0 {
                        self.tex_rgba_scratch.reserve(extra);
                    }
                    for p in &c.pixels {
                        self.tex_rgba_scratch.extend_from_slice(&p.to_array());
                    }
                }
                ImageData::Font(f) => {
                    for p in f.srgba_pixels(None) {
                        self.tex_rgba_scratch.extend_from_slice(&p.to_array());
                    }
                }
            }
            let [w, h] = image_delta.image.size();
            if image_delta.pos.is_none() {
                if let Some(old) = self.textures.remove(id) {
                    rhi.destroy_bind_group(old.bg);
                    rhi.destroy_texture_view(old.view);
                    rhi.destroy_texture(old.tex);
                }
                let tex = rhi.create_texture(&TextureDescriptor {
                    label: "EguiTex",
                    width: w as u32,
                    height: h as u32,
                    depth_or_layers: 1,
                    mip_levels: 1,
                    format: TextureFormat::Rgba8Unorm,
                    usage: TextureUsage::SAMPLED | TextureUsage::COPY_DST,
                    dimension: TextureDimension::D2,
                });
                rhi.write_texture_2d(
                    tex,
                    0,
                    0,
                    w as u32,
                    h as u32,
                    (w * 4) as u32,
                    &self.tex_rgba_scratch,
                );
                let view = rhi.create_texture_view(&TextureViewDescriptor {
                    label: "EguiTexView",
                    texture: tex,
                    base_mip_level: 0,
                    mip_level_count: 1,
                    base_array_layer: 0,
                    array_layer_count: 1,
                    dimension: TextureDimension::D2,
                });
                let bg = rhi.create_bind_group(
                    "EguiTexBG",
                    self.bgl,
                    &[
                        BindGroupEntry {
                            binding: 0,
                            resource: BindingResource::Buffer {
                                buffer: self.uniform_buf,
                                offset: 0,
                                size: None,
                            },
                        },
                        BindGroupEntry {
                            binding: 1,
                            resource: BindingResource::TextureView(view),
                        },
                        BindGroupEntry {
                            binding: 2,
                            resource: BindingResource::Sampler(self.sampler),
                        },
                    ],
                );
                self.textures.insert(
                    *id,
                    GpuTexEntry {
                        tex,
                        view,
                        bg,
                        width: w as u32,
                        height: h as u32,
                        pixels: self.tex_rgba_scratch.clone(),
                    },
                );
            } else if let Some(entry) = self.textures.get_mut(id) {
                if let Some([px, py]) = image_delta.pos {
                    let px = px as u32;
                    let py = py as u32;
                    let pw = w as u32;
                    let ph = h as u32;
                    if pw > 0 && ph > 0 {
                        let bpr = pw * 4;
                        let rgba = &self.tex_rgba_scratch;
                        for row in 0..ph {
                            let dst_y = py + row;
                            if dst_y >= entry.height {
                                break;
                            }
                            let copy_w = pw.min(entry.width.saturating_sub(px));
                            if copy_w == 0 {
                                continue;
                            }
                            let src_start = (row * pw * 4) as usize;
                            let dst_start = ((dst_y * entry.width + px) * 4) as usize;
                            let byte_len = (copy_w * 4) as usize;
                            if src_start + byte_len <= rgba.len()
                                && dst_start + byte_len <= entry.pixels.len()
                            {
                                entry.pixels[dst_start..dst_start + byte_len]
                                    .copy_from_slice(&rgba[src_start..src_start + byte_len]);
                            }
                        }
                        if !rhi.write_texture_region_2d(entry.tex, px, py, pw, ph, bpr, rgba) {
                            rhi.write_texture_2d(
                                entry.tex,
                                0,
                                0,
                                entry.width,
                                entry.height,
                                entry.width * 4,
                                &entry.pixels,
                            );
                        }
                    }
                }
            }
        }
        for id in &delta.free {
            if let Some(old) = self.textures.remove(id) {
                rhi.destroy_bind_group(old.bg);
                rhi.destroy_texture_view(old.view);
                rhi.destroy_texture(old.tex);
            }
        }
    }

    pub fn render(
        &mut self,
        rhi: &mut dyn RhiDevice,
        encoder: &mut dyn RhiCommandEncoder,
        surface_view: TextureViewHandle,
        primitives: &[ClippedPrimitive],
        screen_px: [u32; 2],
        ppp: f32,
    ) {
        let logical = [screen_px[0] as f32 / ppp, screen_px[1] as f32 / ppp];
        rhi.write_buffer(
            self.uniform_buf,
            0,
            bytes_of(&ScreenUniform {
                size: logical,
                _pad: [0.0; 2],
            }),
        );

        self.verts_scratch.clear();
        self.indices_scratch.clear();
        self.cmds_scratch.clear();

        for cp in primitives {
            if let Primitive::Mesh(mesh) = &cp.primitive {
                if let Some(tex_entry) = self.textures.get(&mesh.texture_id) {
                    let base_vertex = self.verts_scratch.len() as i32;
                    let index_offset = self.indices_scratch.len() as u32;
                    for v in &mesh.vertices {
                        let [r, g, b, a] = v.color.to_array();
                        let packed = (r as u32)
                            | ((g as u32) << 8)
                            | ((b as u32) << 16)
                            | ((a as u32) << 24);
                        self.verts_scratch.push(EguiVertex {
                            pos: [v.pos.x, v.pos.y],
                            uv: [v.uv.x, v.uv.y],
                            color: packed,
                        });
                    }
                    self.indices_scratch.extend_from_slice(&mesh.indices);
                    self.cmds_scratch.push(EguiDrawCmd {
                        bg: tex_entry.bg,
                        index_offset,
                        index_count: mesh.indices.len() as u32,
                        base_vertex,
                    });
                }
            }
        }

        if self.cmds_scratch.is_empty() {
            return;
        }

        let vb_bytes = (self.verts_scratch.len() * std::mem::size_of::<EguiVertex>()) as u64;
        if vb_bytes > self.vb_cap_bytes {
            rhi.destroy_buffer(self.vb);
            self.vb_cap_bytes = vb_bytes.next_power_of_two();
            self.vb = rhi.create_buffer(
                &BufferDescriptor {
                    label: "EguiVB",
                    size: self.vb_cap_bytes,
                    usage: BufferUsage::VERTEX | BufferUsage::COPY_DST,
                },
                None,
            );
        }
        let ib_bytes = (self.indices_scratch.len() * std::mem::size_of::<u32>()) as u64;
        if ib_bytes > self.ib_cap_bytes {
            rhi.destroy_buffer(self.ib);
            self.ib_cap_bytes = ib_bytes.next_power_of_two();
            self.ib = rhi.create_buffer(
                &BufferDescriptor {
                    label: "EguiIB",
                    size: self.ib_cap_bytes,
                    usage: BufferUsage::INDEX | BufferUsage::COPY_DST,
                },
                None,
            );
        }

        rhi.write_buffer(self.vb, 0, cast_slice(&self.verts_scratch));
        rhi.write_buffer(self.ib, 0, cast_slice(&self.indices_scratch));

        let color_attachments = [ColorAttachment {
            view: surface_view,
            load: LoadOp::Load,
            store: true,
        }];
        let mut rp = encoder.begin_render_pass(&RenderPassDescriptor {
            label: "EguiOverlayPass",
            color_attachments: &color_attachments,
            depth_attachment: None,
        });
        rp.set_pipeline(self.pipeline);
        rp.set_vertex_buffer(0, self.vb, 0);
        rp.set_index_buffer_u32(self.ib, 0);
        for cmd in &self.cmds_scratch {
            rp.set_bind_group(0, cmd.bg);
            rp.draw_indexed(cmd.index_count, 1, cmd.index_offset, cmd.base_vertex, 0);
        }
    }
}
