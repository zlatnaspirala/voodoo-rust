use glam::Vec3;
use std::{hint::black_box, time::Instant};
use voodoo_physics::{SoftBodyKind, SoftBodyMesh};

fn main() {
    let positions: Vec<[f32; 3]> = (0..64).flat_map(|y| (0..64).map(move |x| [x as f32 * 0.1, y as f32 * 0.1, 0.0])).collect();
    let mut indices = Vec::new();
    for y in 0..63u32 { for x in 0..63u32 {
        let a = y * 64 + x; let b = a + 1; let c = a + 64; let d = c + 1;
        indices.extend_from_slice(&[a, c, b, b, c, d]);
    }}
    let mut mesh = SoftBodyMesh::from_indexed_mesh(&positions, &indices, Vec3::ZERO, SoftBodyKind::Cloth, 1e-6);
    let start = Instant::now();
    for _ in 0..black_box(500) { mesh.step(1.0 / 60.0, Vec3::new(0.0, -9.81, 0.0)); }
    let solve = start.elapsed();
    let start = Instant::now();
    for _ in 0..black_box(10_000) { mesh.write_to_mesh(|_, p, n| { black_box((p, n)); }); }
    let normals = start.elapsed();
    println!("cloth 4096 particles / {} constraints: 500 steps {:?}; 10000 normal writes {:?}", mesh.constraints.len(), solve, normals);
}
