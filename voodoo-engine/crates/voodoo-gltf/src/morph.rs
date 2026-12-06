use crate::geometry::{GeometryBucket, PackedVertex};
use glam::Vec3;

/// Builds a vertex-matched `GeometryBucket` morph target from `source` to `target`
/// (`morphTo` mesh projection). If topologies differ, each source vertex maps onto
/// the spatially closest vertex on `target`, enabling smooth GPU morphing between any two shapes.
pub fn build_morph_to_target(source: &GeometryBucket, target: &GeometryBucket) -> Vec<PackedVertex> {
    if source.vertices.is_empty() || target.vertices.is_empty() {
        return source.vertices.clone();
    }
    if source.vertices.len() == target.vertices.len() {
        return target.vertices.clone();
    }

    source
        .vertices
        .iter()
        .map(|sv| {
            let sp = Vec3::from_array(sv.position);
            let mut best = &target.vertices[0];
            let mut best_d2 = f32::MAX;
            for tv in &target.vertices {
                let d2 = sp.distance_squared(Vec3::from_array(tv.position));
                if d2 < best_d2 {
                    best_d2 = d2;
                    best = tv;
                }
            }
            *best
        })
        .collect()
}

/// CPU-side helper to blend two vertex sets at `weight` in `[0.0, 1.0]` when needed for
/// physics collider refitting or CPU mesh export.
pub fn blend_morph_vertices(
    base: &[PackedVertex],
    target: &[PackedVertex],
    weight: f32,
) -> Vec<PackedVertex> {
    let w = weight.clamp(0.0, 1.0);
    base.iter()
        .zip(target.iter())
        .map(|(a, b)| {
            let pa = Vec3::from_array(a.position);
            let pb = Vec3::from_array(b.position);
            let na = Vec3::from_array(a.normal);
            let nb = Vec3::from_array(b.normal);
            PackedVertex {
                position: pa.lerp(pb, w).to_array(),
                normal: na.lerp(nb, w).normalize_or_zero().to_array(),
                tangent: a.tangent,
                uv: a.uv,
            }
        })
        .collect()
}
