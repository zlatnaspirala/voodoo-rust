use crate::animation::{AnimationChannel, AnimationClip, AnimationValues};
use crate::geometry::{GeometryBucket, PackedVertex, PbrMaterialAsset, compute_bounds};
use crate::lod_builder::{build_lod_chain, build_meshlets};
use glam::{Mat4, Quat, Vec3};
use gltf::animation::util::ReadOutputs;
use voodoo_core::{LightData, LightKind, Transform};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GltfError {
    #[error("glTF decode error: {0}")]
    Decode(#[from] gltf::Error),
}

#[derive(Debug, Clone)]
pub struct ImportedMesh {
    pub name: String,
    pub geometry: GeometryBucket,
    pub material_index: usize,
}

#[derive(Debug, Clone)]
pub struct ImportedNode {
    pub name: String,
    pub transform: Transform,
    pub parent: Option<usize>,
    pub mesh_indices: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct SceneImport {
    pub meshes: Vec<ImportedMesh>,
    pub materials: Vec<PbrMaterialAsset>,
    pub nodes: Vec<ImportedNode>,
    pub lights: Vec<LightData>,
    pub animations: Vec<AnimationClip>,
}

pub fn load_glb_bytes(bytes: &[u8]) -> Result<SceneImport, GltfError> {
    let (doc, buffers, _images) = gltf::import_slice(bytes)?;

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
            let tangents: Vec<[f32; 4]> = reader
                .read_tangents()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 1.0]; positions.len()]);
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);

            let vertices: Vec<PackedVertex> = (0..positions.len())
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

            let (lod_indices, lod_thresholds) = build_lod_chain(&vertices, &indices);
            let meshlets = build_meshlets(&vertices, &lod_indices[0]);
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

    let mut nodes = Vec::new();
    let mut parent_lookup: Vec<Option<usize>> = vec![None; doc.nodes().len()];
    for node in doc.nodes() {
        for child in node.children() {
            parent_lookup[child.index()] = Some(node.index());
        }
    }

    let mut lights = Vec::new();
    for node in doc.nodes() {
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
            parent: parent_lookup[node.index()],
            mesh_indices,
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
            channels.push(AnimationChannel {
                node_index: chan.target().node().index(),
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
        materials,
        nodes,
        lights,
        animations,
    })
}
