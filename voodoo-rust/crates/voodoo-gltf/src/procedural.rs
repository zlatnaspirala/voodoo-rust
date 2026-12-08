use crate::geometry::{GeometryBucket, PackedVertex, compute_bounds};
use crate::lod_builder::{build_lod_chain, build_meshlets};
use glam::{Vec2, Vec3};

fn finalize_bucket(vertices: Vec<PackedVertex>, indices: Vec<u32>) -> GeometryBucket {
    let (mut lod_indices, lod_thresholds) = build_lod_chain(&vertices, &indices);
    let (meshlets, meshlet_indices) = build_meshlets(&vertices, &lod_indices[0]);
    lod_indices[0] = meshlet_indices;
    let bounds = compute_bounds(&vertices);
    GeometryBucket {
        vertices,
        lod_indices,
        lod_thresholds,
        meshlets,
        bounds,
    }
}

pub fn create_pbr_sphere(radius: f32, rings: u32, sectors: u32) -> GeometryBucket {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * std::f32::consts::PI;
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * std::f32::consts::TAU;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin()).normalize();
            let t = Vec3::new(-theta.sin(), 0.0, theta.cos()).normalize_or_zero();
            vertices.push(PackedVertex {
                position: (n * radius).to_array(),
                normal: n.to_array(),
                tangent: [t.x, t.y, t.z, 1.0],
                uv: [u, v],
            });
        }
    }
    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let i0 = r * stride + s;
            let i1 = i0 + 1;
            let i2 = (r + 1) * stride + s;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    finalize_bucket(vertices, indices)
}

pub fn create_box(half_extents: Vec3) -> GeometryBucket {
    let hx = half_extents.x;
    let hy = half_extents.y;
    let hz = half_extents.z;
    let faces = [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0], [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0, 1.0], [[hx, -hy, -hz], [-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz]]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 1.0], [[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 1.0], [[-hx, -hy, -hz], [-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz]]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [[-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [-hx, -hy, hz]]),
    ];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for (fi, (n, t, pts)) in faces.into_iter().enumerate() {
        let base = (fi * 4) as u32;
        for (vi, p) in pts.into_iter().enumerate() {
            vertices.push(PackedVertex {
                position: p,
                normal: n,
                tangent: t,
                uv: uvs[vi],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    finalize_bucket(vertices, indices)
}

pub fn create_plane(half_size: f32, subdivisions: u32) -> GeometryBucket {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let n = subdivisions.max(1);
    for z in 0..=n {
        let tz = z as f32 / n as f32;
        for x in 0..=n {
            let tx = x as f32 / n as f32;
            vertices.push(PackedVertex {
                position: [(tx * 2.0 - 1.0) * half_size, 0.0, (tz * 2.0 - 1.0) * half_size],
                normal: [0.0, 1.0, 0.0],
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv: [tx, tz],
            });
        }
    }
    let stride = n + 1;
    for z in 0..n {
        for x in 0..n {
            let i0 = z * stride + x;
            let i1 = i0 + 1;
            let i2 = (z + 1) * stride + x;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    finalize_bucket(vertices, indices)
}

pub fn create_torus(major_r: f32, minor_r: f32, rings: u32, sides: u32) -> GeometryBucket {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for i in 0..=rings {
        let u = i as f32 / rings as f32;
        let theta = u * std::f32::consts::TAU;
        let center = Vec3::new(theta.cos() * major_r, 0.0, theta.sin() * major_r);
        let tangent_u = Vec3::new(-theta.sin(), 0.0, theta.cos());
        for j in 0..=sides {
            let v = j as f32 / sides as f32;
            let phi = v * std::f32::consts::TAU;
            let dir = Vec3::new(theta.cos() * phi.cos(), phi.sin(), theta.sin() * phi.cos()).normalize();
            vertices.push(PackedVertex {
                position: (center + dir * minor_r).to_array(),
                normal: dir.to_array(),
                tangent: [tangent_u.x, tangent_u.y, tangent_u.z, 1.0],
                uv: [u, v],
            });
        }
    }
    let stride = sides + 1;
    for i in 0..rings {
        for j in 0..sides {
            let a = i * stride + j;
            let b = a + 1;
            let c = (i + 1) * stride + j;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    finalize_bucket(vertices, indices)
}

pub fn create_torus_knot(
    p: u32,
    q: u32,
    scale: f32,
    tube_r: f32,
    tubular_steps: u32,
    radial_steps: u32,
) -> GeometryBucket {
    let sample_curve = |t: f32| -> Vec3 {
        let pf = p as f32 * t;
        let qf = q as f32 * t;
        let r = 2.0 + qf.cos();
        Vec3::new(r * pf.cos(), qf.sin(), r * pf.sin()) * scale
    };

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for i in 0..=tubular_steps {
        let u = i as f32 / tubular_steps as f32;
        let t = u * std::f32::consts::TAU;
        let pos = sample_curve(t);
        let next = sample_curve(t + 0.005);
        let tangent = (next - pos).normalize_or_zero();
        let up = if tangent.y.abs() > 0.92 { Vec3::X } else { Vec3::Y };
        let normal = tangent.cross(up).normalize_or_zero();
        let binormal = tangent.cross(normal).normalize_or_zero();

        for j in 0..=radial_steps {
            let v = j as f32 / radial_steps as f32;
            let phi = v * std::f32::consts::TAU;
            let n = (normal * phi.cos() + binormal * phi.sin()).normalize();
            vertices.push(PackedVertex {
                position: (pos + n * tube_r).to_array(),
                normal: n.to_array(),
                tangent: [tangent.x, tangent.y, tangent.z, 1.0],
                uv: [u * 4.0, v],
            });
        }
    }
    let stride = radial_steps + 1;
    for i in 0..tubular_steps {
        for j in 0..radial_steps {
            let a = i * stride + j;
            let b = a + 1;
            let c = (i + 1) * stride + j;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    finalize_bucket(vertices, indices)
}

pub fn create_cylinder(radius_top: f32, radius_bottom: f32, height: f32, sectors: u32) -> GeometryBucket {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let hh = height * 0.5;
    let slope = (radius_bottom - radius_top) / height.max(1e-4);

    for ring in 0..=1 {
        let y = if ring == 0 { -hh } else { hh };
        let r = if ring == 0 { radius_bottom } else { radius_top };
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * std::f32::consts::TAU;
            let n = Vec3::new(theta.cos(), slope, theta.sin()).normalize();
            let t = Vec3::new(-theta.sin(), 0.0, theta.cos());
            vertices.push(PackedVertex {
                position: [theta.cos() * r, y, theta.sin() * r],
                normal: n.to_array(),
                tangent: [t.x, t.y, t.z, 1.0],
                uv: [u, ring as f32],
            });
        }
    }
    let stride = sectors + 1;
    for s in 0..sectors {
        let a = s;
        let b = s + 1;
        let c = stride + s;
        let d = c + 1;
        indices.extend_from_slice(&[a, c, b, b, c, d]);
    }
    // Bottom & top caps
    let cap_base = vertices.len() as u32;
    for (ring, (y, r, ny)) in [(-hh, radius_bottom, -1.0_f32), (hh, radius_top, 1.0_f32)]
        .into_iter()
        .enumerate()
    {
        if r <= 1e-4 {
            continue;
        }
        let center_idx = vertices.len() as u32;
        vertices.push(PackedVertex {
            position: [0.0, y, 0.0],
            normal: [0.0, ny, 0.0],
            tangent: [1.0, 0.0, 0.0, 1.0],
            uv: [0.5, 0.5],
        });
        let ring_start = vertices.len() as u32;
        for s in 0..=sectors {
            let theta = (s as f32 / sectors as f32) * std::f32::consts::TAU;
            vertices.push(PackedVertex {
                position: [theta.cos() * r, y, theta.sin() * r],
                normal: [0.0, ny, 0.0],
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv: [theta.cos() * 0.5 + 0.5, theta.sin() * 0.5 + 0.5],
            });
        }
        for s in 0..sectors {
            if ring == 0 {
                indices.extend_from_slice(&[center_idx, ring_start + s, ring_start + s + 1]);
            } else {
                indices.extend_from_slice(&[center_idx, ring_start + s + 1, ring_start + s]);
            }
        }
    }
    let _ = cap_base;
    finalize_bucket(vertices, indices)
}

pub fn create_cone(radius: f32, height: f32, sectors: u32) -> GeometryBucket {
    create_cylinder(0.0, radius, height, sectors)
}

pub fn create_capsule(radius: f32, half_height: f32, rings: u32, sectors: u32) -> GeometryBucket {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let total_rings = rings.max(4) * 2;
    for r in 0..=total_rings {
        let v = r as f32 / total_rings as f32;
        let phi = v * std::f32::consts::PI;
        let y_off = if r <= total_rings / 2 { half_height } else { -half_height };
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * std::f32::consts::TAU;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin()).normalize();
            let pos = n * radius + Vec3::new(0.0, y_off, 0.0);
            let t = Vec3::new(-theta.sin(), 0.0, theta.cos()).normalize_or_zero();
            vertices.push(PackedVertex {
                position: pos.to_array(),
                normal: n.to_array(),
                tangent: [t.x, t.y, t.z, 1.0],
                uv: [u, v],
            });
        }
    }
    let stride = sectors + 1;
    for r in 0..total_rings {
        for s in 0..sectors {
            let a = r * stride + s;
            let b = a + 1;
            let c = (r + 1) * stride + s;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    finalize_bucket(vertices, indices)
}

pub fn create_icosphere(radius: f32, subdivisions: u32) -> GeometryBucket {
    let t = (1.0 + 5.0_f32.sqrt()) * 0.5;
    let mut positions = vec![
        Vec3::new(-1.0, t, 0.0).normalize(),
        Vec3::new(1.0, t, 0.0).normalize(),
        Vec3::new(-1.0, -t, 0.0).normalize(),
        Vec3::new(1.0, -t, 0.0).normalize(),
        Vec3::new(0.0, -1.0, t).normalize(),
        Vec3::new(0.0, 1.0, t).normalize(),
        Vec3::new(0.0, -1.0, -t).normalize(),
        Vec3::new(0.0, 1.0, -t).normalize(),
        Vec3::new(t, 0.0, -1.0).normalize(),
        Vec3::new(t, 0.0, 1.0).normalize(),
        Vec3::new(-t, 0.0, -1.0).normalize(),
        Vec3::new(-t, 0.0, 1.0).normalize(),
    ];
    let mut tris: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];

    let mut midpoint_cache = std::collections::HashMap::<(u32, u32), u32>::new();
    for _ in 0..subdivisions.min(4) {
        midpoint_cache.clear();
        let mut next_tris = Vec::with_capacity(tris.len() * 4);
        let mut get_mid = |a: u32, b: u32| -> u32 {
            let key = if a < b { (a, b) } else { (b, a) };
            if let Some(&idx) = midpoint_cache.get(&key) {
                return idx;
            }
            let mid = ((positions[a as usize] + positions[b as usize]) * 0.5).normalize();
            let idx = positions.len() as u32;
            positions.push(mid);
            midpoint_cache.insert(key, idx);
            idx
        };
        for [a, b, c] in tris {
            let ab = get_mid(a, b);
            let bc = get_mid(b, c);
            let ca = get_mid(c, a);
            next_tris.push([a, ab, ca]);
            next_tris.push([b, bc, ab]);
            next_tris.push([c, ca, bc]);
            next_tris.push([ab, bc, ca]);
        }
        tris = next_tris;
    }

    let vertices: Vec<PackedVertex> = positions
        .iter()
        .map(|&n| {
            let u = 0.5 + n.z.atan2(n.x) / std::f32::consts::TAU;
            let v = 0.5 - n.y.asin() / std::f32::consts::PI;
            let tang = Vec3::new(-n.z, 0.0, n.x).normalize_or_zero();
            PackedVertex {
                position: (n * radius).to_array(),
                normal: n.to_array(),
                tangent: [tang.x, tang.y, tang.z, 1.0],
                uv: [u, v],
            }
        })
        .collect();
    let indices: Vec<u32> = tris.into_iter().flatten().collect();
    finalize_bucket(vertices, indices)
}

pub fn create_terrain_grid(half_size: f32, subdivisions: u32, amplitude: f32, seed: f32) -> GeometryBucket {
    let n = subdivisions.max(2);
    let height_at = |x: f32, z: f32| -> f32 {
        let p = Vec2::new(x * 0.12 + seed, z * 0.12 - seed);
        let h1 = (p.x.sin() * p.y.cos()) * amplitude;
        let h2 = ((p.x * 2.3 + 1.1).cos() * (p.y * 2.1 - 0.7).sin()) * (amplitude * 0.4);
        let h3 = ((p.x * 5.1).sin() + (p.y * 4.7).cos()) * (amplitude * 0.12);
        h1 + h2 + h3
    };

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let eps = 0.05;
    for z in 0..=n {
        let tz = z as f32 / n as f32;
        for x in 0..=n {
            let tx = x as f32 / n as f32;
            let wx = (tx * 2.0 - 1.0) * half_size;
            let wz = (tz * 2.0 - 1.0) * half_size;
            let wy = height_at(wx, wz);
            let hx = height_at(wx + eps, wz) - height_at(wx - eps, wz);
            let hz = height_at(wx, wz + eps) - height_at(wx, wz - eps);
            let normal = Vec3::new(-hx, 2.0 * eps, -hz).normalize();
            let tangent = Vec3::new(2.0 * eps, hx, 0.0).normalize();
            vertices.push(PackedVertex {
                position: [wx, wy, wz],
                normal: normal.to_array(),
                tangent: [tangent.x, tangent.y, tangent.z, 1.0],
                uv: [tx * 4.0, tz * 4.0],
            });
        }
    }
    let stride = n + 1;
    for z in 0..n {
        for x in 0..n {
            let a = z * stride + x;
            let b = a + 1;
            let c = (z + 1) * stride + x;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    finalize_bucket(vertices, indices)
}

/// Creates a double-friendly upright XY billboard/sprite quad facing `+Z`
/// with `[0..1, 0..1]` top-left sprite atlas UVs.
pub fn create_sprite_quad(width: f32, height: f32) -> GeometryBucket {
    let hw = (width * 0.5).max(0.05);
    let hh = (height * 0.5).max(0.05);
    let pts = [
        ([-hw, -hh, 0.0], [0.0, 1.0]),
        ([hw, -hh, 0.0], [1.0, 1.0]),
        ([hw, hh, 0.0], [1.0, 0.0]),
        ([-hw, hh, 0.0], [0.0, 0.0]),
    ];
    let vertices = pts
        .into_iter()
        .map(|(position, uv)| PackedVertex {
            position,
            normal: [0.0, 0.0, 1.0],
            tangent: [1.0, 0.0, 0.0, 1.0],
            uv,
        })
        .collect();
    let indices = vec![0, 1, 2, 0, 2, 3];
    finalize_bucket(vertices, indices)
}


fn create_named_polygon(sides: usize, radius: f32, depth: f32, inner: f32, wobble: f32) -> GeometryBucket {
    let points: Vec<Vec2> = (0..sides).map(|i| {
        let a = i as f32 / sides as f32 * std::f32::consts::TAU;
        let r = (if inner > 0.0 && i % 2 == 1 { inner } else { radius })
            * (1.0 + wobble * (i as f32 * 2.13).sin());
        Vec2::new(a.cos() * r, a.sin() * r)
    }).collect();
    let half = depth.max(0.02) * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (layer, z) in [-half, half].into_iter().enumerate() {
        for (i, pt) in points.iter().enumerate() {
            vertices.push(PackedVertex {
                position: [pt.x, pt.y, z],
                normal: if layer == 0 { (-Vec3::Z).to_array() } else { Vec3::Z.to_array() },
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv: [i as f32 / sides as f32, layer as f32],
            });
        }
    }
    for i in 1..sides.saturating_sub(1) {
        indices.extend_from_slice(&[0, i as u32 + 1, i as u32]);
        let base = sides as u32;
        indices.extend_from_slice(&[base, base + i as u32, base + i as u32 + 1]);
    }
    for i in 0..sides {
        let a = points[i]; let b = points[(i + 1) % sides]; let e = b - a;
        let n = Vec3::new(e.y, -e.x, 0.0).normalize_or_zero();
        let base = vertices.len() as u32;
        for (pt, z, u) in [(a,-half,0.0),(b,-half,1.0),(b,half,1.0),(a,half,0.0)] {
            vertices.push(PackedVertex { position:[pt.x,pt.y,z], normal:n.to_array(),
                tangent:[e.x,e.y,0.0,1.0], uv:[u,(z+half)/(2.0*half)] });
        }
        indices.extend_from_slice(&[base,base+1,base+2,base,base+2,base+3]);
    }
    finalize_bucket(vertices, indices)
}

fn create_half_pipe() -> GeometryBucket {
    let (a,b)=(48_u32,20_u32); let mut vertices=Vec::new(); let mut indices=Vec::new();
    for x in 0..=a { let u=x as f32/a as f32; for z in 0..=b {
        let v=z as f32/b as f32; let t=(v-0.5)*std::f32::consts::PI;
        let n=Vec3::new(0.0,t.cos(),-t.sin()).normalize();
        vertices.push(PackedVertex{position:[(u-0.5)*4.0,1.0-t.cos(),t.sin()*1.2],
            normal:n.to_array(),tangent:[1.0,0.0,0.0,1.0],uv:[u*4.0,v]});
    }}
    let stride=b+1; for x in 0..a { for z in 0..b {
        let i=x*stride+z; indices.extend_from_slice(&[i,i+stride,i+1,i+1,i+stride,i+stride+1]);
    }}
    finalize_bucket(vertices,indices)
}

/// Named procedural geometry entry point used by the editor's Add menu.
pub fn create_named_geometry(name: &str) -> GeometryBucket {
    match name {
        "halfPipe" => create_half_pipe(),
        "quad" => create_plane(1.0,1),
        "cube" => create_box(Vec3::splat(0.75)),
        "sphere" => create_pbr_sphere(1.0,24,36),
        "pyramid" | "pyramidFractal" => create_cone(0.95,1.6,4),
        "star" | "starPrism" => create_named_polygon(10,1.0,0.25,0.42,0.0),
        "circle" | "circle2" | "circlePlane" => create_named_polygon(48,1.0,0.04,0.0,0.0),
        "diamond" => create_named_polygon(4,1.0,0.3,0.0,0.0),
        "meteor" => create_named_polygon(9,0.9,0.8,0.0,0.28),
        "rock" => create_named_polygon(11,0.9,0.7,0.0,0.2),
        "thunder" => create_named_polygon(6,1.0,0.12,0.0,0.55),
        "shard" => create_named_polygon(4,1.0,0.12,0.0,0.75),
        "ring" => create_torus(0.85,0.16,48,12),
        "icosahedron" => create_icosphere(1.0,0),
        "dodecahedron" => create_icosphere(1.0,1),
        "torusKnot" => create_torus_knot(2,3,0.42,0.12,96,10),
        "mobius" => create_torus(0.8,0.08,64,8),
        "crystal" => create_named_polygon(6,0.8,1.2,0.0,0.0),
        "crescent" => create_named_polygon(24,1.0,0.2,0.72,0.0),
        _ => create_box(Vec3::splat(0.75)),
    }
}

/// Creates a tesselated cube (`subdivs x subdivs` quads per face) ideal for
/// XPBD softbody squishing and GPU vertex/morph animation.
pub fn create_subdivided_box(half_extents: Vec3, subdivs: u32) -> GeometryBucket {
    let n = subdivs.max(1);
    let hx = half_extents.x;
    let hy = half_extents.y;
    let hz = half_extents.z;

    // (origin, u_axis, v_axis, normal, tangent)
    let faces = [
        (Vec3::new(-hx, -hy, hz), Vec3::new(2.0 * hx, 0.0, 0.0), Vec3::new(0.0, 2.0 * hy, 0.0), [0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]),
        (Vec3::new(hx, -hy, -hz), Vec3::new(-2.0 * hx, 0.0, 0.0), Vec3::new(0.0, 2.0 * hy, 0.0), [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0, 1.0]),
        (Vec3::new(hx, -hy, hz), Vec3::new(0.0, 0.0, -2.0 * hz), Vec3::new(0.0, 2.0 * hy, 0.0), [1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 1.0]),
        (Vec3::new(-hx, -hy, -hz), Vec3::new(0.0, 0.0, 2.0 * hz), Vec3::new(0.0, 2.0 * hy, 0.0), [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 1.0]),
        (Vec3::new(-hx, hy, hz), Vec3::new(2.0 * hx, 0.0, 0.0), Vec3::new(0.0, 0.0, -2.0 * hz), [0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 1.0]),
        (Vec3::new(-hx, -hy, -hz), Vec3::new(2.0 * hx, 0.0, 0.0), Vec3::new(0.0, 0.0, 2.0 * hz), [0.0, -1.0, 0.0], [1.0, 0.0, 0.0, 1.0]),
    ];

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let stride = n + 1;
    for (origin, u_ax, v_ax, norm, tang) in faces {
        let base = vertices.len() as u32;
        for row in 0..=n {
            let tv = row as f32 / n as f32;
            for col in 0..=n {
                let tu = col as f32 / n as f32;
                let pos = origin + u_ax * tu + v_ax * tv;
                vertices.push(PackedVertex {
                    position: pos.to_array(),
                    normal: norm,
                    tangent: tang,
                    uv: [tu, 1.0 - tv],
                });
            }
        }
        for row in 0..n {
            for col in 0..n {
                let a = base + row * stride + col;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
    }
    finalize_bucket(vertices, indices)
}
