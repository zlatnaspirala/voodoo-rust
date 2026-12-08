use crate::gpu_types::{GpuLodDesc, GpuMeshDesc};
use bytemuck::cast_slice;
use voodoo_core::MeshId;
use voodoo_gltf::{GeometryBucket, Meshlet64, PackedVertex};
use voodoo_rhi::{BufferDescriptor, BufferHandle, BufferUsage, RhiDevice};
use std::collections::HashMap;

/// Unified Mega-Vertex / Mega-Index / Descriptor GPU pool enabling
/// single-bind indirect & multi-draw-indirect rendering across the entire scene,
/// plus clean Vertex/Index-only allocation for Tier-3 WebGL 2.0 / GLES 3.0 targets.
pub struct MegaGeometryPool {
    pub vertex_buffer: BufferHandle,
    pub index_buffer: BufferHandle,
    pub mesh_desc_buffer: BufferHandle,
    pub meshlet_buffer: BufferHandle,

    use_storage: bool,
    vb_usage: BufferUsage,
    ib_usage: BufferUsage,
    meta_usage: BufferUsage,
    vb_cap_bytes: u64,
    ib_cap_bytes: u64,
    mesh_desc_cap_bytes: u64,
    meshlet_cap_bytes: u64,
    vertices: Vec<PackedVertex>,
    indices: Vec<u32>,
    mesh_descs: Vec<GpuMeshDesc>,
    vertex_counts: Vec<usize>,
    meshlets: Vec<Meshlet64>,
    cpu_rest_cache: HashMap<u32, Vec<PackedVertex>>,
    cpu_morph_scratch: Vec<PackedVertex>,
    cpu_morph_cache: HashMap<u32, (i32, f32)>,
    dirty: bool,
    dirty_vtx_start: usize,
    dirty_idx_start: usize,
    dirty_mesh_start: usize,
    dirty_meshlet_start: usize,
}

impl MegaGeometryPool {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let use_storage = rhi.caps().storage_buffers_in_vertex && rhi.caps().compute_supported;
        let vb_usage = if use_storage {
            BufferUsage::VERTEX | BufferUsage::STORAGE | BufferUsage::COPY_DST
        } else {
            BufferUsage::VERTEX | BufferUsage::COPY_DST
        };
        let ib_usage = if use_storage {
            BufferUsage::INDEX | BufferUsage::STORAGE | BufferUsage::COPY_DST
        } else {
            BufferUsage::INDEX | BufferUsage::COPY_DST
        };
        let meta_usage = if use_storage {
            BufferUsage::STORAGE | BufferUsage::COPY_DST
        } else {
            BufferUsage::UNIFORM | BufferUsage::COPY_DST
        };

        let vb_cap_bytes = 4 * 1024 * 1024;
        let ib_cap_bytes = 2 * 1024 * 1024;
        let mesh_desc_cap_bytes = if use_storage { 64 * 1024 } else { 256 };
        let meshlet_cap_bytes = if use_storage { 256 * 1024 } else { 256 };

        let vertex_buffer = rhi.create_buffer(
            &BufferDescriptor {
                label: "MegaVertexBuffer",
                size: vb_cap_bytes,
                usage: vb_usage,
            },
            None,
        );
        let index_buffer = rhi.create_buffer(
            &BufferDescriptor {
                label: "MegaIndexBuffer",
                size: ib_cap_bytes,
                usage: ib_usage,
            },
            None,
        );
        let mesh_desc_buffer = rhi.create_buffer(
            &BufferDescriptor {
                label: "MeshDescBuffer",
                size: mesh_desc_cap_bytes,
                usage: meta_usage,
            },
            None,
        );
        let meshlet_buffer = rhi.create_buffer(
            &BufferDescriptor {
                label: "MeshletDescBuffer",
                size: meshlet_cap_bytes,
                usage: meta_usage,
            },
            None,
        );
        Self {
            vertex_buffer,
            index_buffer,
            mesh_desc_buffer,
            meshlet_buffer,
            use_storage,
            vb_usage,
            ib_usage,
            meta_usage,
            vb_cap_bytes,
            ib_cap_bytes,
            mesh_desc_cap_bytes,
            meshlet_cap_bytes,
            vertices: Vec::new(),
            indices: Vec::new(),
            mesh_descs: Vec::new(),
            vertex_counts: Vec::new(),
            meshlets: Vec::new(),
            cpu_rest_cache: HashMap::new(),
            cpu_morph_scratch: Vec::new(),
            cpu_morph_cache: HashMap::new(),
            dirty: false,
            dirty_vtx_start: usize::MAX,
            dirty_idx_start: usize::MAX,
            dirty_mesh_start: usize::MAX,
            dirty_meshlet_start: usize::MAX,
        }
    }

    pub fn push_geometry(&mut self, bucket: &GeometryBucket) -> MeshId {
        let base_vertex = self.vertices.len() as i32;
        self.dirty_vtx_start = self.dirty_vtx_start.min(self.vertices.len());
        self.vertices.extend_from_slice(&bucket.vertices);
        self.vertex_counts.push(bucket.vertices.len());

        let idx_start = self.indices.len();
        self.dirty_idx_start = self.dirty_idx_start.min(idx_start);
        let mut lods = [GpuLodDesc::default(); 4];
        for (i, lod_idx) in bucket.lod_indices.iter().enumerate() {
            let first_index = self.indices.len() as u32;
            self.indices.extend_from_slice(lod_idx);
            lods[i] = GpuLodDesc {
                first_index,
                index_count: lod_idx.len() as u32,
                base_vertex,
                min_screen_radius: bucket.lod_thresholds[i],
            };
        }

        let meshlet_offset = self.meshlets.len() as u32;
        self.dirty_meshlet_start = self.dirty_meshlet_start.min(self.meshlets.len());
        let lod0_first = lods[0].first_index;
        for mut m in bucket.meshlets.iter().copied() {
            m.index_offset += lod0_first;
            m.base_vertex = base_vertex;
            self.meshlets.push(m);
        }

        let id = MeshId(self.mesh_descs.len() as u32);
        self.dirty_mesh_start = self.dirty_mesh_start.min(self.mesh_descs.len());
        self.mesh_descs.push(GpuMeshDesc {
            lods,
            meshlet_offset,
            meshlet_count: bucket.meshlets.len() as u32,
            _pad0: 0,
            _pad1: 0,
        });
        self.dirty = true;
        id
    }

    /// Appends vertex-matched `morphTo` target vertices into `MegaVertexBuffer` and
    /// returns the `morph_base_vertex` offset for GPU morph blending.
    pub fn push_morph_target(&mut self, morph_vertices: &[PackedVertex]) -> i32 {
        let base_vertex = self.vertices.len() as i32;
        self.dirty_vtx_start = self.dirty_vtx_start.min(self.vertices.len());
        self.vertices.extend_from_slice(morph_vertices);
        self.dirty = true;
        base_vertex
    }

    /// Streams deformed vertices (e.g. XPBD SoftBody simulation) directly into the mesh's
    /// slice inside `MegaVertexBuffer` using a partial GPU buffer write.
    pub fn update_mesh_vertices(
        &mut self,
        rhi: &mut dyn RhiDevice,
        mesh: MeshId,
        new_vertices: &[PackedVertex],
    ) {
        let Some(desc) = self.mesh_descs.get(mesh.0 as usize) else {
            return;
        };
        let base = desc.lods[0].base_vertex as usize;
        let max_len = self.vertex_counts.get(mesh.0 as usize).copied().unwrap_or(0);
        let count = new_vertices.len().min(max_len);
        if count == 0 || base + count > self.vertices.len() {
            return;
        }
        self.vertices[base..base + count].copy_from_slice(&new_vertices[..count]);
        self.cpu_rest_cache.remove(&mesh.0);
        self.cpu_morph_cache.remove(&mesh.0);
        let byte_offset = (base * std::mem::size_of::<PackedVertex>()) as u64;
        rhi.write_buffer(
            self.vertex_buffer,
            byte_offset,
            cast_slice(&self.vertices[base..base + count]),
        );
    }

    /// CPU fallback morph blend for Tier-3 WebGL 2.0 / OpenGL ES 3.0 targets without vertex SSBO access.
    pub fn apply_cpu_morph(
        &mut self,
        rhi: &mut dyn RhiDevice,
        mesh: MeshId,
        morph_base_vertex: i32,
        weight: f32,
    ) {
        let Some(desc) = self.mesh_descs.get(mesh.0 as usize) else {
            return;
        };
        let base = desc.lods[0].base_vertex as usize;
        let count = self.vertex_counts.get(mesh.0 as usize).copied().unwrap_or(0);
        let morph_base = morph_base_vertex.max(0) as usize;
        if count == 0
            || base + count > self.vertices.len()
            || morph_base + count > self.vertices.len()
        {
            return;
        }
        let w = weight.clamp(0.0, 1.0);
        if let Some(&(cached_morph_base, cached_w)) = self.cpu_morph_cache.get(&mesh.0) {
            if cached_morph_base == morph_base_vertex && (cached_w - w).abs() <= 1e-5 {
                return;
            }
        }
        let rest = self
            .cpu_rest_cache
            .entry(mesh.0)
            .or_insert_with(|| self.vertices[base..base + count].to_vec());
        let byte_offset = (base * std::mem::size_of::<PackedVertex>()) as u64;
        if w <= 1e-5 {
            rhi.write_buffer(self.vertex_buffer, byte_offset, cast_slice(&rest[..count]));
            self.cpu_morph_cache.insert(mesh.0, (morph_base_vertex, w));
            return;
        }
        if w >= 1.0 - 1e-5 {
            rhi.write_buffer(
                self.vertex_buffer,
                byte_offset,
                cast_slice(&self.vertices[morph_base..morph_base + count]),
            );
            self.cpu_morph_cache.insert(mesh.0, (morph_base_vertex, w));
            return;
        }

        let blended = &mut self.cpu_morph_scratch;
        blended.clear();
        let extra = count.saturating_sub(blended.capacity());
        if extra > 0 {
            blended.reserve(extra);
        }
        let morph_slice = &self.vertices[morph_base..morph_base + count];
        for i in 0..count {
            let a = rest[i];
            let b = morph_slice[i];
            let nx = a.normal[0] + (b.normal[0] - a.normal[0]) * w;
            let ny = a.normal[1] + (b.normal[1] - a.normal[1]) * w;
            let nz = a.normal[2] + (b.normal[2] - a.normal[2]) * w;
            let len_sq = nx * nx + ny * ny + nz * nz;
            let inv_len = if len_sq > 1e-12 {
                len_sq.sqrt().recip()
            } else {
                0.0
            };
            blended.push(PackedVertex {
                position: [
                    a.position[0] + (b.position[0] - a.position[0]) * w,
                    a.position[1] + (b.position[1] - a.position[1]) * w,
                    a.position[2] + (b.position[2] - a.position[2]) * w,
                ],
                normal: [nx * inv_len, ny * inv_len, nz * inv_len],
                tangent: a.tangent,
                uv: a.uv,
            });
        }
        rhi.write_buffer(self.vertex_buffer, byte_offset, cast_slice(blended));
        self.cpu_morph_cache.insert(mesh.0, (morph_base_vertex, w));
    }

    pub fn flush(&mut self, rhi: &mut dyn RhiDevice) {
        if !self.dirty {
            return;
        }

        let needed_vb = (self.vertices.len() * std::mem::size_of::<PackedVertex>()) as u64;
        if needed_vb > self.vb_cap_bytes {
            let new_cap = (self.vb_cap_bytes.saturating_mul(2)).max(needed_vb);
            rhi.destroy_buffer(self.vertex_buffer);
            self.vertex_buffer = rhi.create_buffer(
                &BufferDescriptor {
                    label: "MegaVertexBuffer",
                    size: new_cap,
                    usage: self.vb_usage,
                },
                None,
            );
            self.vb_cap_bytes = new_cap;
            self.dirty_vtx_start = 0;
        }
        if !self.vertices.is_empty() && self.dirty_vtx_start < self.vertices.len() {
            let byte_offset =
                (self.dirty_vtx_start * std::mem::size_of::<PackedVertex>()) as u64;
            rhi.write_buffer(
                self.vertex_buffer,
                byte_offset,
                cast_slice(&self.vertices[self.dirty_vtx_start..]),
            );
        }

        let needed_ib = (self.indices.len() * std::mem::size_of::<u32>()) as u64;
        if needed_ib > self.ib_cap_bytes {
            let new_cap = (self.ib_cap_bytes.saturating_mul(2)).max(needed_ib);
            rhi.destroy_buffer(self.index_buffer);
            self.index_buffer = rhi.create_buffer(
                &BufferDescriptor {
                    label: "MegaIndexBuffer",
                    size: new_cap,
                    usage: self.ib_usage,
                },
                None,
            );
            self.ib_cap_bytes = new_cap;
            self.dirty_idx_start = 0;
        }
        if !self.indices.is_empty() && self.dirty_idx_start < self.indices.len() {
            let byte_offset = (self.dirty_idx_start * std::mem::size_of::<u32>()) as u64;
            rhi.write_buffer(
                self.index_buffer,
                byte_offset,
                cast_slice(&self.indices[self.dirty_idx_start..]),
            );
        }

        if self.use_storage {
            let needed_desc =
                (self.mesh_descs.len() * std::mem::size_of::<GpuMeshDesc>()) as u64;
            if needed_desc > self.mesh_desc_cap_bytes {
                let new_cap = (self.mesh_desc_cap_bytes.saturating_mul(2)).max(needed_desc);
                rhi.destroy_buffer(self.mesh_desc_buffer);
                self.mesh_desc_buffer = rhi.create_buffer(
                    &BufferDescriptor {
                        label: "MeshDescBuffer",
                        size: new_cap,
                        usage: self.meta_usage,
                    },
                    None,
                );
                self.mesh_desc_cap_bytes = new_cap;
                self.dirty_mesh_start = 0;
            }
            if !self.mesh_descs.is_empty() && self.dirty_mesh_start < self.mesh_descs.len() {
                let byte_offset =
                    (self.dirty_mesh_start * std::mem::size_of::<GpuMeshDesc>()) as u64;
                rhi.write_buffer(
                    self.mesh_desc_buffer,
                    byte_offset,
                    cast_slice(&self.mesh_descs[self.dirty_mesh_start..]),
                );
            }

            let needed_meshlet =
                (self.meshlets.len() * std::mem::size_of::<Meshlet64>()) as u64;
            if needed_meshlet > self.meshlet_cap_bytes {
                let new_cap = (self.meshlet_cap_bytes.saturating_mul(2)).max(needed_meshlet);
                rhi.destroy_buffer(self.meshlet_buffer);
                self.meshlet_buffer = rhi.create_buffer(
                    &BufferDescriptor {
                        label: "MeshletDescBuffer",
                        size: new_cap,
                        usage: self.meta_usage,
                    },
                    None,
                );
                self.meshlet_cap_bytes = new_cap;
                self.dirty_meshlet_start = 0;
            }
            if !self.meshlets.is_empty() && self.dirty_meshlet_start < self.meshlets.len() {
                let byte_offset =
                    (self.dirty_meshlet_start * std::mem::size_of::<Meshlet64>()) as u64;
                rhi.write_buffer(
                    self.meshlet_buffer,
                    byte_offset,
                    cast_slice(&self.meshlets[self.dirty_meshlet_start..]),
                );
            }
        }

        self.cpu_morph_cache.clear();
        self.dirty = false;
        self.dirty_vtx_start = usize::MAX;
        self.dirty_idx_start = usize::MAX;
        self.dirty_mesh_start = usize::MAX;
        self.dirty_meshlet_start = usize::MAX;
    }

    pub fn mesh_count(&self) -> usize {
        self.mesh_descs.len()
    }

    pub fn meshlet_count_of(&self, mesh_id: u32) -> usize {
        self.mesh_descs
            .get(mesh_id as usize)
            .map(|desc| desc.meshlet_count as usize)
            .unwrap_or(0)
    }

    pub fn lod0_of(&self, mesh: MeshId) -> Option<GpuLodDesc> {
        self.mesh_descs.get(mesh.0 as usize).map(|m| m.lods[0])
    }

    pub fn base_vertex_of(&self, mesh: MeshId) -> i32 {
        self.mesh_descs
            .get(mesh.0 as usize)
            .map(|m| m.lods[0].base_vertex)
            .unwrap_or(0)
    }
}
