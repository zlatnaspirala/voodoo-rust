use crate::geometry::{Meshlet64, PackedVertex};
use glam::Vec3;

/// Builds a four-level LOD chain using meshoptimizer's topology-aware quadric simplifier.
pub fn build_lod_chain(vertices: &[PackedVertex], indices: &[u32]) -> ([Vec<u32>; 4], [f32; 4]) {
    build_lod_chain_with_optimization(vertices, indices, true)
}

/// Builds LODs and GPU-friendly index order. Disable optimization for blended primitives
/// whose original triangle order must be preserved for transparency.
pub fn build_lod_chain_with_optimization(
    vertices: &[PackedVertex],
    indices: &[u32],
    optimize: bool,
) -> ([Vec<u32>; 4], [f32; 4]) {
    let fallback = || [
        indices.to_vec(),
        indices.to_vec(),
        indices.to_vec(),
        indices.to_vec(),
    ];
    if vertices.is_empty()
        || indices.len() < 3
        || indices.len() % 3 != 0
        || indices.iter().any(|&index| index as usize >= vertices.len())
        || !optimize
    {
        return (fallback(), [0.22, 0.09, 0.03, 0.0]);
    }

    let adapter = meshopt::VertexDataAdapter::new(
        bytemuck::cast_slice(vertices),
        std::mem::size_of::<PackedVertex>(),
        0,
    )
    .expect("PackedVertex position stream must be valid");

    let mut lod0 = indices.to_vec();
    optimize_index_order(&mut lod0, vertices.len(), &adapter);

    let lod1 = simplify_lod(&lod0, &adapter, vertices.len(), 0.50, 0.01);
    let lod2 = simplify_lod(&lod0, &adapter, vertices.len(), 0.25, 0.025);
    let lod3 = simplify_lod(&lod0, &adapter, vertices.len(), 0.125, 0.06);

    ([lod0, lod1, lod2, lod3], [0.22, 0.09, 0.03, 0.0])
}

fn simplify_lod(
    source: &[u32],
    adapter: &meshopt::VertexDataAdapter<'_>,
    vertex_count: usize,
    ratio: f32,
    target_error: f32,
) -> Vec<u32> {
    let target_count = (((source.len() as f32 * ratio) as usize) / 3 * 3)
        .max(3)
        .min(source.len());
    if source.len() <= 3 || target_count >= source.len() {
        return source.to_vec();
    }

    let mut simplified = meshopt::simplify(
        source,
        adapter,
        target_count,
        target_error,
        meshopt::SimplifyOptions::LockBorder,
        None,
    );
    if simplified.len() < 3 || simplified.len() >= source.len() || simplified.len() % 3 != 0 {
        return source.to_vec();
    }
    optimize_index_order(&mut simplified, vertex_count, adapter);
    simplified
}

fn optimize_index_order(
    indices: &mut [u32],
    vertex_count: usize,
    adapter: &meshopt::VertexDataAdapter<'_>,
) {
    if indices.len() < 3 {
        return;
    }
    meshopt::optimize_vertex_cache_in_place(indices, vertex_count);
    meshopt::optimize_overdraw_in_place(indices, adapter, 1.05);
}

/// Builds spatially coherent meshlets with at most 64 unique vertices and 124 triangles.
/// The returned index buffer is reordered by meshlet, so each descriptor addresses a contiguous
/// range in LOD0's index buffer without requiring a second GPU index allocation.
pub fn build_meshlets(vertices: &[PackedVertex], indices: &[u32]) -> (Vec<Meshlet64>, Vec<u32>) {
    const MAX_VERTICES: usize = 64;
    const MAX_TRIANGLES: usize = 124;

    if vertices.is_empty()
        || indices.len() < 3
        || indices.len() % 3 != 0
        || indices.iter().any(|&index| index as usize >= vertices.len())
    {
        return (Vec::new(), indices.to_vec());
    }

    let adapter = match meshopt::VertexDataAdapter::new(
        bytemuck::cast_slice(vertices),
        std::mem::size_of::<PackedVertex>(),
        0,
    ) {
        Ok(adapter) => adapter,
        Err(_) => return (Vec::new(), indices.to_vec()),
    };
    let clusters = meshopt::build_meshlets(indices, &adapter, MAX_VERTICES, MAX_TRIANGLES, 0.5);
    let mut descriptors = Vec::with_capacity(clusters.len());
    let mut reordered_indices = Vec::with_capacity(indices.len());

    for cluster_index in 0..clusters.len() {
        let cluster = clusters.get(cluster_index);
        if cluster.vertices.is_empty() || cluster.triangles.is_empty() {
            continue;
        }

        let index_offset = reordered_indices.len() as u32;
        for triangle in cluster.triangles.chunks_exact(3) {
            for &local_index in triangle {
                let Some(&global_index) = cluster.vertices.get(local_index as usize) else {
                    return (Vec::new(), indices.to_vec());
                };
                reordered_indices.push(global_index);
            }
        }

        let mut center = Vec3::ZERO;
        let mut cone_axis = Vec3::ZERO;
        for &index in cluster.vertices {
            let vertex = &vertices[index as usize];
            center += Vec3::from_array(vertex.position);
            cone_axis += Vec3::from_array(vertex.normal).normalize_or_zero();
        }
        center /= cluster.vertices.len() as f32;
        cone_axis = cone_axis.normalize_or_zero();

        let mut radius = 0.0_f32;
        let mut cone_cutoff = 1.0_f32;
        for &index in cluster.vertices {
            let vertex = &vertices[index as usize];
            let position = Vec3::from_array(vertex.position);
            let normal = Vec3::from_array(vertex.normal).normalize_or_zero();
            radius = radius.max((position - center).length());
            cone_cutoff = cone_cutoff.min(normal.dot(cone_axis));
        }

        descriptors.push(Meshlet64 {
            index_offset,
            index_count: cluster.triangles.len() as u32,
            base_vertex: 0,
            _pad: 0,
            bounding_sphere: [center.x, center.y, center.z, radius.max(0.001)],
            cone_axis_cutoff: [cone_axis.x, cone_axis.y, cone_axis.z, cone_cutoff],
        });
    }

    if reordered_indices.len() != indices.len() {
        return (Vec::new(), indices.to_vec());
    }
    (descriptors, reordered_indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_grid(size: u32) -> (Vec<PackedVertex>, Vec<u32>) {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for z in 0..=size {
            for x in 0..=size {
                vertices.push(PackedVertex {
                    position: [x as f32, (x as f32 * 0.2).sin(), z as f32],
                    normal: [0.0, 1.0, 0.0],
                    tangent: [1.0, 0.0, 0.0, 1.0],
                    uv: [x as f32 / size as f32, z as f32 / size as f32],
                });
            }
        }
        let stride = size + 1;
        for z in 0..size {
            for x in 0..size {
                let a = z * stride + x;
                let b = a + 1;
                let c = (z + 1) * stride + x;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        (vertices, indices)
    }

    #[test]
    fn lod_chain_keeps_valid_triangle_indices() {
        let (vertices, indices) = make_grid(16);
        let (lods, _) = build_lod_chain(&vertices, &indices);
        for lod in &lods {
            assert!(!lod.is_empty());
            assert_eq!(lod.len() % 3, 0);
            assert!(lod.iter().all(|&index| (index as usize) < vertices.len()));
        }
        assert!(lods[1].len() <= lods[0].len());
        assert!(lods[2].len() <= lods[0].len());
        assert!(lods[3].len() <= lods[0].len());
    }

    #[test]
    fn blended_lod_keeps_original_triangle_order() {
        let (vertices, indices) = make_grid(4);
        let (lods, _) = build_lod_chain_with_optimization(&vertices, &indices, false);
        for lod in &lods {
            assert_eq!(lod, &indices);
        }
    }

    #[test]
    fn meshlets_obey_limits_and_cover_lod0() {
        let (vertices, indices) = make_grid(16);
        let (lods, _) = build_lod_chain(&vertices, &indices);
        let (meshlets, reordered) = build_meshlets(&vertices, &lods[0]);
        assert_eq!(reordered.len(), lods[0].len());
        assert!(!meshlets.is_empty());

        let mut next_index = 0_u32;
        for meshlet in meshlets {
            assert!(meshlet.index_count <= 124 * 3);
            assert_eq!(meshlet.index_count % 3, 0);
            assert_eq!(meshlet.index_offset, next_index);
            next_index += meshlet.index_count;
        }
        assert_eq!(next_index as usize, reordered.len());
        assert!(reordered.iter().all(|&index| (index as usize) < vertices.len()));
    }
}
