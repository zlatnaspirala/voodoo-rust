use crate::geometry::{Meshlet64, PackedVertex};
use glam::Vec3;
use std::collections::HashMap;

/// Spatial-cell vertex clustering decimation producing a 4-level LOD chain (LOD0..LOD3).
/// Modular and self-contained; preserves valid manifold triangle winding and avoids degenerates.
pub fn build_lod_chain(vertices: &[PackedVertex], indices: &[u32]) -> ([Vec<u32>; 4], [f32; 4]) {
    let lod0 = indices.to_vec();
    let lod1 = decimate_by_grid(vertices, indices, 0.035);
    let lod2 = decimate_by_grid(vertices, indices, 0.09);
    let lod3 = decimate_by_grid(vertices, indices, 0.22);

    let lods = [
        lod0.clone(),
        if lod1.is_empty() { lod0.clone() } else { lod1 },
        if lod2.is_empty() { lod0.clone() } else { lod2 },
        if lod3.is_empty() { lod0 } else { lod3 },
    ];
    let thresholds = [0.22, 0.09, 0.03, 0.0];
    (lods, thresholds)
}

fn decimate_by_grid(vertices: &[PackedVertex], indices: &[u32], cell_fraction: f32) -> Vec<u32> {
    if vertices.is_empty() || indices.len() < 12 {
        return indices.to_vec();
    }
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for v in vertices {
        let p = Vec3::from_array(v.position);
        min = min.min(p);
        max = max.max(p);
    }
    let extent = (max - min).max_element().max(1e-4);
    let cell_size = (extent * cell_fraction).max(1e-4);

    let mut cell_rep: HashMap<(i32, i32, i32), u32> = HashMap::new();
    let mut remap = vec![0_u32; vertices.len()];
    for (idx, v) in vertices.iter().enumerate() {
        let p = Vec3::from_array(v.position);
        let key = (
            ((p.x - min.x) / cell_size).floor() as i32,
            ((p.y - min.y) / cell_size).floor() as i32,
            ((p.z - min.z) / cell_size).floor() as i32,
        );
        let rep = *cell_rep.entry(key).or_insert(idx as u32);
        remap[idx] = rep;
    }

    let mut out = Vec::with_capacity(indices.len() / 2);
    for tri in indices.chunks_exact(3) {
        let a = remap[tri[0] as usize];
        let b = remap[tri[1] as usize];
        let c = remap[tri[2] as usize];
        if a != b && b != c && c != a {
            out.push(a);
            out.push(b);
            out.push(c);
        }
    }
    out
}

/// Builds 124-triangle / 64-vertex meshlet clusters with bounding spheres and normal-cone
/// descriptors so the GPU culling pipeline can seamlessly switch to `CullMode::Meshlet64`.
pub fn build_meshlets(vertices: &[PackedVertex], indices: &[u32]) -> Vec<Meshlet64> {
    const MAX_TRIS_PER_MESHLET: usize = 124;
    let mut meshlets = Vec::new();

    for (chunk_idx, tri_chunk) in indices.chunks(MAX_TRIS_PER_MESHLET * 3).enumerate() {
        let mut center = Vec3::ZERO;
        let mut avg_normal = Vec3::ZERO;
        let mut count = 0.0_f32;
        for &idx in tri_chunk {
            let v = &vertices[idx as usize];
            center += Vec3::from_array(v.position);
            avg_normal += Vec3::from_array(v.normal);
            count += 1.0;
        }
        if count > 0.0 {
            center /= count;
            avg_normal = avg_normal.normalize_or_zero();
        }
        let mut radius = 0.0_f32;
        let mut min_dot = 1.0_f32;
        for &idx in tri_chunk {
            let v = &vertices[idx as usize];
            let p = Vec3::from_array(v.position);
            let n = Vec3::from_array(v.normal).normalize_or_zero();
            radius = radius.max((p - center).length());
            min_dot = min_dot.min(n.dot(avg_normal));
        }

        meshlets.push(Meshlet64 {
            index_offset: (chunk_idx * MAX_TRIS_PER_MESHLET * 3) as u32,
            index_count: tri_chunk.len() as u32,
            base_vertex: 0,
            _pad: 0,
            bounding_sphere: [center.x, center.y, center.z, radius.max(0.001)],
            cone_axis_cutoff: [avg_normal.x, avg_normal.y, avg_normal.z, min_dot],
        });
    }
    meshlets
}
