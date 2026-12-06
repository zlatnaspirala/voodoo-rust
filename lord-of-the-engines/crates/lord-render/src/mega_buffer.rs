use crate::gpu_types::{GpuLodDesc, GpuMeshDesc};
use bytemuck::cast_slice;
use lord_core::MeshId;
use lord_gltf::{GeometryBucket, Meshlet64, PackedVertex};
use lord_rhi::{BufferDescriptor, BufferHandle, BufferUsage, RhiDevice};

/// Unified Mega-Vertex / Mega-Index / Descriptor GPU pool enabling
/// single-bind indirect & multi-draw-indirect rendering across the entire scene.
pub struct MegaGeometryPool {
    pub vertex_buffer: BufferHandle,
    pub index_buffer: BufferHandle,
    pub mesh_desc_buffer: BufferHandle,
    pub meshlet_buffer: BufferHandle,

    vertices: Vec<PackedVertex>,
    indices: Vec<u32>,
    mesh_descs: Vec<GpuMeshDesc>,
    vertex_counts: Vec<usize>,
    meshlets: Vec<Meshlet64>,
    dirty: bool,
}

impl MegaGeometryPool {
    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let vertex_buffer = rhi.create_buffer(
            &BufferDescriptor {
                label: "MegaVertexBuffer",
                size: 4 * 1024 * 1024,
                usage: BufferUsage::VERTEX | BufferUsage::STORAGE | BufferUsage::COPY_DST,
            },
            None,
        );
        let index_buffer = rhi.create_buffer(
            &BufferDescriptor {
                label: "MegaIndexBuffer",
                size: 2 * 1024 * 1024,
                usage: BufferUsage::INDEX | BufferUsage::STORAGE | BufferUsage::COPY_DST,
            },
            None,
        );
        let mesh_desc_buffer = rhi.create_buffer(
            &BufferDescriptor {
                label: "MeshDescBuffer",
                size: 64 * 1024,
                usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
            },
            None,
        );
        let meshlet_buffer = rhi.create_buffer(
            &BufferDescriptor {
                label: "MeshletDescBuffer",
                size: 256 * 1024,
                usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
            },
            None,
        );
        Self {
            vertex_buffer,
            index_buffer,
            mesh_desc_buffer,
            meshlet_buffer,
            vertices: Vec::new(),
            indices: Vec::new(),
            mesh_descs: Vec::new(),
            vertex_counts: Vec::new(),
            meshlets: Vec::new(),
            dirty: false,
        }
    }

    pub fn push_geometry(&mut self, bucket: &GeometryBucket) -> MeshId {
        let base_vertex = self.vertices.len() as i32;
        self.vertices.extend_from_slice(&bucket.vertices);
        self.vertex_counts.push(bucket.vertices.len());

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
        let lod0_first = lods[0].first_index;
        for mut m in bucket.meshlets.iter().copied() {
            m.index_offset += lod0_first;
            m.base_vertex = base_vertex;
            self.meshlets.push(m);
        }

        let id = MeshId(self.mesh_descs.len() as u32);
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
        let byte_offset = (base * std::mem::size_of::<PackedVertex>()) as u64;
        rhi.write_buffer(
            self.vertex_buffer,
            byte_offset,
            cast_slice(&self.vertices[base..base + count]),
        );
    }

    pub fn flush(&mut self, rhi: &mut dyn RhiDevice) {
        if !self.dirty {
            return;
        }
        if !self.vertices.is_empty() {
            rhi.write_buffer(self.vertex_buffer, 0, cast_slice(&self.vertices));
        }
        if !self.indices.is_empty() {
            rhi.write_buffer(self.index_buffer, 0, cast_slice(&self.indices));
        }
        if !self.mesh_descs.is_empty() {
            rhi.write_buffer(self.mesh_desc_buffer, 0, cast_slice(&self.mesh_descs));
        }
        if !self.meshlets.is_empty() {
            rhi.write_buffer(self.meshlet_buffer, 0, cast_slice(&self.meshlets));
        }
        self.dirty = false;
    }

    pub fn mesh_count(&self) -> usize {
        self.mesh_descs.len()
    }

    pub fn base_vertex_of(&self, mesh: MeshId) -> i32 {
        self.mesh_descs
            .get(mesh.0 as usize)
            .map(|m| m.lods[0].base_vertex)
            .unwrap_or(0)
    }
}
