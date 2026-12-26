//! Standalone native game runtime; independent from voodoo-editor and egui.
#![cfg_attr(target_os="windows",windows_subsystem="windows")]
use std::{collections::{BTreeSet,HashMap,HashSet},io::Write,sync::{Arc,Mutex},time::{Instant,SystemTime,UNIX_EPOCH}};
use glam::{EulerRot,Mat4,Quat,Vec3};
use voodoo_core::{EntityId,ProjectionMode,Scene,Transform};
use voodoo_runtime::physics::{BodyDesc,BodyShape,CollisionEvent,MotionType,PhysicsWorld};
use voodoo_gltf::{GeometryBucket,PbrMaterialAsset,PbrMaterialTextureSet,SceneImport,create_box,create_icosphere,create_named_geometry,create_plane,load_glb_bytes,load_obj_bytes,load_ply_bytes};
use voodoo_graph::{CompiledProgram,EngineScriptHost,ScriptVm,compile_visual_script,compile_visual_script_with_variables};
use voodoo_net::{NetEmitMask,NetTransport,NetworkEvent,NetworkSession,ReplicationPacket};
use voodoo_render::VoodooRenderer;
use voodoo_render::texture_atlas::{AtlasImage,build_texture_atlas};
use voodoo_rhi::RhiDevice;
use voodoo_rhi_wgpu::WgpuRhiDevice;
use voodoo_runtime::{execute_main_script_frame,execute_sub_script_frame};
use voodoo_runtime::animation::RuntimeAnimation;
use voodoo_runtime::cinematic::RuntimeCinematicPlayback;
use voodoo_runtime::orbit_camera::OrbitCameraController;
use voodoo_runtime::softbody::SoftBodyRuntimeSystem;
use voodoo_runtime::project::{SavedCinematicPath,SavedGeometryRef,SavedMaterial,SavedMeshGeometry,SavedPrimitiveKind,SavedProjectFile};
use winit::{application::ApplicationHandler,dpi::{LogicalSize,PhysicalPosition},event::{ElementState,MouseButton,MouseScrollDelta,WindowEvent},event_loop::{ActiveEventLoop,ControlFlow,EventLoop},keyboard::{KeyCode,PhysicalKey},window::{Fullscreen,Window,WindowId}};
    fn runtime_root()->std::path::PathBuf{std::env::current_exe().ok().and_then(|p|p.parent().map(std::path::Path::to_path_buf)).unwrap_or_else(||std::env::current_dir().unwrap_or_default())}

    struct RuntimeFileLogger {
        file: Mutex<Option<std::fs::File>>,
    }

    impl log::Log for RuntimeFileLogger {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() <= log::Level::Info
        }

        fn log(&self, record: &log::Record<'_>) {
            if !self.enabled(record.metadata()) {
                return;
            }
            let Ok(mut guard) = self.file.lock() else { return; };
            let Some(file) = guard.as_mut() else { return; };
            let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
            let _ = writeln!(
                file,
                "{}.{:03} [{:<5}] {}",
                elapsed.as_secs(),
                elapsed.subsec_millis(),
                record.level(),
                record.args()
            );
            let _ = file.flush();
        }

        fn flush(&self) {
            if let Ok(mut guard) = self.file.lock() {
                if let Some(file) = guard.as_mut() {
                    let _ = file.flush();
                }
            }
        }
    }

    static RUNTIME_FILE_LOGGER: RuntimeFileLogger = RuntimeFileLogger {
        file: Mutex::new(None),
    };

    fn init_runtime_logging() {
        let log_dir = runtime_root().join("logs");
        let file = std::fs::create_dir_all(&log_dir)
            .and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(log_dir.join("voodoo-runtime.log")));
        match file {
            Ok(file) => {
                if let Ok(mut guard) = RUNTIME_FILE_LOGGER.file.lock() {
                    *guard = Some(file);
                }
                if log::set_logger(&RUNTIME_FILE_LOGGER).is_ok() {
                    log::set_max_level(log::LevelFilter::Info);
                    log::info!("[Runtime] Persistent log initialized: {}", log_dir.join("voodoo-runtime.log").display());
                }
            }
            Err(error) => {
                let _ = env_logger::try_init();
                log::error!("[Runtime] Could not open persistent log file: {error}");
            }
        }
    }

    #[derive(Debug, serde::Deserialize)]
    struct RuntimeMaterialDocument {
        #[serde(default)]
        name: String,
        #[serde(default)]
        textures: PbrMaterialTextureSet,
        #[serde(default)]
        video: Option<voodoo_gltf::VideoMaterialAsset>,
        #[serde(default = "runtime_material_default_color")]
        base_color_factor: [f32; 4],
        #[serde(default = "runtime_material_default_factor")]
        metallic_factor: f32,
        #[serde(default = "runtime_material_default_factor")]
        roughness_factor: f32,
        #[serde(default)]
        emissive_factor: [f32; 3],
    }

    fn runtime_material_default_color() -> [f32; 4] {
        [1.0; 4]
    }

    fn runtime_material_default_factor() -> f32 {
        1.0
    }

    fn runtime_asset_relative_path(path: &str) -> Result<String, String> {
        let normalized = path.trim().replace('\\', "/");
        let normalized = normalized
            .strip_prefix("./assets/")
            .or_else(|| normalized.strip_prefix("/assets/"))
            .or_else(|| normalized.strip_prefix("assets/"))
            .or_else(|| normalized.strip_prefix("./"))
            .unwrap_or(&normalized);

        if normalized.is_empty()
            || normalized.starts_with('/')
            || normalized.contains(':')
            || normalized.contains('\0')
            || normalized
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(format!("Invalid runtime asset path: {path}"));
        }
        Ok(normalized.to_owned())
    }

    fn read_runtime_asset_bytes(path: &str) -> Result<Vec<u8>, String> {
        let relative = runtime_asset_relative_path(path)?;
        std::fs::read(runtime_root().join("assets").join(&relative))
            .map_err(|error| format!("Could not read asset '{relative}': {error}"))
    }

    fn has_usable_convex_hull(points: &[[f32; 3]]) -> bool {
        if points.len() < 4 {
            return false;
        }
        let origin = Vec3::from_array(points[0]);
        let mut first_axis: Option<Vec3> = None;
        let mut normal = None;
        for point in points.iter().skip(1) {
            let axis = Vec3::from_array(*point) - origin;
            if axis.length_squared() > 1.0e-10 {
                if let Some(existing) = first_axis {
                    let cross = existing.cross(axis);
                    if cross.length_squared() > 1.0e-10 {
                        normal = Some(cross);
                        break;
                    }
                } else {
                    first_axis = Some(axis);
                }
            }
        }
        let Some(normal) = normal else { return false; };
        points.iter().skip(1).any(|point| {
            normal.dot(Vec3::from_array(*point) - origin).abs() > 1.0e-6
        })
    }
    
    
    fn load_runtime_geometry_asset(reference: &SavedGeometryRef) -> Result<GeometryBucket, String> {
        let bytes = read_runtime_asset_bytes(&reference.asset)?;
        let extension = std::path::Path::new(&reference.asset)
            .extension().and_then(|value| value.to_str()).unwrap_or("");
        if extension.eq_ignore_ascii_case("vmesh") {
            let geometry: SavedMeshGeometry = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Invalid geometry asset '{}': {error}", reference.asset))?;
            return Ok(geometry.into_bucket());
        }

        let lower = reference.asset.to_ascii_lowercase();
        let imported = if lower.ends_with(".obj") {
            load_obj_bytes(&bytes)
        } else if lower.ends_with(".ply") {
            load_ply_bytes(&bytes)
        } else {
            load_glb_bytes(&bytes)
        }.map_err(|error| format!("Could not decode geometry asset '{}': {error}", reference.asset))?;
        let mesh_index = reference.mesh_index.unwrap_or(0);
        imported.meshes.get(mesh_index)
            .map(|mesh| mesh.geometry.clone())
            .ok_or_else(|| format!("Geometry asset '{}' has no mesh at index {}", reference.asset, mesh_index))
    }

    fn load_runtime_material_document(path: &str) -> Option<RuntimeMaterialDocument> {
        let bytes = match read_runtime_asset_bytes(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                log::warn!("[RuntimeMaterial] {error}; using inline material fallback");
                return None;
            }
        };
        match serde_json::from_slice(&bytes) {
            Ok(document) => Some(document),
            Err(error) => {
                log::warn!(
                    "[RuntimeMaterial] Could not parse material asset '{path}': {error}; using inline material fallback"
                );
                None
            }
        }
    }

    fn push_runtime_material(
        rhi: &mut dyn RhiDevice,
        renderer: &mut VoodooRenderer,
        name: String,
        inline: Option<&SavedMaterial>,
        material_asset: Option<&str>,
        material_textures: &mut HashMap<voodoo_core::MaterialId, PbrMaterialTextureSet>,
    ) -> voodoo_core::MaterialId {
        let document = material_asset.and_then(load_runtime_material_document);
        let (material_name, base_color, metallic, roughness, emissive, textures, video) =
            if let Some(document) = document {
                (
                    if document.name.is_empty() { name.clone() } else { document.name },
                    document.base_color_factor,
                    document.metallic_factor,
                    document.roughness_factor,
                    document.emissive_factor,
                    document.textures,
                    document.video,
                )
            } else if let Some(inline) = inline {
                (
                    name,
                    inline.base_color,
                    inline.metallic,
                    inline.roughness,
                    inline.emissive,
                    inline.textures.clone(),
                    inline.video.clone(),
                )
            } else {
                (
                    name,
                    [0.8, 0.84, 0.9, 1.0],
                    0.3,
                    0.35,
                    [0.0; 3],
                    PbrMaterialTextureSet::default(),
                    None,
                )
            };

        let material = renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: material_name,
                base_color,
                metallic,
                roughness,
                emissive,
                ior: 1.5,
                transmission: 0.0,
            },
        );
        material_textures.insert(material, textures);
        if let Some(video_settings) = video {
            match video_settings.source.as_ref() {
                Some(voodoo_gltf::VideoMaterialSource::CameraRenderTarget { target }) => {
                    renderer.set_material_camera_target(rhi, material, Some(target.clone()));
                }
                Some(_) => log::warn!("[RuntimeVideo] File/webcam playback is not enabled in the native runtime yet."),
                None => {}
            }
        }
        material
    }

    fn upload_runtime_material_texture_atlas(
        rhi: &mut dyn RhiDevice,
        renderer: &mut VoodooRenderer,
        material_sets: &HashMap<voodoo_core::MaterialId, PbrMaterialTextureSet>,
    ) {
        let mut paths = BTreeSet::new();
        for textures in material_sets.values() {
            for path in [
                textures.base_color.as_ref(),
                textures.normal.as_ref(),
                textures.roughness.as_ref(),
                textures.metallic.as_ref(),
                textures.ao.as_ref(),
                textures.orm.as_ref(),
                textures.displacement.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                paths.insert(path.clone());
            }
        }
        if paths.is_empty() {
            return;
        }

        let mut images = Vec::with_capacity(paths.len());
        for path in paths {
            let bytes = match read_runtime_asset_bytes(&path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    log::warn!("[RuntimeTexture] {error}");
                    continue;
                }
            };
            let decoded = match image::load_from_memory(&bytes) {
                Ok(decoded) => decoded.to_rgba8(),
                Err(error) => {
                    log::warn!("[RuntimeTexture] Could not decode '{path}': {error}");
                    continue;
                }
            };
            let (width, height) = decoded.dimensions();
            images.push(AtlasImage {
                key: path,
                width,
                height,
                rgba8: decoded.into_raw(),
            });
        }

        match build_texture_atlas(&images, 4096) {
            Ok(atlas) => renderer.upload_material_texture_atlas(rhi, &atlas, material_sets),
            Err(error) => log::warn!("[RuntimeTexture] Could not build material atlas: {error}"),
        }
    }

    fn load_project(
        rhi: &mut dyn RhiDevice,
        renderer: &mut VoodooRenderer,
    ) -> Result<(Scene, u8, CompiledProgram, HashMap<EntityId, CompiledProgram>, PhysicsWorld, SoftBodyRuntimeSystem, OrbitCameraController, Vec<RuntimeAnimation>, Vec<SavedCinematicPath>, Vec<(u32, u32, f32)>), String> {
        let json = std::fs::read_to_string(runtime_root().join("projects").join("voodoo-runtime-project.json"))
            .map_err(|error| format!("Could not read packaged project projects/voodoo-runtime-project.json: {error}"))?;
        let doc = SavedProjectFile::from_json(&json)?;
        let cinematic_paths = doc.cinematic_paths.clone();
        let script = compile_visual_script_with_variables(&doc.script_graph, &doc.script_variables)
            .map_err(|error| format!("Could not compile project visual script: {error}"))?;

        let mut scene = Scene::new();
        scene.entities.clear();
        scene.transforms = voodoo_core::TransformPool::new();
        scene.instances.clear();
        scene.lights.clear();
        scene.probes.clear();
        scene.water = None;
        scene.water_entity = None;

        for light in &doc.lights {
            scene.lights.insert(*light);
        }
        for probe in &doc.probes {
            scene.probes.insert(*probe);
        }

        // Legacy projects still provide an indexed inline geometry table. New projects
        // resolve every mesh slot through its source asset reference instead.
        let mut buckets: HashMap<usize, GeometryBucket> = doc.mesh_geometries
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, geometry)| (index, geometry.into_bucket()))
            .collect();
        let mut asset_geometry_indices = HashSet::new();
        let mut uploaded_meshes = HashMap::new();
        let mut material_textures = HashMap::new();
        let mut entities_by_name = HashMap::new();
        let mut entity_geometry: HashMap<EntityId, GeometryBucket> = HashMap::new();
        let mut saved_entity_ids = Vec::with_capacity(doc.entities.len());
        let mut entity_sub_scripts = HashMap::new();
        let mut soft_bodies = SoftBodyRuntimeSystem::default();

        for saved in &doc.entities {
            let entity = if saved.primitive == SavedPrimitiveKind::PlanarWater {
                let mut water = saved.water.unwrap_or_default();
                water.height = saved.transform.translation.y;
                water.enabled = saved.active;
                let entity = scene.spawn_water_plane(water);
                scene.transforms.set_local(entity, saved.transform);
                entity
            } else if saved.primitive == SavedPrimitiveKind::Light || saved.light.is_some() {
                let light = saved.light.unwrap_or_default();
                let entity = scene.spawn_light(saved.name.clone(), light);
                scene.transforms.set_local(entity, saved.transform);
                entity
            } else {
                scene.spawn_entity(saved.name.clone(), saved.transform, None)
            };

            if let Some(meta) = scene.entities.get_mut(entity) {
                meta.name = saved.name.clone();
                meta.active = saved.active;
            }
            if let Some(camera) = saved.scene_camera.clone() {
                scene.attach_scene_camera(entity, camera);
            }
            entities_by_name.insert(saved.name.clone(), entity);
            saved_entity_ids.push(entity);
            if let Some(sub_script) = &saved.sub_script {
                // match compile_visual_script(&sub_script.graph) {
                match compile_visual_script_with_variables(&sub_script.graph, &doc.script_variables).or_else(|_| compile_visual_script(&sub_script.graph)) {
                    Ok(program) => { entity_sub_scripts.insert(entity, program); }
                    Err(error) => log::warn!("[RuntimeScript] Could not compile sub-script '{}' for '{}': {error}", sub_script.name, saved.name),
                }
            }

            for slot in &saved.mesh_slots {
                if let Some(reference) = slot.geometry_asset.as_ref() {
                    if !asset_geometry_indices.contains(&slot.geometry_index) {
                        let bucket = load_runtime_geometry_asset(reference)
                            .map_err(|error| format!("Entity '{}': {error}", saved.name))?;
                        buckets.insert(slot.geometry_index, bucket);
                        asset_geometry_indices.insert(slot.geometry_index);
                    }
                } else if !buckets.contains_key(&slot.geometry_index) {
                    return Err(format!(
                        "Entity '{}' references missing mesh geometry {} and has no geometry asset reference",
                        saved.name, slot.geometry_index
                    ));
                }
                let bucket = buckets.get(&slot.geometry_index).ok_or_else(|| {
                    format!("Entity '{}' references unavailable mesh geometry {}", saved.name, slot.geometry_index)
                })?;
                entity_geometry.entry(entity).or_insert_with(|| bucket.clone());
                let mesh = *uploaded_meshes
                    .entry(slot.geometry_index)
                    .or_insert_with(|| renderer.geometry.push_geometry(bucket));
                let material_data = slot.material.as_ref().or(saved.material.as_ref());
                let material_asset = slot
                    .material_asset
                    .as_deref()
                    .or(saved.material_asset.as_deref());
                let material = push_runtime_material(
                    rhi,
                    renderer,
                    format!("{}_material_{}", saved.name, slot.slot_index),
                    material_data,
                    material_asset,
                    &mut material_textures,
                );
                scene.attach_mesh(entity, mesh, material, bucket.bounds);
                if let Some(instance) = scene.instances.last_mut() {
                    if let Some(anim) = slot.vertex_anim {
                        instance.vertex_anim = anim;
                    }
                    if let Some(sprite) = slot.sprite {
                        instance.sprite = sprite;
                    }
                    instance.cast_shadows = slot.cast_shadows;
                    instance.visible = slot.visible;
                }
            }

            if saved.mesh_slots.is_empty() {
                let geometry = match saved.primitive {
                    SavedPrimitiveKind::Box => Some(create_box(Vec3::splat(0.5))),
                    SavedPrimitiveKind::Sphere => Some(create_icosphere(0.5, 2)),
                    SavedPrimitiveKind::Plane => Some(create_plane(0.5, 1)),
                    _ => None,
                };
                if let Some(bucket) = geometry {
                    let mesh = renderer.geometry.push_geometry(&bucket);
                    let primary_material_slot = saved
                        .material_slots
                        .iter()
                        .find(|slot| slot.slot_index == 0);
                    let material_data = primary_material_slot
                        .and_then(|slot| slot.material.as_ref())
                        .or(saved.material.as_ref());
                    let material_asset = primary_material_slot
                        .and_then(|slot| slot.material_asset.as_deref())
                        .or(saved.material_asset.as_deref());
                    let material = push_runtime_material(
                        rhi,
                        renderer,
                        format!("{}_default", saved.name),
                        material_data,
                        material_asset,
                        &mut material_textures,
                    );
                    scene.attach_mesh(entity, mesh, material, bucket.bounds);
                }
            }
        }

        upload_runtime_material_texture_atlas(rhi, renderer, &material_textures);

        for saved in &doc.entities {
            if let Some(parent_name) = saved.parent_name.as_deref() {
                if let (Some(&child), Some(&parent)) = (
                    entities_by_name.get(&saved.name),
                    entities_by_name.get(parent_name),
                ) {
                    scene.set_parent(child, Some(parent));
                }
            }
        }
        scene.transforms.propagate();
        for (saved, entity) in doc.entities.iter().zip(saved_entity_ids.iter().copied()) {
            let Some(settings) = saved.soft_body.clone() else { continue };
            let Some(slot) = saved.mesh_slots.first() else {
                log::warn!("[SoftBody] Saved component on '{}' has no mesh slot; skipping", saved.name);
                continue;
            };
            let Some(&mesh) = uploaded_meshes.get(&slot.geometry_index) else { continue };
            let Some(geometry) = buckets.get(&slot.geometry_index) else { continue };
            let world = scene.transforms.world(entity).unwrap_or(Mat4::IDENTITY);
            if let Err(error) = soft_bodies.attach(entity, mesh, geometry, world, settings) {
                log::warn!("[SoftBody] Could not restore '{}' in native runtime: {error}", saved.name);
            }
        }

        let mut runtime_animations = Vec::with_capacity(doc.animations.len());
        for saved_animation in &doc.animations {
            let node_entities: Vec<EntityId> = saved_animation.node_entity_indices
                .iter()
                .map(|&index| index.and_then(|index| saved_entity_ids.get(index).copied()).unwrap_or_default())
                .collect();
            let mut animation = RuntimeAnimation::new(saved_animation.clip.clone(), node_entities);
            if saved_animation.playing {
                animation.control(
                    "*",
                    "Play",
                    saved_animation.speed,
                    saved_animation.looping,
                    0.0,
                    scene.time_sec,
                    None,
                    &mut scene.transforms,
                );
            }
            runtime_animations.push(animation);
        }

        // Recreate editor-authored rigid bodies in the standalone native runtime.
        let mut physics = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0));
        let mut registered_bodies = 0usize;
        for saved in &doc.entities {
            let Some(saved_physics) = saved.physics.as_ref() else { continue };
            let Some(&entity) = entities_by_name.get(&saved.name) else { continue };
            let Some(world_matrix) = scene.transforms.world(entity) else { continue };
            let (world_scale, world_rotation, world_translation) = world_matrix.to_scale_rotation_translation();
            let transform = Transform { translation: world_translation, rotation: world_rotation, scale: world_scale };
            let referenced_geometry = entity_geometry.get(&entity).cloned().or_else(|| {
                saved_physics.mesh_asset.as_ref().and_then(|reference| {
                    match load_runtime_geometry_asset(reference) {
                        Ok(bucket) => Some(bucket),
                        Err(error) => {
                            log::warn!("[RuntimePhysics] Entity '{}': {error}", saved.name);
                            None
                        }
                    }
                })
            });
            let shape = match saved_physics.shape_kind {
                0 => BodyShape::Box {
                    half_extents: Vec3::from_array(saved_physics.half_extents),
                },
                1 => BodyShape::Sphere { radius: saved_physics.radius.max(0.01) },
                2 => BodyShape::Plane {
                    half_extents: glam::Vec2::new(
                        saved_physics.half_extents[0].max(0.01),
                        saved_physics.half_extents[2].max(0.01),
                    ),
                },
                3 => {
                    let points = referenced_geometry.as_ref().map(|bucket| bucket.vertices.iter()
                        .map(|vertex| vertex.position).collect::<Vec<_>>()).unwrap_or_default();
                    if has_usable_convex_hull(&points) {
                        BodyShape::ConvexHull { points, max_convex_radius: 0.05 }
                    } else {
                        log::warn!("[RuntimePhysics] Convex collider on '{}' has no compatible parent mesh; using cube guard", saved.name);
                        BodyShape::Box { half_extents: Vec3::splat(0.75) }
                    }
                },
                4 => {
                    if let Some(bucket) = referenced_geometry.as_ref().filter(|bucket| {
                        bucket.vertices.len() >= 3 && bucket.lod_indices[0].len() >= 3 && bucket.lod_indices[0].iter().all(|index| (*index as usize) < bucket.vertices.len())
                    }) {
                        BodyShape::TriangleMesh {
                            vertices: bucket.vertices.iter().map(|vertex| vertex.position).collect(),
                            indices: bucket.lod_indices[0].clone(),
                        }
                    } else if !saved_physics.mesh_vertices.is_empty() && saved_physics.mesh_indices.len() >= 3 {
                        // Compatibility path for legacy inline collider geometry.
                        BodyShape::TriangleMesh {
                            vertices: saved_physics.mesh_vertices.clone(),
                            indices: saved_physics.mesh_indices.clone(),
                        }
                    } else {
                        log::warn!("[RuntimePhysics] Mesh collider on '{}' has no compatible parent mesh; using cube guard", saved.name);
                        BodyShape::Box { half_extents: Vec3::splat(0.75) }
                    }
                },
                kind => {
                    log::warn!("[RuntimePhysics] Unsupported saved collider shape {kind} on '{}'; using cube guard", saved.name);
                    BodyShape::Box { half_extents: Vec3::splat(0.75) }
                }
            };
            let motion = match saved_physics.motion {
                0 => MotionType::Static,
                1 => MotionType::Kinematic,
                _ => MotionType::Dynamic,
            };
            physics.add_body(entity, transform, BodyDesc {
                shape,
                motion,
                mass: saved_physics.mass.max(0.001),
                restitution: saved_physics.restitution.clamp(0.0, 1.0),
            });
            registered_bodies += 1;
        }
        log::info!("[RuntimePhysics] Backend: {}; registered {registered_bodies} saved bodies", physics.backend_name());

        let target = Vec3::from_array(doc.camera_target);
        let yaw = doc.camera_yaw;
        let pitch = doc.camera_pitch;
        let orbit = OrbitCameraController::new(target, doc.camera_dist, yaw, pitch);
        scene.camera.position = orbit.position();
        scene.camera.forward = orbit.forward();
        scene.camera.projection = if matches!(doc.camera_mode, 2 | 5) {
            ProjectionMode::Orthographic
        } else {
            ProjectionMode::Perspective
        };
        scene.camera.ortho_height = doc.ortho_height.max(0.1);
        renderer.settings.enable_hiz_occlusion = doc.render.enable_hiz_occlusion;
        renderer.settings.enable_ssr = doc.render.enable_ssr;
        renderer.settings.enable_contact_shadows = doc.render.enable_contact_shadows;
        renderer.settings.enable_planar_water = doc.render.enable_planar_water;
        renderer.settings.enable_postfx = doc.render.enable_postfx;
        renderer.settings.enable_bloom = doc.render.enable_bloom;
        renderer.settings.enable_fxaa = doc.render.enable_fxaa;
        renderer.settings.enable_motion_blur = doc.render.enable_motion_blur;
        renderer.settings.pcss_softness = doc.render.pcss_softness;
        renderer.settings.bloom_strength = doc.render.bloom_strength;
        renderer.settings.motion_blur_strength = doc.render.motion_blur_strength;
        renderer.settings.exposure = doc.render.exposure;
        let network_settings: Vec<(u32, u32, f32)> = doc.entities.iter()
            .zip(saved_entity_ids.iter().copied())
            .filter_map(|(saved, entity)| {
                if saved.network.mask == 0 { return None; }
                scene.transforms.slot_of(entity)
                    .map(|slot| (slot as u32, saved.network.mask, saved.network.rate_hz))
            })
            .collect();
        log::info!("[RuntimeScript] Compiled {} entity sub-scripts", entity_sub_scripts.len());
        Ok((scene, doc.camera_mode, script, entity_sub_scripts, physics, soft_bodies, orbit, runtime_animations, cinematic_paths, network_settings))
    }

    struct RuntimeScriptHost<'a> {
        scene: &'a mut Scene,
        renderer: &'a mut VoodooRenderer,
        rhi: &'a mut dyn RhiDevice,
        physics: &'a mut PhysicsWorld,
        net: &'a mut NetworkSession,
        animations: &'a mut Vec<RuntimeAnimation>,
        cinematic_paths: &'a [SavedCinematicPath],
        cinematic_playback: &'a mut RuntimeCinematicPlayback,
        active_script_entity: Option<EntityId>,
        dt: f32,
    }

    impl RuntimeScriptHost<'_> {
        fn slot_entity(&self, slot: usize) -> Option<EntityId> {
            (slot < self.scene.transforms.len()).then(|| self.scene.transforms.entity_at_slot(slot))
        }

        fn sync_physics_body_transform(&mut self, entity: EntityId) {
            if !self.physics.has_body(entity) {
                return;
            }
            self.scene.transforms.propagate();
            if let Some(world) = self.scene.transforms.world(entity) {
                let (scale, rotation, position) = world.to_scale_rotation_translation();
                self.physics.sync_body_transform(entity, Transform { translation: position, rotation, scale });
            }
        }

        fn asset_bytes(path: &str) -> Result<Vec<u8>, String> {
            read_runtime_asset_bytes(path)
                .map_err(|error| format!("Could not read visual-script asset '{path}': {error}"))
        }

        fn spawn_asset(
            &mut self,
            asset_path: &str,
            name: &str,
            position: Vec3,
            rotation_deg: Vec3,
            scale: Vec3,
        ) -> usize {
            let bytes = match Self::asset_bytes(asset_path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    log::warn!("[VisualScript] {error}");
                    return 0;
                }
            };
            let lower = asset_path.to_ascii_lowercase();
            let imported = if lower.ends_with(".obj") {
                load_obj_bytes(&bytes)
            } else if lower.ends_with(".ply") {
                load_ply_bytes(&bytes)
            } else {
                load_glb_bytes(&bytes)
            };
            let imported = match imported {
                Ok(imported) => imported,
                Err(error) => {
                    log::warn!("[VisualScript] Could not decode '{asset_path}': {error}");
                    return 0;
                }
            };
            self.spawn_imported(imported, name, position, rotation_deg, scale)
        }

        fn spawn_imported(
            &mut self,
            imported: SceneImport,
            name: &str,
            position: Vec3,
            rotation_deg: Vec3,
            scale: Vec3,
        ) -> usize {
            let material_assets = if imported.materials.is_empty() {
                vec![default_material(name, [0.8, 0.84, 0.9, 1.0], 0.3, 0.35)]
            } else {
                imported.materials.clone()
            };
            let material_ids: Vec<_> = material_assets
                .iter()
                .map(|material| self.renderer.push_material(self.rhi, material))
                .collect();
            let mesh_ids: Vec<_> = imported
                .meshes
                .iter()
                .map(|mesh| self.renderer.geometry.push_geometry(&mesh.geometry))
                .collect();
            let splat_ids: Vec<_> = imported
                .splats
                .iter()
                .map(|splat| self.renderer.splats.push_cloud(&splat.splats, splat.bounds))
                .collect();
            let root_rotation = Quat::from_euler(
                EulerRot::XYZ,
                rotation_deg.x.to_radians(),
                rotation_deg.y.to_radians(),
                rotation_deg.z.to_radians(),
            );

            if imported.nodes.is_empty() {
                let root = self.scene.spawn_entity(
                    name.to_owned(),
                    Transform {
                        translation: position,
                        rotation: root_rotation,
                        scale,
                    },
                    None,
                );
                for (index, mesh) in imported.meshes.iter().enumerate() {
                    if let (Some(&mesh_id), Some(&material_id)) = (
                        mesh_ids.get(index),
                        material_ids.get(mesh.material_index.min(material_ids.len() - 1)),
                    ) {
                        self.scene
                            .attach_mesh(root, mesh_id, material_id, mesh.geometry.bounds);
                    }
                }
                for (index, splat) in imported.splats.iter().enumerate() {
                    if let Some(&splat_id) = splat_ids.get(index) {
                        self.scene.attach_splat(root, splat_id, splat.bounds);
                    }
                }
                return self.scene.transforms.slot_of(root).unwrap_or(0);
            }

            let mut entities = vec![None; imported.nodes.len()];
            let mut root_entity = None;
            for (index, node) in imported.nodes.iter().enumerate() {
                let parent = node
                    .parent
                    .and_then(|parent| entities.get(parent).copied().flatten());
                let mut transform = node.transform;
                let entity_name = if parent.is_none() && root_entity.is_none() {
                    transform.translation += position;
                    transform.rotation = (root_rotation * transform.rotation).normalize();
                    transform.scale *= scale;
                    name.to_owned()
                } else {
                    node.name.clone()
                };
                let entity = self.scene.spawn_entity(entity_name, transform, parent);
                root_entity.get_or_insert(entity);
                entities[index] = Some(entity);
                for &mesh_index in &node.mesh_indices {
                    let Some(mesh) = imported.meshes.get(mesh_index) else {
                        continue;
                    };
                    let Some(&mesh_id) = mesh_ids.get(mesh_index) else {
                        continue;
                    };
                    let material_index = mesh.material_index.min(material_ids.len() - 1);
                    if let Some(&material_id) = material_ids.get(material_index) {
                        self.scene
                            .attach_mesh(entity, mesh_id, material_id, mesh.geometry.bounds);
                    }
                }
                for &splat_index in &node.splat_indices {
                    if let (Some(splat), Some(&splat_id)) =
                        (imported.splats.get(splat_index), splat_ids.get(splat_index))
                    {
                        self.scene.attach_splat(entity, splat_id, splat.bounds);
                    }
                }
            }
            let node_entities: Vec<EntityId> = entities.into_iter().flatten().collect();
            for clip in imported.animations {
                let mut animation = RuntimeAnimation::new(clip, node_entities.clone());
                animation.control(
                    "*", "Play", 1.0, true, 0.0, self.scene.time_sec, None,
                    &mut self.scene.transforms,
                );
                self.animations.push(animation);
            }

            root_entity
                .and_then(|entity| self.scene.transforms.slot_of(entity))
                .unwrap_or(0)
        }
    }

    fn default_material(
        name: &str,
        base_color: [f32; 4],
        metallic: f32,
        roughness: f32,
    ) -> PbrMaterialAsset {
        PbrMaterialAsset {
            name: format!("{name}_material"),
            base_color,
            metallic,
            roughness,
            emissive: [0.0; 3],
            ior: 1.5,
            transmission: 0.0,
        }
    }

    impl EngineScriptHost for RuntimeScriptHost<'_> {
        fn time_sec(&self) -> f32 {
            self.scene.time_sec
        }
        fn delta_time(&self) -> f32 {
            self.dt
        }

        fn set_script_entity_context(&mut self, entity: Option<EntityId>) {
            self.active_script_entity = entity;
        }

        fn control_animation(
            &mut self,
            clip_name: &str,
            action: &str,
            speed: f32,
            looping: bool,
            start_position: f32,
        ) {
            let now = self.scene.time_sec;
            let target = self.active_script_entity;
            for animation in self.animations.iter_mut() {
                animation.control(
                    clip_name,
                    action,
                    speed,
                    looping,
                    start_position,
                    now,
                    target,
                    &mut self.scene.transforms,
                );
            }
        }
        fn control_cinematic_path(&mut self, path_id: u64, action: &str) {
            if !self.cinematic_playback.control(self.cinematic_paths, path_id, action) {
                log::warn!("[CinematicPath] Could not execute '{action}' for path asset {path_id}");
            }
        }

        fn get_scene_object(&self, name: &str) -> (usize, bool) {
            let entity = if name.trim().is_empty() || name.trim() == "*" {
                if self.scene.transforms.is_empty() {
                    return (0, false);
                }
                self.scene.transforms.entity_at_slot(0)
            } else {
                match self.scene.find_entity_by_name(name.trim()) {
                    Some(entity) => entity,
                    None => return (0, false),
                }
            };
            self.scene
                .transforms
                .slot_of(entity)
                .map(|slot| (slot, true))
                .unwrap_or((0, false))
        }

        fn get_entity_count(&self) -> usize {
            self.scene.transforms.len()
        }

        fn get_position(&self, slot: usize) -> Vec3 {
            self.slot_entity(slot)
                .and_then(|entity| self.scene.transforms.local(entity))
                .map(|transform| transform.translation)
                .unwrap_or(Vec3::ZERO)
        }

        fn get_rotation_euler(&self, slot: usize) -> (Vec3, Vec3) {
            let Some(transform) = self
                .slot_entity(slot)
                .and_then(|entity| self.scene.transforms.local(entity))
            else {
                return (Vec3::ZERO, Vec3::ZERO);
            };
            let (x, y, z) = transform.rotation.to_euler(EulerRot::XYZ);
            let radians = Vec3::new(x, y, z);
            (
                Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees()),
                radians,
            )
        }

        fn get_scale(&self, slot: usize) -> Vec3 {
            self.slot_entity(slot)
                .and_then(|entity| self.scene.transforms.local(entity))
                .map(|transform| transform.scale)
                .unwrap_or(Vec3::ONE)
        }

        fn get_camera_position(&self) -> Vec3 {
            self.scene.camera.position
        }

        fn get_sun_intensity(&self) -> f32 {
            self.scene
                .lights
                .iter()
                .next()
                .map(|(_, light)| light.intensity)
                .unwrap_or(4.5)
        }

        fn set_position(&mut self, slot: usize, position: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.translation = position;
                    self.scene.transforms.set_local(entity, transform);
                    self.sync_physics_body_transform(entity);
                }
            }
        }

        fn translate_entity(&mut self, slot: usize, delta: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.translation += delta;
                    self.scene.transforms.set_local(entity, transform);
                    self.sync_physics_body_transform(entity);
                }
            }
        }

        fn rotate_entity(&mut self, slot: usize, axis: Vec3, angle_rad: f32) {
            let Some(entity) = self.slot_entity(slot) else {
                return;
            };
            let Some(mut transform) = self.scene.transforms.local(entity) else {
                return;
            };
            let axis = axis.normalize_or_zero();
            if axis.length_squared() > 1e-6 {
                transform.rotation =
                    (Quat::from_axis_angle(axis, angle_rad) * transform.rotation).normalize();
                self.scene.transforms.set_local(entity, transform);
                self.sync_physics_body_transform(entity);
            }
        }

        fn set_rotation_euler(&mut self, slot: usize, degrees: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.rotation = Quat::from_euler(
                        EulerRot::XYZ,
                        degrees.x.to_radians(),
                        degrees.y.to_radians(),
                        degrees.z.to_radians(),
                    );
                    self.scene.transforms.set_local(entity, transform);
                    self.sync_physics_body_transform(entity);
                }
            }
        }

        fn rotate_euler(&mut self, slot: usize, delta_degrees: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    let delta = Quat::from_euler(
                        EulerRot::XYZ,
                        delta_degrees.x.to_radians(),
                        delta_degrees.y.to_radians(),
                        delta_degrees.z.to_radians(),
                    );
                    transform.rotation = (delta * transform.rotation).normalize();
                    self.scene.transforms.set_local(entity, transform);
                    self.sync_physics_body_transform(entity);
                }
            }
        }

        fn look_at(&mut self, slot: usize, target: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    let forward = (target - transform.translation).normalize_or_zero();
                    if forward.length_squared() > 1e-6 {
                        let matrix = Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y).inverse();
                        transform.rotation = matrix.to_scale_rotation_translation().1.normalize();
                        self.scene.transforms.set_local(entity, transform);
                        self.sync_physics_body_transform(entity);
                    }
                }
            }
        }

        fn set_scale(&mut self, slot: usize, scale: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.scale = scale;
                    self.scene.transforms.set_local(entity, transform);
                    self.sync_physics_body_transform(entity);
                }
            }
        }

        fn scale_entity(&mut self, slot: usize, factor: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.scale *= factor;
                    self.scene.transforms.set_local(entity, transform);
                    self.sync_physics_body_transform(entity);
                }
            }
        }

        fn add_scale(&mut self, slot: usize, delta: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.scale = (transform.scale + delta).max(Vec3::splat(0.01));
                    self.scene.transforms.set_local(entity, transform);
                    self.sync_physics_body_transform(entity);
                }
            }
        }

        fn despawn_entity(&mut self, slot: usize) {
            if let Some(entity) = self.slot_entity(slot) {
                self.animations.retain(|animation| !animation.references_entity(entity));
                self.physics.remove_entity(entity);
                self.scene.despawn_entity(entity);
            }
        }

        fn apply_impulse(&mut self, slot: usize, impulse: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                self.physics.apply_impulse(entity, impulse);
            }
        }

        fn physics_switch_to_kinematic(&mut self, slot: usize) {
            if let Some(entity) = self.slot_entity(slot) {
                self.physics.switch_to_kinematic(entity);
            }
        }

        fn physics_switch_to_rigidbody(&mut self, slot: usize) {
            if let Some(entity) = self.slot_entity(slot) {
                self.physics.switch_to_rigidbody(entity);
            }
        }

        fn physics_switch_to_static(&mut self, slot: usize) {
            if let Some(entity) = self.slot_entity(slot) {
                self.physics.switch_to_static(entity);
            }
        }

        fn physics_move_kinematic(&mut self, slot: usize, pos: Vec3, euler_deg: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                let rotation = Quat::from_euler(EulerRot::XYZ,
                    euler_deg.x.to_radians(), euler_deg.y.to_radians(), euler_deg.z.to_radians());
                self.physics.move_kinematic(entity, pos, rotation, self.dt);
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.translation = pos;
                    transform.rotation = rotation;
                    self.scene.transforms.set_local(entity, transform);
                }
            }
        }

        fn physics_get_motion(&self, slot: usize) -> (u32, bool, bool) {
            let Some(entity) = self.slot_entity(slot) else { return (0, false, false) };
            match self.physics.motion_type(entity) {
                Some(MotionType::Static) => (0, true, false),
                Some(MotionType::Kinematic) => (1, true, true),
                Some(MotionType::Dynamic) => (2, true, true),
                None => (0, false, false),
            }
        }

        fn add_mesh(
            &mut self,
            name: &str,
            source: &str,
            position: Vec3,
            rotation_deg: Vec3,
            scale: Vec3,
            color: Vec3,
            metallic: f32,
            roughness: f32,
        ) -> usize {
            let source_lower = source.trim().to_ascii_lowercase();
            if [".glb", ".gltf", ".obj", ".ply"]
                .iter()
                .any(|extension| source_lower.ends_with(extension))
            {
                return self.spawn_asset(source, name, position, rotation_deg, scale);
            }
            let geometry_name = match source_lower.as_str() {
                "torus_knot" | "knot" => "torusKnot",
                "torus" | "ring" => "ring",
                "plane" | "quad" => "quad",
                "pbr_sphere" | "icosphere" | "ico" => "sphere",
                _ => source.trim(),
            };
            let geometry = create_named_geometry(geometry_name);
            let mesh = self.renderer.geometry.push_geometry(&geometry);
            let material = self.renderer.push_material(
                self.rhi,
                &default_material(
                    name,
                    [color.x, color.y, color.z, 1.0],
                    metallic.clamp(0.0, 1.0),
                    roughness.clamp(0.04, 1.0),
                ),
            );
            let transform = Transform {
                translation: position,
                rotation: Quat::from_euler(
                    EulerRot::XYZ,
                    rotation_deg.x.to_radians(),
                    rotation_deg.y.to_radians(),
                    rotation_deg.z.to_radians(),
                ),
                scale,
            };
            let entity = self.scene.spawn_entity(name.to_owned(), transform, None);
            self.scene
                .attach_mesh(entity, mesh, material, geometry.bounds);
            self.scene.transforms.slot_of(entity).unwrap_or(0)
        }

        fn add_glb(
            &mut self,
            asset_path: &str,
            name: &str,
            position: Vec3,
            rotation_deg: Vec3,
            scale: Vec3,
        ) -> usize {
            self.spawn_asset(asset_path, name, position, rotation_deg, scale)
        }


        fn send_impulse_rpc(&mut self, slot: usize, impulse: Vec3) {
            self.net.send_packet(&ReplicationPacket::ApplyImpulseRpc {
                entity_slot: slot as u32,
                impulse: impulse.to_array(),
            });
        }

        fn net_connect(&mut self, url: &str, room: &str) {
            log::info!("[RuntimeNet] Connect requested: url={url}, room={room}, mode=direct");
            self.net.connect(url, room);
        }

        fn net_connect_matchmaking(&mut self, url: &str, queue: &str, region: &str, max_players: u16) {
            log::info!("[RuntimeNet] Connect requested: url={url}, mode=matchmaking, queue={queue}, region={region}, max_players={max_players}");
            self.net.connect_matchmaking(url, queue, region, max_players);
        }

        fn net_disconnect(&mut self) {
            self.net.disconnect();
        }

        fn net_get_peers(&self) -> (usize, bool) {
            (self.net.connected_peers(), self.net.is_connected())
        }

        fn net_activate_full_pos_rot(&mut self, slot: usize, enabled: bool, rate_hz: f32) {
            let mask = if enabled { NetEmitMask::POS_AND_ROT } else { NetEmitMask::NONE };
            self.net.set_entity_sync(slot as u32, mask, rate_hz);
        }

        fn net_set_entity_sync(
            &mut self, slot: usize, pos: bool, rot: bool, scale: bool,
            anim: bool, sprite: bool, material: bool, rate_hz: f32,
        ) {
            self.net.set_entity_sync_flags(slot as u32, pos, rot, scale, anim, sprite, material, rate_hz);
        }

        fn net_emit_position(&mut self, slot: usize, pos: Vec3) {
            self.net.emit_position(slot as u32, pos.to_array());
        }

        fn net_emit_rotation(&mut self, slot: usize, euler_deg: Vec3) {
            let q = Quat::from_euler(EulerRot::XYZ, euler_deg.x.to_radians(), euler_deg.y.to_radians(), euler_deg.z.to_radians());
            self.net.emit_rotation(slot as u32, q.to_array());
        }

        fn net_emit_scale(&mut self, slot: usize, scale: Vec3) {
            self.net.emit_scale(slot as u32, scale.to_array());
        }

        fn net_emit_transform(&mut self, slot: usize, pos: Vec3, euler_deg: Vec3) {
            let q = Quat::from_euler(EulerRot::XYZ, euler_deg.x.to_radians(), euler_deg.y.to_radians(), euler_deg.z.to_radians());
            self.net.emit_transform(slot as u32, pos.to_array(), q.to_array());
        }

        fn net_emit_vertex_anim(&mut self, slot: usize, mode: u32, speed: f32, amp: f32, freq: f32, morph_weight: f32) {
            self.net.emit_vertex_anim(slot as u32, mode, speed, amp, freq, morph_weight);
        }

        fn net_emit_sprite_anim(&mut self, slot: usize, enabled: bool, start_frame: u32, frame_count: u32, fps: f32, flip_x: bool) {
            self.net.emit_sprite_anim(slot as u32, enabled, start_frame, frame_count, fps, flip_x);
        }

        fn net_emit_material(&mut self, slot: usize, color: Vec3, alpha: f32, metallic: f32, roughness: f32, emissive: Vec3) {
            self.net.emit_material(
                slot as u32,
                [color.x.clamp(0.0, 1.0), color.y.clamp(0.0, 1.0), color.z.clamp(0.0, 1.0), alpha.clamp(0.0, 1.0)],
                metallic, roughness,
                [emissive.x.max(0.0), emissive.y.max(0.0), emissive.z.max(0.0)],
            );
        }

        fn set_sun_intensity(&mut self, intensity: f32) {
            if let Some((_, light)) = self.scene.lights.iter_mut().next() {
                light.intensity = intensity.max(0.0);
            }
        }
    }


struct RuntimeState{rhi:WgpuRhiDevice,renderer:VoodooRenderer,scene:Scene,net:NetworkSession,net_entities_scratch:Vec<EntityId>,remote_motion_types:HashMap<EntityId,MotionType>,soft_bodies:SoftBodyRuntimeSystem,animations:Vec<RuntimeAnimation>,cinematic_paths:Vec<SavedCinematicPath>,cinematic_playback:RuntimeCinematicPlayback,orbit:OrbitCameraController,physics:PhysicsWorld,physics_collisions:Vec<CollisionEvent>,script:CompiledProgram,vm:ScriptVm,started:bool,vm_running:bool,entity_sub_scripts:HashMap<EntityId,CompiledProgram>,entity_sub_script_vms:HashMap<EntityId,ScriptVm>,sub_scripts_dispatched_loaded:HashSet<EntityId>,active_sub_script_ids:Vec<EntityId>,collision_entities_scratch:Vec<EntityId>,width:u32,height:u32,yaw:f32,pitch:f32,cursor:Option<PhysicalPosition<f64>>,drag:bool,keys:[bool;8],mode:u8,character_controller:bool,feet:Vec3,velocity:Vec3,grounded:bool,bob:f32}
fn key_i(k:KeyCode)->Option<usize>{match k{KeyCode::KeyW|KeyCode::ArrowUp=>Some(0),KeyCode::KeyS|KeyCode::ArrowDown=>Some(1),KeyCode::KeyA|KeyCode::ArrowLeft=>Some(2),KeyCode::KeyD|KeyCode::ArrowRight=>Some(3),KeyCode::KeyQ=>Some(4),KeyCode::KeyE=>Some(5),KeyCode::ShiftLeft|KeyCode::ShiftRight=>Some(6),KeyCode::Space=>Some(7),_=>None}}
fn look(s:&mut RuntimeState,x:f32,y:f32){if s.mode==0{if s.drag{s.orbit.rotate(x,y);s.scene.camera.position=s.orbit.position();s.scene.camera.forward=s.orbit.forward()}return}if s.mode!=1&&!s.drag{return}s.yaw-=x*0.005;s.pitch=(s.pitch-y*0.005).clamp(-1.52,1.52);s.scene.camera.forward=Vec3::new(s.pitch.cos()*s.yaw.sin(),s.pitch.sin(),s.pitch.cos()*s.yaw.cos()).normalize_or_zero()}
fn frame(s:&mut RuntimeState,dt:f32){
 let(w,h)=s.rhi.surface_size();if w==0||h==0{return}if w!=s.width||h!=s.height{s.width=w;s.height=h;s.renderer.resize(&mut s.rhi,w,h)}
 s.scene.time_sec+=dt;s.scene.camera.aspect=w as f32/h as f32;
 if s.vm_running {
  // Resolve ownership before simulation so remote-owned rigid bodies cannot
  // advance locally and overwrite the authenticated owner's snapshots.
  let mut incoming_net = Vec::new();
  for event in s.net.poll_events() {
   match event {
    NetworkEvent::Packet { peer_id, packet } => {
     let slot = match &packet {
      ReplicationPacket::TransformSnapshot { entity_slot, .. }
      | ReplicationPacket::PositionSync { entity_slot, .. }
      | ReplicationPacket::RotationSync { entity_slot, .. }
      | ReplicationPacket::ScaleSync { entity_slot, .. }
      | ReplicationPacket::VertexAnimSync { entity_slot, .. }
      | ReplicationPacket::SpriteAnimSync { entity_slot, .. }
      | ReplicationPacket::MaterialSync { entity_slot, .. }
      | ReplicationPacket::ApplyImpulseRpc { entity_slot, .. } => *entity_slot,
     };
     if !peer_id.is_empty() && s.net.entity_owner(slot) != Some(peer_id.as_str()) {
      log::warn!("[RuntimeNet] Ignored packet from non-owner peer={peer_id} entity_slot={slot}");
      continue;
     }
     // The server relays packets to their sender too.
     // Never apply our own authoritative transforms back onto locally simulated bodies.
     if state.net.owns_entity(slot)
         && matches!(
             &packet,
             ReplicationPacket::TransformSnapshot { .. }
                 | ReplicationPacket::PositionSync { .. }
                 | ReplicationPacket::RotationSync { .. }
         )
     {
         continue;
     }
     incoming_net.push(packet);
    }
    NetworkEvent::ObjectOwner { entity_slot, peer_id } => {
     let slot=entity_slot as usize;
     if slot<s.scene.transforms.len() {
      let entity=s.scene.transforms.entity_at_slot(slot);
      if s.net.local_peer_id()==Some(peer_id.as_str()) {
       if let Some(motion)=s.remote_motion_types.remove(&entity) { s.physics.set_motion_type(entity,motion); }
      } else if !s.remote_motion_types.contains_key(&entity) {
       if let Some(motion)=s.physics.motion_type(entity) {
        s.remote_motion_types.insert(entity,motion);
        if motion==MotionType::Dynamic { s.physics.switch_to_kinematic(entity); }
       }
      }
     }
    }
    NetworkEvent::EntitySpawned { request_id, network_entity_id, owner_peer_id, prefab_key, .. } => {
     log::info!(
      "[RuntimeNet] Entity spawn received but runtime prefab instantiation is not wired yet: network_entity_id={network_entity_id}, owner_peer_id={owner_peer_id}, prefab_key={prefab_key}, request_id={request_id}"
     );
    }
    NetworkEvent::EntityDespawned { network_entity_id, owner_peer_id } => {
     log::info!(
      "[RuntimeNet] Entity despawn received but runtime scene cleanup is not wired yet: network_entity_id={network_entity_id}, owner_peer_id={owner_peer_id}"
     );
    }
    NetworkEvent::SpawnRejected { request_id, reason } => {
     log::warn!("[RuntimeNet] Entity spawn rejected: request_id={request_id}, reason={reason}");
    }
    NetworkEvent::PeerJoined { peer_id } => {
     log::info!("[RuntimeNet] Peer joined '{}'; sending current authoritative scene snapshot", peer_id);
     s.net.force_emit_owned_snapshots();
    }
    NetworkEvent::ObjectOwnerReleased { .. } | NetworkEvent::Connected { .. } => {}
   }
  }
  s.physics.step_and_sync_into(dt,&mut s.scene.transforms,&mut s.physics_collisions);
  s.scene.transforms.propagate();
  let has_collisions=!s.physics_collisions.is_empty();
  {
   let (scene, physics, renderer, rhi) = (&mut s.scene, &mut s.physics, &mut s.renderer, &mut s.rhi);
   voodoo_runtime::apply_replication_packets(scene, physics, &incoming_net, |material_id, base_color, metallic, roughness, emissive| {
    renderer.update_material(rhi, material_id, base_color, metallic, roughness, emissive);
   });
  }
  let has_net_events=!incoming_net.is_empty();
  {let mut host=RuntimeScriptHost{scene:&mut s.scene,renderer:&mut s.renderer,rhi:&mut s.rhi,physics:&mut s.physics,net:&mut s.net,animations:&mut s.animations,cinematic_paths:&s.cinematic_paths,cinematic_playback:&mut s.cinematic_playback,active_script_entity:None,dt};execute_main_script_frame(&mut s.vm,&s.script,&mut s.started,has_collisions,has_net_events,&mut host)}
  // Collect after main-script events so entities spawned during OnStart/OnTick are included.
  s.active_sub_script_ids.clear();
  for &entity in s.entity_sub_scripts.keys(){if s.scene.entities.contains_key(entity){s.active_sub_script_ids.push(entity)}}
  s.collision_entities_scratch.clear();
  for collision in &s.physics_collisions {
   s.collision_entities_scratch.push(collision.entity_a);
   s.collision_entities_scratch.push(collision.entity_b);
  }
  s.collision_entities_scratch.sort_unstable();
  s.collision_entities_scratch.dedup();
  s.net_entities_scratch.clear();
  for packet in &incoming_net {
   let slot = match packet {
    ReplicationPacket::TransformSnapshot { entity_slot, .. }
    | ReplicationPacket::PositionSync { entity_slot, .. }
    | ReplicationPacket::RotationSync { entity_slot, .. }
    | ReplicationPacket::ScaleSync { entity_slot, .. }
    | ReplicationPacket::VertexAnimSync { entity_slot, .. }
    | ReplicationPacket::SpriteAnimSync { entity_slot, .. }
    | ReplicationPacket::MaterialSync { entity_slot, .. }
    | ReplicationPacket::ApplyImpulseRpc { entity_slot, .. } => *entity_slot as usize,
   };
   if slot < s.scene.transforms.len() {
    s.net_entities_scratch.push(s.scene.transforms.entity_at_slot(slot));
   }
  }
  s.net_entities_scratch.sort_unstable();
  s.net_entities_scratch.dedup();
  {let mut host=RuntimeScriptHost{scene:&mut s.scene,renderer:&mut s.renderer,rhi:&mut s.rhi,physics:&mut s.physics,net:&mut s.net,animations:&mut s.animations,cinematic_paths:&s.cinematic_paths,cinematic_playback:&mut s.cinematic_playback,active_script_entity:None,dt};execute_sub_script_frame(&s.entity_sub_scripts,&mut s.entity_sub_script_vms,&mut s.sub_scripts_dispatched_loaded,&s.active_sub_script_ids,&s.collision_entities_scratch,&s.net_entities_scratch,&mut host)}
  for (slot_u32, _) in s.net.tracked_slots() {
   if !s.net.owns_entity(slot_u32) { continue; }
   let slot = slot_u32 as usize;
   if slot >= s.scene.transforms.len() { continue; }
   let entity = s.scene.transforms.entity_at_slot(slot);
   let Some(transform) = s.scene.transforms.local(entity) else { continue; };
   let instance = s.scene.instances.iter().find(|instance| instance.entity == entity);
   let anim = instance.map(|i| (i.vertex_anim.mode as u32, i.vertex_anim.speed, i.vertex_anim.amplitude, i.vertex_anim.frequency, i.vertex_anim.morph_weight));
   let sprite = instance.map(|i| (i.sprite.enabled, i.sprite.start_frame, i.sprite.frame_count, i.sprite.fps, i.sprite.flip_x));
   let material = instance.and_then(|i| s.renderer.material_snapshot(i.material));
   s.net.emit_tracked_deltas(slot_u32, dt, transform.translation.to_array(), transform.rotation.to_array(), transform.scale.to_array(), anim, sprite, material);
  }
  let animation_time=s.scene.time_sec;
  for animation in &mut s.animations { animation.update(animation_time,&mut s.scene.transforms); }
 } else {
  s.physics_collisions.clear();
 }
 s.scene.transforms.propagate();if s.vm_running{s.soft_bodies.step(dt,&s.scene,&mut s.renderer,&mut s.rhi);}let f=s.scene.camera.forward.normalize_or_zero();
 if s.mode==1{let yf=Vec3::new(s.yaw.sin(),0.0,s.yaw.cos()).normalize_or_zero();let r=yf.cross(Vec3::Y).normalize_or_zero();let wish=(yf*((s.keys[0]as i8-s.keys[1]as i8)as f32)+r*((s.keys[3]as i8-s.keys[2]as i8)as f32)).normalize_or_zero();let v=wish*(6.2*if s.keys[6]{1.65}else{1.0});let a=if s.grounded{18.0}else{5.5};let b=(a*dt).clamp(0.0,1.0);s.velocity.x+=(v.x-s.velocity.x)*b;s.velocity.z+=(v.z-s.velocity.z)*b;if s.grounded{if s.velocity.y<0.0{s.velocity.y=0.0}if s.keys[7]{s.velocity.y=8.0;s.grounded=false}}else{s.velocity.y-=21.0*dt}if s.character_controller{if let Some(character)=s.physics.move_character(s.velocity,dt){s.feet=character.position;s.velocity=character.velocity;s.grounded=character.grounded}}else{s.velocity.y-=21.0*dt;s.feet+=s.velocity*dt;if s.feet.y<=0.0{s.feet.y=0.0;s.velocity.y=0.0;s.grounded=true}else{s.grounded=false}}let hs=s.velocity.x.hypot(s.velocity.z);if s.grounded&&hs>0.4{s.bob+=dt*hs*2.1}else{s.bob*=(1.0-10.0*dt).max(0.0)}s.scene.camera.position=s.feet+Vec3::Y*(1.72+if s.grounded{s.bob.sin()*0.055}else{0.0});s.scene.camera.forward=Vec3::new(s.pitch.cos()*s.yaw.sin(),s.pitch.sin(),s.pitch.cos()*s.yaw.cos()).normalize_or_zero()
 }else if s.mode==0{let v=6.0*dt*if s.keys[6]{1.65}else{1.0};let h=(s.keys[3]as i8-s.keys[2]as i8)as f32*v;let fw=(s.keys[0]as i8-s.keys[1]as i8)as f32*v;let y=(s.keys[5]as i8-s.keys[4]as i8)as f32*v;s.orbit.pan(h,y,fw);s.scene.camera.position=s.orbit.position();s.scene.camera.forward=s.orbit.forward()}else{let r=Vec3::new(f.z,0.0,-f.x).normalize_or_zero();let v=6.0*dt*if s.keys[6]{1.65}else{1.0};if s.keys[0]{s.scene.camera.position+=f*v}if s.keys[1]{s.scene.camera.position-=f*v}if s.keys[2]{s.scene.camera.position-=r*v}if s.keys[3]{s.scene.camera.position+=r*v}if s.keys[4]{s.scene.camera.position.y-=v}if s.keys[5]{s.scene.camera.position.y+=v}}
  if let Some(pose)=s.cinematic_playback.update(&s.cinematic_paths,dt){s.scene.camera.position=pose.position;s.scene.camera.forward=(pose.look_at-pose.position).normalize_or_zero();s.scene.camera.fov_y_rad=pose.fov_deg.to_radians();}
let view=match s.rhi.acquire_surface_view(){Ok(v)=>v,Err(e)=>{log::warn!("Runtime surface error: {e}");return}};let mut enc=s.rhi.create_command_encoder("Voodoo Runtime Frame");s.renderer.render_frame(&mut s.rhi,&s.scene,view,enc.as_mut());s.rhi.submit_and_present(enc,view)
}
struct RuntimeApp{window:Option<Arc<Window>>,state:Option<RuntimeState>,last:Instant}
impl Default for RuntimeApp{fn default()->Self{Self{window:None,state:None,last:Instant::now()}}}
impl ApplicationHandler for RuntimeApp{
 fn resumed(&mut self,el:&ActiveEventLoop){if self.window.is_some(){return}let root=runtime_root();let app_name=std::fs::read_to_string(root.join("voodoo.runtime.json")).ok().and_then(|j|serde_json::from_str::<serde_json::Value>(&j).ok()).and_then(|v|v.get("app_name").and_then(serde_json::Value::as_str).map(str::to_owned)).filter(|name|!name.trim().is_empty()).unwrap_or_else(||"Voodoo Rust Runtime".to_owned());let full=std::fs::read_to_string(root.join("voodoo.desktop.config.json")).ok().and_then(|j|serde_json::from_str::<serde_json::Value>(&j).ok()).and_then(|v|v.get("desktop_start_fullscreen").and_then(serde_json::Value::as_bool)).unwrap_or(false);let attrs=Window::default_attributes().with_title(&app_name).with_inner_size(LogicalSize::new(1280.0,720.0)).with_fullscreen(if full{Some(Fullscreen::Borderless(None))}else{None});let win=Arc::new(el.create_window(attrs).expect("create runtime window"));let z=win.inner_size();let mut rhi=WgpuRhiDevice::new(win.clone(),z.width.max(1),z.height.max(1)).expect("initialize native RHI");let mut renderer=VoodooRenderer::new(&mut rhi);let(mut scene,mode,script,entity_sub_scripts,mut physics,soft_bodies,orbit,animations,cinematic_paths,network_settings)=load_project(&mut rhi,&mut renderer).unwrap_or_else(|e|panic!("Runtime project startup failed: {e}"));let f=scene.camera.forward.normalize_or_zero();let yaw=f.x.atan2(f.z);let feet=if mode==1{Vec3::new(scene.camera.position.x,100.0,scene.camera.position.z)}else{scene.camera.position-Vec3::Y*1.72};if mode==1{scene.camera.position=feet+Vec3::Y*1.72;scene.camera.forward=Vec3::new(yaw.sin(),0.0,yaw.cos()).normalize_or_zero();}let character_controller=if mode==1{let created=physics.create_character(feet,0.35,0.55);if created{log::info!("[RuntimePhysics] FPS character controller created at {:?} (backend: {})",feet,physics.backend_name());}else{log::error!("[RuntimePhysics] FPS character controller creation failed; using legacy movement");}created}else{false};let sub_script_count=entity_sub_scripts.len();let mut net=NetworkSession::new();for(slot,mask,rate_hz)in network_settings{net.set_entity_sync(slot,voodoo_net::NetEmitMask(mask),rate_hz);}self.state=Some(RuntimeState{rhi,renderer,scene,net,net_entities_scratch:Vec::with_capacity(128),remote_motion_types:HashMap::with_capacity(64),soft_bodies,animations,cinematic_paths,cinematic_playback:RuntimeCinematicPlayback::default(),orbit,physics,physics_collisions:Vec::with_capacity(64),script,vm:ScriptVm::new(),started:false,vm_running:true,entity_sub_script_vms:entity_sub_scripts.keys().copied().map(|entity|(entity,ScriptVm::new())).collect(),entity_sub_scripts,sub_scripts_dispatched_loaded:HashSet::with_capacity(sub_script_count),active_sub_script_ids:Vec::with_capacity(sub_script_count),collision_entities_scratch:Vec::with_capacity(128),width:z.width.max(1),height:z.height.max(1),yaw,pitch:if mode==1{0.0}else{f.y.clamp(-1.0,1.0).asin()},cursor:None,drag:false,keys:[false;8],mode,character_controller,feet,velocity:Vec3::ZERO,grounded:true,bob:0.0});self.window=Some(win);self.last=Instant::now()}
 fn window_event(&mut self,el:&ActiveEventLoop,_:WindowId,e:WindowEvent){match e{
 WindowEvent::CloseRequested=>el.exit(),
 WindowEvent::Resized(z)=>if let Some(s)=self.state.as_mut(){if z.width>0&&z.height>0{s.rhi.resize_surface(z.width,z.height);s.renderer.resize(&mut s.rhi,z.width,z.height);s.width=z.width;s.height=z.height}},
 WindowEvent::Focused(false)=>if let Some(s)=self.state.as_mut(){s.keys=[false;8];s.drag=false;s.cursor=None},
 WindowEvent::KeyboardInput{event,..}=>if let PhysicalKey::Code(k)=event.physical_key{if let(Some(s),Some(i))=(self.state.as_mut(),key_i(k)){s.keys[i]=event.state==ElementState::Pressed}},
 WindowEvent::CursorMoved{position,..}=>if let Some(s)=self.state.as_mut(){if let Some(p)=s.cursor{look(s,(position.x-p.x)as f32,(position.y-p.y)as f32)}s.cursor=Some(position)},
 WindowEvent::MouseInput{state,button,..}=>if let Some(s)=self.state.as_mut(){if matches!(button,MouseButton::Left|MouseButton::Right){s.drag=state==ElementState::Pressed}},
 WindowEvent::MouseWheel{delta,..}=>if let Some(s)=self.state.as_mut(){if s.mode==0{let d=match delta{MouseScrollDelta::LineDelta(_,y)=>y*0.8,MouseScrollDelta::PixelDelta(p)=>p.y as f32*0.01};s.orbit.zoom(d);s.scene.camera.position=s.orbit.position();s.scene.camera.forward=s.orbit.forward()}else if s.mode!=1{let d=match delta{MouseScrollDelta::LineDelta(_,y)=>y*0.8,MouseScrollDelta::PixelDelta(p)=>p.y as f32*0.01};s.scene.camera.position+=s.scene.camera.forward.normalize_or_zero()*d}},
 WindowEvent::RedrawRequested=>if let Some(s)=self.state.as_mut(){let n=Instant::now();let dt=n.duration_since(self.last).as_secs_f32().clamp(0.001,0.1);self.last=n;frame(s,dt)},_=>{}}}
 fn about_to_wait(&mut self,_:&ActiveEventLoop){if let Some(w)=self.window.as_ref(){w.request_redraw()}}
}
fn main(){init_runtime_logging();let e=EventLoop::new().expect("create event loop");e.set_control_flow(ControlFlow::Poll);e.run_app(&mut RuntimeApp::default()).expect("run runtime")}
