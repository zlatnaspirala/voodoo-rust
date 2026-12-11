use crate::animation::{AnimationChannel, AnimationClip, AnimationValues};
use crate::geometry::{GeometryBucket, PackedVertex, PbrMaterialAsset, compute_bounds};
use crate::lod_builder::{build_lod_chain, build_lod_chain_with_optimization, build_meshlets};
use glam::{Mat4, Quat, Vec3};
use gltf::animation::util::ReadOutputs;
use voodoo_core::{BoundingSphere, GaussianSplat, LightData, LightKind, Transform};
use std::collections::HashMap;
use thiserror::Error;
use futures_util::io::{AsyncRead, AsyncReadExt};

#[derive(Debug, Error)]
pub enum GltfError {
    #[error("glTF decode error: {0}")]
    Decode(#[from] gltf::Error),
    #[error("OBJ decode error: {0}")]
    ObjDecode(String),
    #[error("PLY decode error: {0}")]
    PlyDecode(String),
    #[error("asset stream read error: {0}")]
    Io(String),
}

#[derive(Debug, Clone)]
pub struct ImportedMesh {
    pub name: String,
    pub geometry: GeometryBucket,
    pub material_index: usize,
}

#[derive(Debug, Clone)]
pub struct ImportedSplatCloud {
    pub name: String,
    pub splats: Vec<GaussianSplat>,
    pub bounds: BoundingSphere,
    pub is_3dgs: bool,
}

#[derive(Debug, Clone)]
pub struct ImportedNode {
    pub name: String,
    pub transform: Transform,
    pub parent: Option<usize>,
    pub mesh_indices: Vec<usize>,
    pub splat_indices: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct SceneImport {
    pub meshes: Vec<ImportedMesh>,
    pub splats: Vec<ImportedSplatCloud>,
    pub materials: Vec<PbrMaterialAsset>,
    pub nodes: Vec<ImportedNode>,
    pub lights: Vec<LightData>,
    pub animations: Vec<AnimationClip>,
}

pub fn load_glb_bytes(bytes: &[u8]) -> Result<SceneImport, GltfError> {
    let gltf_data = gltf::Gltf::from_slice(bytes)?;
    let doc = gltf_data.document;
    let buffers = gltf::import_buffers(&doc, None, gltf_data.blob)?;

    let mut materials: Vec<PbrMaterialAsset> = doc
        .materials()
        .map(|m| {
            let pbr = m.pbr_metallic_roughness();
            PbrMaterialAsset {
                name: m.name().unwrap_or("Material").to_string(),
                base_color: pbr.base_color_factor(),
                metallic: pbr.metallic_factor(),
                roughness: pbr.roughness_factor(),
                emissive: m.emissive_factor(),
                ior: m.ior().unwrap_or(1.5),
                transmission: 0.0,
            }
        })
        .collect();
    if materials.is_empty() {
        materials.push(PbrMaterialAsset::default());
    }

    let mut meshes = Vec::new();
    let mut mesh_prim_map: Vec<Vec<usize>> = Vec::new();

    for mesh in doc.meshes() {
        let mut prim_ids = Vec::new();
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| Some(&buffers[b.index()].0));
            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .map(|it| it.collect())
                .unwrap_or_default();
            if positions.is_empty() {
                continue;
            }
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
            let imported_tangents: Option<Vec<[f32; 4]>> =
                reader.read_tangents().map(|it| it.collect());
            let has_imported_tangents = imported_tangents.is_some();
            let tangents = imported_tangents
                .unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 1.0]; positions.len()]);
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);

            let mut vertices: Vec<PackedVertex> = (0..positions.len())
                .map(|i| PackedVertex {
                    position: positions[i],
                    normal: normals[i],
                    tangent: tangents[i],
                    uv: uvs[i],
                })
                .collect();

            let indices: Vec<u32> = reader
                .read_indices()
                .map(|ind| ind.into_u32().collect())
                .unwrap_or_else(|| (0..vertices.len() as u32).collect());
            if !has_imported_tangents {
                generate_tangents(&mut vertices, &indices);
            }

            let optimize_geometry = prim.material().alpha_mode() == gltf::material::AlphaMode::Opaque;
            let (mut lod_indices, lod_thresholds) =
                build_lod_chain_with_optimization(&vertices, &indices, optimize_geometry);
            let (meshlets, meshlet_indices) = if optimize_geometry {
                build_meshlets(&vertices, &lod_indices[0])
            } else {
                (Vec::new(), lod_indices[0].clone())
            };
            lod_indices[0] = meshlet_indices;
            let bounds = compute_bounds(&vertices);

            let idx = meshes.len();
            meshes.push(ImportedMesh {
                name: mesh.name().unwrap_or("Mesh").to_string(),
                geometry: GeometryBucket {
                    vertices,
                    lod_indices,
                    lod_thresholds,
                    meshlets,
                    bounds,
                },
                material_index: prim.material().index().unwrap_or(0),
            });
            prim_ids.push(idx);
        }
        mesh_prim_map.push(prim_ids);
    }

    let total_nodes = doc.nodes().len();
    let mut parent_lookup: Vec<Option<usize>> = vec![None; total_nodes];
    let mut children_of: Vec<Vec<usize>> = vec![Vec::new(); total_nodes];
    let mut doc_nodes: Vec<Option<gltf::Node<'_>>> = vec![None; total_nodes];
    for node in doc.nodes() {
        let idx = node.index();
        for child in node.children() {
            parent_lookup[child.index()] = Some(idx);
            children_of[idx].push(child.index());
        }
        doc_nodes[idx] = Some(node);
    }

    let mut ordered_old_indices = Vec::with_capacity(total_nodes);
    let mut old_to_new: Vec<Option<usize>> = vec![None; total_nodes];
    let mut bfs = std::collections::VecDeque::new();
    for (idx, p) in parent_lookup.iter().enumerate() {
        if p.is_none() {
            bfs.push_back(idx);
        }
    }
    while let Some(old_idx) = bfs.pop_front() {
        if old_to_new[old_idx].is_some() {
            continue;
        }
        old_to_new[old_idx] = Some(ordered_old_indices.len());
        ordered_old_indices.push(old_idx);
        for &child in &children_of[old_idx] {
            if old_to_new[child].is_none() {
                bfs.push_back(child);
            }
        }
    }
    for idx in 0..total_nodes {
        if old_to_new[idx].is_none() {
            old_to_new[idx] = Some(ordered_old_indices.len());
            ordered_old_indices.push(idx);
        }
    }

    let mut nodes = Vec::with_capacity(total_nodes);
    let mut lights = Vec::new();
    for &old_idx in &ordered_old_indices {
        let Some(node) = doc_nodes[old_idx].as_ref() else {
            continue;
        };
        let (t, r, s) = node.transform().decomposed();
        let transform = Transform {
            translation: Vec3::from_array(t),
            rotation: Quat::from_array(r),
            scale: Vec3::from_array(s),
        };
        let mesh_indices = node
            .mesh()
            .map(|m| mesh_prim_map[m.index()].clone())
            .unwrap_or_default();

        if let Some(l) = node.light() {
            let world = Mat4::from_scale_rotation_translation(
                transform.scale,
                transform.rotation,
                transform.translation,
            );
            let dir = world.transform_vector3(-Vec3::Z).normalize_or_zero();
            let (kind, inner, outer) = match l.kind() {
                gltf::khr_lights_punctual::Kind::Directional => (LightKind::Directional, 1.0, 1.0),
                gltf::khr_lights_punctual::Kind::Point => (LightKind::Point, 1.0, 1.0),
                gltf::khr_lights_punctual::Kind::Spot {
                    inner_cone_angle,
                    outer_cone_angle,
                } => (
                    LightKind::Spot,
                    inner_cone_angle.cos(),
                    outer_cone_angle.cos(),
                ),
            };
            lights.push(LightData {
                kind,
                position: transform.translation,
                direction: dir,
                color: Vec3::from_array(l.color()),
                intensity: l.intensity(),
                range: l.range().unwrap_or(35.0),
                inner_cone_cos: inner,
                outer_cone_cos: outer,
                casts_shadows: true,
                volumetric_scattering: 0.3,
            });
        }

        nodes.push(ImportedNode {
            name: node.name().unwrap_or("Node").to_string(),
            transform,
            parent: parent_lookup[old_idx].and_then(|p| old_to_new[p]),
            mesh_indices,
            splat_indices: Vec::new(),
        });
    }

    let mut animations = Vec::new();
    for anim in doc.animations() {
        let mut channels = Vec::new();
        let mut duration_sec = 0.0_f32;
        for chan in anim.channels() {
            let reader = chan.reader(|b| Some(&buffers[b.index()].0));
            let Some(inputs) = reader.read_inputs() else {
                continue;
            };
            let timestamps: Vec<f32> = inputs.collect();
            if let Some(&max_t) = timestamps.last() {
                duration_sec = duration_sec.max(max_t);
            }
            let values = match reader.read_outputs() {
                Some(ReadOutputs::Translations(it)) => {
                    AnimationValues::Translations(it.map(Vec3::from_array).collect())
                }
                Some(ReadOutputs::Rotations(rot)) => AnimationValues::Rotations(
                    rot.into_f32()
                        .map(|r| Quat::from_array(r).normalize())
                        .collect(),
                ),
                Some(ReadOutputs::Scales(it)) => {
                    AnimationValues::Scales(it.map(Vec3::from_array).collect())
                }
                _ => continue,
            };
            let target_old = chan.target().node().index();
            let node_index = old_to_new
                .get(target_old)
                .and_then(|&n| n)
                .unwrap_or(target_old);
            channels.push(AnimationChannel {
                node_index,
                timestamps,
                values,
            });
        }
        if !channels.is_empty() {
            animations.push(AnimationClip {
                name: anim.name().unwrap_or("Clip").to_string(),
                duration_sec,
                channels,
            });
        }
    }

    Ok(SceneImport {
        meshes,
        splats: Vec::new(),
        materials,
        nodes,
        lights,
        animations,
    })
}

/// Reads a GLB from an async byte stream, then decodes it with the same loader as `load_glb_bytes`.
pub async fn load_glb_async<R: AsyncRead + Unpin>(mut reader: R) -> Result<SceneImport, GltfError> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).await.map_err(|e| GltfError::Io(e.to_string()))?;
    load_glb_bytes(&bytes)
}

/// Reads an OBJ from an async byte stream, then decodes it with the same loader as `load_obj_bytes`.
pub async fn load_obj_async<R: AsyncRead + Unpin>(mut reader: R) -> Result<SceneImport, GltfError> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).await.map_err(|e| GltfError::Io(e.to_string()))?;
    load_obj_bytes(&bytes)
}

fn generate_tangents(vertices: &mut [PackedVertex], indices: &[u32]) {
    let mut tangent_sum = vec![Vec3::ZERO; vertices.len()];
    let mut bitangent_sum = vec![Vec3::ZERO; vertices.len()];

    for triangle in indices.chunks_exact(3) {
        let ids = [triangle[0] as usize, triangle[1] as usize, triangle[2] as usize];
        if ids.iter().any(|&index| index >= vertices.len()) {
            continue;
        }
        let v0 = &vertices[ids[0]];
        let v1 = &vertices[ids[1]];
        let v2 = &vertices[ids[2]];
        let p0 = Vec3::from_array(v0.position);
        let p1 = Vec3::from_array(v1.position);
        let p2 = Vec3::from_array(v2.position);
        let uv0 = glam::Vec2::from_array(v0.uv);
        let uv1 = glam::Vec2::from_array(v1.uv);
        let uv2 = glam::Vec2::from_array(v2.uv);
        let edge1 = p1 - p0;
        let edge2 = p2 - p0;
        let delta1 = uv1 - uv0;
        let delta2 = uv2 - uv0;
        let determinant = delta1.x * delta2.y - delta1.y * delta2.x;
        if determinant.abs() <= 1e-8 {
            continue;
        }
        let reciprocal = determinant.recip();
        let tangent = (edge1 * delta2.y - edge2 * delta1.y) * reciprocal;
        let bitangent = (edge2 * delta1.x - edge1 * delta2.x) * reciprocal;
        for index in ids {
            tangent_sum[index] += tangent;
            bitangent_sum[index] += bitangent;
        }
    }

    for (index, vertex) in vertices.iter_mut().enumerate() {
        let normal = Vec3::from_array(vertex.normal).normalize_or_zero();
        let mut tangent = (tangent_sum[index] - normal * normal.dot(tangent_sum[index]))
            .normalize_or_zero();
        if tangent.length_squared() <= 1e-8 {
            let axis = if normal.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
            tangent = axis.cross(normal).normalize_or_zero();
        }
        let handedness = if normal.cross(tangent).dot(bitangent_sum[index]) < 0.0 {
            -1.0
        } else {
            1.0
        };
        vertex.tangent = [tangent.x, tangent.y, tangent.z, handedness];
    }
}

fn resolve_obj_index(raw: &str, len: usize) -> Option<usize> {
    if raw.is_empty() || len == 0 {
        return None;
    }
    let idx: isize = raw.parse().ok()?;
    if idx > 0 {
        let zero = (idx - 1) as usize;
        (zero < len).then_some(zero)
    } else if idx < 0 {
        let rev = len as isize + idx;
        if rev >= 0 && (rev as usize) < len {
            Some(rev as usize)
        } else {
            None
        }
    } else {
        None
    }
}

pub fn load_obj_bytes(bytes: &[u8]) -> Result<SceneImport, GltfError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| GltfError::ObjDecode(format!("Invalid UTF-8: {e}")))?;

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();

    struct MeshBuilder {
        name: String,
        vertices: Vec<PackedVertex>,
        indices: Vec<u32>,
        dedup: HashMap<(usize, usize, usize), u32>,
    }

    impl MeshBuilder {
        fn new(name: String) -> Self {
            Self {
                name,
                vertices: Vec::new(),
                indices: Vec::new(),
                dedup: HashMap::new(),
            }
        }
    }

    let mut builders: Vec<MeshBuilder> = Vec::new();
    let mut current = MeshBuilder::new("ObjMesh".to_string());

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else {
            continue;
        };
        match tag {
            "o" | "g" => {
                let name = parts.collect::<Vec<_>>().join(" ");
                let next_name = if name.is_empty() {
                    format!("ObjMesh_{}", builders.len())
                } else {
                    name
                };
                if !current.indices.is_empty() {
                    generate_obj_tangents(&mut current.vertices, &current.indices);
                    builders.push(current);
                    current = MeshBuilder::new(next_name);
                } else {
                    current.name = next_name;
                }
            }
            "v" => {
                let coords: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
                if coords.len() >= 3 {
                    positions.push([coords[0], coords[1], coords[2]]);
                }
            }
            "vt" => {
                let coords: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
                if coords.len() >= 2 {
                    uvs.push([coords[0], 1.0 - coords[1]]);
                }
            }
            "vn" => {
                let coords: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
                if coords.len() >= 3 {
                    let n = Vec3::new(coords[0], coords[1], coords[2]).normalize_or_zero();
                    normals.push(if n.length_squared() > 1e-6 {
                        n.to_array()
                    } else {
                        [0.0, 1.0, 0.0]
                    });
                }
            }
            "f" => {
                let mut face_verts: Vec<(usize, Option<usize>, Option<usize>)> = Vec::new();
                for token in parts {
                    let mut segs = token.split('/');
                    let Some(v_str) = segs.next() else {
                        continue;
                    };
                    let Some(vi) = resolve_obj_index(v_str, positions.len()) else {
                        continue;
                    };
                    let ti = segs
                        .next()
                        .and_then(|s| resolve_obj_index(s, uvs.len()));
                    let ni = segs
                        .next()
                        .and_then(|s| resolve_obj_index(s, normals.len()));
                    face_verts.push((vi, ti, ni));
                }
                if face_verts.len() < 3 {
                    continue;
                }

                for i in 1..(face_verts.len() - 1) {
                    let tri = [face_verts[0], face_verts[i], face_verts[i + 1]];
                    let p0 = Vec3::from_array(positions[tri[0].0]);
                    let p1 = Vec3::from_array(positions[tri[1].0]);
                    let p2 = Vec3::from_array(positions[tri[2].0]);
                    let face_n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
                    let fallback_n = if face_n.length_squared() > 1e-8 {
                        face_n.to_array()
                    } else {
                        [0.0, 1.0, 0.0]
                    };

                    for &(vi, ti_opt, ni_opt) in &tri {
                        let key = (
                            vi,
                            ti_opt.unwrap_or(usize::MAX),
                            ni_opt.unwrap_or(usize::MAX),
                        );
                        let out_idx = if let Some(&existing) = current.dedup.get(&key) {
                            existing
                        } else {
                            let idx = current.vertices.len() as u32;
                            let uv = ti_opt.and_then(|ti| uvs.get(ti).copied()).unwrap_or([0.0, 0.0]);
                            let normal = ni_opt
                                .and_then(|ni| normals.get(ni).copied())
                                .unwrap_or(fallback_n);
                            current.vertices.push(PackedVertex {
                                position: positions[vi],
                                normal,
                                tangent: [1.0, 0.0, 0.0, 1.0],
                                uv,
                            });
                            current.dedup.insert(key, idx);
                            idx
                        };
                        current.indices.push(out_idx);
                    }
                }
            }
            _ => {}
        }
    }

    if !current.indices.is_empty() {
        generate_obj_tangents(&mut current.vertices, &current.indices);
        builders.push(current);
    }
    if builders.is_empty() {
        return Err(GltfError::ObjDecode(
            "No triangles found in OBJ file".to_string(),
        ));
    }

    let mut meshes = Vec::with_capacity(builders.len());
    let mut nodes = Vec::with_capacity(builders.len());
    for (idx, b) in builders.into_iter().enumerate() {
        let (mut lod_indices, lod_thresholds) = build_lod_chain(&b.vertices, &b.indices);
        let (meshlets, meshlet_indices) = build_meshlets(&b.vertices, &lod_indices[0]);
        lod_indices[0] = meshlet_indices;
        let bounds = compute_bounds(&b.vertices);
        meshes.push(ImportedMesh {
            name: b.name.clone(),
            geometry: GeometryBucket {
                vertices: b.vertices,
                lod_indices,
                lod_thresholds,
                meshlets,
                bounds,
            },
            material_index: 0,
        });
        nodes.push(ImportedNode {
            name: b.name,
            transform: Transform::default(),
            parent: None,
            mesh_indices: vec![idx],
            splat_indices: Vec::new(),
        });
    }

    Ok(SceneImport {
        meshes,
        splats: Vec::new(),
        materials: vec![PbrMaterialAsset::default()],
        nodes,
        lights: Vec::new(),
        animations: Vec::new(),
    })
}


#[cfg(test)]
mod obj_tangent_tests {
    use super::*;

    #[test]
    fn generates_tangent_frame_from_obj_uvs() {
        let mut vertices = vec![
            PackedVertex {
                position: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv: [0.0, 0.0],
            },
            PackedVertex {
                position: [1.0, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv: [1.0, 0.0],
            },
            PackedVertex {
                position: [0.0, 1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv: [0.0, 1.0],
            },
        ];
        generate_obj_tangents(&mut vertices, &[0, 1, 2]);
        for vertex in vertices {
            assert!(vertex.tangent[0] > 0.99);
            assert!(vertex.tangent[1].abs() < 1e-5);
            assert!(vertex.tangent[2].abs() < 1e-5);
            assert_eq!(vertex.tangent[3], 1.0);
        }
    }
}
