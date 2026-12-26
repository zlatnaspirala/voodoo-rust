//! Standalone Emscripten game-runtime entry point.
//!
//! This binary owns runtime systems only. It does not import the editor app,
//! egui, winit, editor project panels, or packaging code.

#[cfg(target_os = "emscripten")]
mod web {
    use std::collections::{BTreeSet, HashMap, HashSet};
    use std::ffi::{CStr, CString, c_char, c_int, c_void};

    use glam::{EulerRot, Mat4, Quat, Vec3};
    use voodoo_core::{EntityId, ProjectionMode, Scene, Transform};
    use voodoo_runtime::physics::{BodyDesc, BodyShape, CollisionEvent, MotionType, PhysicsWorld};
    use voodoo_gltf::{
        GeometryBucket, PbrMaterialAsset, PbrMaterialTextureSet, SceneImport, create_box, create_icosphere,
        create_named_geometry, create_plane, load_glb_bytes, load_obj_bytes, load_ply_bytes,
    };
    use voodoo_graph::{CompiledProgram, EngineScriptHost, ScriptVm, compile_visual_script, compile_visual_script_with_variables};
    use voodoo_render::VoodooRenderer;
    use voodoo_render::texture_atlas::{AtlasImage, build_texture_atlas};
    use voodoo_rhi::RhiDevice;
    use voodoo_rhi_emdawn::EmdawnRhiDevice;
    use voodoo_runtime::{execute_main_script_frame, execute_sub_script_frame};
    use voodoo_runtime::animation::RuntimeAnimation;
    use voodoo_runtime::cinematic::RuntimeCinematicPlayback;
    use voodoo_runtime::orbit_camera::OrbitCameraController;
    use voodoo_runtime::softbody::SoftBodyRuntimeSystem;
    use voodoo_net::{NetEmitMask, NetTransport, NetworkEvent, NetworkSession, ReplicationPacket};
    use voodoo_runtime::project::{SavedCinematicPath, SavedGeometryRef, SavedMaterial, SavedMeshGeometry, SavedPrimitiveKind, SavedProjectFile};

    unsafe extern "C" {
        fn emscripten_set_main_loop_arg(
            func: extern "C" fn(*mut c_void),
            arg: *mut c_void,
            fps: i32,
            simulate_infinite_loop: i32,
        );
        fn emscripten_get_now() -> f64;
        fn emscripten_console_log(message: *const c_char);
        fn emscripten_run_script(script: *const c_char);
        fn emscripten_run_script_string(script: *const c_char) -> *const c_char;
        fn emscripten_set_mousemove_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const RuntimeMouseEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        fn emscripten_set_mousedown_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const RuntimeMouseEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        fn emscripten_set_mouseup_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const RuntimeMouseEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        fn emscripten_set_wheel_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const RuntimeWheelEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        fn emscripten_set_keydown_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const RuntimeKeyboardEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
        fn emscripten_set_keyup_callback_on_thread(
            target: *const c_char,
            user_data: *mut c_void,
            use_capture: c_int,
            callback: extern "C" fn(c_int, *const RuntimeKeyboardEvent, *mut c_void) -> c_int,
            thread: *mut c_void,
        ) -> c_int;
    }

    #[repr(C)]
    struct RuntimeMouseEvent {
        timestamp: f64,
        screen_x: c_int,
        screen_y: c_int,
        client_x: c_int,
        client_y: c_int,
        // Emscripten declares these four modifier fields as C bool (1 byte).
        // Using c_int here shifts every field after client_y and corrupts the
        // button/movement data as well as the nested wheel-event layout.
        ctrl_key: u8,
        shift_key: u8,
        alt_key: u8,
        meta_key: u8,
        button: u16,
        buttons: u16,
        movement_x: c_int,
        movement_y: c_int,
        target_x: c_int,
        target_y: c_int,
        canvas_x: c_int,
        canvas_y: c_int,
        padding: c_int,
    }

    #[repr(C)]
    struct RuntimeWheelEvent {
        mouse: RuntimeMouseEvent,
        delta_x: f64,
        delta_y: f64,
        delta_z: f64,
        delta_mode: u32,
    }

    // Keep this FFI declaration synchronized with emscripten/html5.h.
    // Emscripten pads EmscriptenMouseEvent to 8-byte alignment so the wheel
    // event's first f64 delta starts at offset 64.
    const _: () = {
        assert!(std::mem::size_of::<RuntimeMouseEvent>() == 64);
        assert!(std::mem::offset_of!(RuntimeMouseEvent, client_x) == 16);
        assert!(std::mem::offset_of!(RuntimeMouseEvent, ctrl_key) == 24);
        assert!(std::mem::offset_of!(RuntimeMouseEvent, button) == 28);
        assert!(std::mem::offset_of!(RuntimeMouseEvent, buttons) == 30);
        assert!(std::mem::offset_of!(RuntimeMouseEvent, movement_x) == 32);
        assert!(std::mem::offset_of!(RuntimeMouseEvent, target_x) == 40);
        assert!(std::mem::offset_of!(RuntimeMouseEvent, canvas_x) == 48);
        assert!(std::mem::offset_of!(RuntimeMouseEvent, padding) == 56);
        assert!(std::mem::offset_of!(RuntimeWheelEvent, delta_x) == 64);
    };

    #[repr(C)]
    struct RuntimeKeyboardEvent {
        timestamp: f64,
        location: u32,
        // Emscripten declares these modifier flags as C bool (1 byte).
        ctrl_key: u8,
        shift_key: u8,
        alt_key: u8,
        meta_key: u8,
        repeat: u8,
        char_code: u32,
        key_code: u32,
        which: u32,
        key: [c_char; 32],
        code: [c_char; 32],
        char_value: [c_char; 32],
        locale: [c_char; 32],
    }

    // Keep this FFI declaration synchronized with Emscripten 6.x html5.h.
    const _: () = {
        assert!(std::mem::offset_of!(RuntimeKeyboardEvent, location) == 8);
        assert!(std::mem::offset_of!(RuntimeKeyboardEvent, ctrl_key) == 12);
        assert!(std::mem::offset_of!(RuntimeKeyboardEvent, char_code) == 20);
        assert!(std::mem::offset_of!(RuntimeKeyboardEvent, key) == 32);
        assert!(std::mem::offset_of!(RuntimeKeyboardEvent, code) == 64);
        assert!(std::mem::offset_of!(RuntimeKeyboardEvent, char_value) == 96);
        assert!(std::mem::offset_of!(RuntimeKeyboardEvent, locale) == 128);
        assert!(std::mem::size_of::<RuntimeKeyboardEvent>() == 160);
    };

    struct WebConsoleLogger;

    static WEB_CONSOLE_LOGGER: WebConsoleLogger = WebConsoleLogger;

    impl log::Log for WebConsoleLogger {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() <= log::Level::Info
        }

        fn log(&self, record: &log::Record<'_>) {
            if !self.enabled(record.metadata()) {
                return;
            }

            let message = format!("[{}] {}", record.level(), record.args());
            let sanitized: String = message.chars().filter(|character| *character != '\0').collect();
            if let Ok(message) = CString::new(sanitized) {
                unsafe {
                    emscripten_console_log(message.as_ptr());
                }
            }
        }

        fn flush(&self) {}
    }

    fn initialize_browser_logging() {
        if log::set_logger(&WEB_CONSOLE_LOGGER).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
        log::info!("[Runtime] Browser console logging initialized (INFO/WARN/ERROR)");
    }
    const PROJECT_PATH: &str = "/projects/voodoo-runtime-project.json";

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
        std::fs::read(std::path::Path::new("/assets").join(&relative))
            .map_err(|error| format!("Could not read asset '{relative}': {error}"))
    }

    fn load_runtime_geometry_asset(reference: &SavedGeometryRef) -> Result<GeometryBucket, String> {
        let bytes = read_runtime_asset_bytes(&reference.asset)?;
        let extension = std::path::Path::new(&reference.asset)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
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
        }
        .map_err(|error| format!("Could not decode geometry asset '{}': {error}", reference.asset))?;
        let mesh_index = reference.mesh_index.unwrap_or(0);
        imported
            .meshes
            .get(mesh_index)
            .map(|mesh| mesh.geometry.clone())
            .ok_or_else(|| {
                format!(
                    "Geometry asset '{}' has no mesh at index {}",
                    reference.asset, mesh_index
                )
            })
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
        video_materials: &mut Vec<(voodoo_core::MaterialId, voodoo_gltf::VideoMaterialAsset)>,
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
                Some(_) if video_settings.autoplay => {
                    let source_is_shared = video_materials.first()
                        .map(|(_, existing)| existing.source == video_settings.source)
                        .unwrap_or(true);
                    if source_is_shared {
                        renderer.set_material_video_enabled(rhi, material, true);
                        video_materials.push((material, video_settings));
                    } else {
                        log::warn!("[RuntimeVideo] A second distinct source was skipped; this first renderer version supports one shared live video feed.");
                    }
                }
                Some(_) | None => {}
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

    fn has_usable_convex_hull(points: &[[f32; 3]]) -> bool {
        if points.len() < 4 { return false; }
        let origin = Vec3::from_array(points[0]);
        let mut first_axis: Option<Vec3> = None;
        let mut normal = None;
        for point in points.iter().skip(1) {
            let axis = Vec3::from_array(*point) - origin;
            if axis.length_squared() > 1.0e-10 {
                if let Some(existing) = first_axis {
                    let cross = existing.cross(axis);
                    if cross.length_squared() > 1.0e-10 { normal = Some(cross); break; }
                } else { first_axis = Some(axis); }
            }
        }
        let Some(normal) = normal else { return false; };
        points.iter().skip(1).any(|point| normal.dot(Vec3::from_array(*point) - origin).abs() > 1.0e-6)
    }
    fn load_project(
        rhi: &mut dyn RhiDevice,
        renderer: &mut VoodooRenderer,
    ) -> Result<(Scene, u8, CompiledProgram, HashMap<EntityId, CompiledProgram>, PhysicsWorld, SoftBodyRuntimeSystem, OrbitCameraController, Vec<RuntimeAnimation>, Vec<SavedCinematicPath>, Vec<(u32, u32, f32)>, Vec<(EntityId, String, serde_json::Value)>, Vec<(voodoo_core::MaterialId, voodoo_gltf::VideoMaterialAsset)>), String> {
        let json = std::fs::read_to_string(PROJECT_PATH)
            .map_err(|error| format!("Could not read packaged project {PROJECT_PATH}: {error}"))?;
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

        // Keep legacy inline geometry indexed while resolving newer asset-backed slots.
        let mut buckets: HashMap<usize, GeometryBucket> = doc
            .mesh_geometries
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, geometry)| (index, geometry.into_bucket()))
            .collect();
        let mut asset_geometry_indices = HashSet::new();
        let mut uploaded_meshes = HashMap::new();
        let mut material_textures = HashMap::new();
        let mut video_materials = Vec::new();
        let mut entities_by_name = HashMap::new();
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
                match compile_visual_script_with_variables(&sub_script.graph, &doc.script_variables)
                    .or_else(|_| compile_visual_script(&sub_script.graph))
                {
                    Ok(program) => { entity_sub_scripts.insert(entity, program); }
                    Err(error) => log::warn!(
                        "[RuntimeScript] Could not compile sub-script '{}' for '{}': {error}",
                        sub_script.name,
                        saved.name
                    ),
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
                    &mut video_materials,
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
                        &mut video_materials,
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
                log::warn!("[SoftBody] Could not restore '{}' in Web runtime: {error}", saved.name);
            }
        }

        // Restore editor-authored colliders using the shared saved-project schema.
        // Emscripten uses the deterministic fallback backend, never native Jolt.
        let mut physics = PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0));
        let mut registered_bodies = 0usize;
        let mut worker_bodies: Vec<(EntityId, String, serde_json::Value)> = Vec::new();
        for (saved, entity) in doc.entities.iter().zip(saved_entity_ids.iter().copied()) {
            let Some(saved_physics) = saved.physics.as_ref() else { continue };
            let Some(world_matrix) = scene.transforms.world(entity) else { continue };
            let (world_scale, world_rotation, world_translation) = world_matrix.to_scale_rotation_translation();
            let transform = Transform { translation: world_translation, rotation: world_rotation, scale: world_scale };
            let referenced_geometry = saved.mesh_slots.iter().find_map(|slot| buckets.get(&slot.geometry_index)).cloned().or_else(|| {
                saved_physics.mesh_asset.as_ref().and_then(|reference| match load_runtime_geometry_asset(reference) {
                    Ok(bucket) => Some(bucket),
                    Err(error) => { log::warn!("[RuntimePhysics] Entity '{}': {error}", saved.name); None }
                })
            });
            let shape = match saved_physics.shape_kind {
                0 => BodyShape::Box { half_extents: Vec3::from_array(saved_physics.half_extents) },
                1 => BodyShape::Sphere { radius: saved_physics.radius.max(0.01) },
                2 => BodyShape::Plane { half_extents: glam::Vec2::new(saved_physics.half_extents[0].max(0.01), saved_physics.half_extents[2].max(0.01)) },
                3 => {
                    let points = referenced_geometry.as_ref().map(|bucket| bucket.vertices.iter().map(|v| v.position).collect::<Vec<_>>()).unwrap_or_default();
                    if has_usable_convex_hull(&points) { BodyShape::ConvexHull { points, max_convex_radius: 0.05 } }
                    else { log::warn!("[RuntimePhysics] Convex collider on '{}' has no compatible parent mesh; using cube guard", saved.name); BodyShape::Box { half_extents: Vec3::splat(0.75) } }
                }
                4 => {
                    if let Some(bucket) = referenced_geometry.as_ref().filter(|bucket| bucket.vertices.len() >= 3 && bucket.lod_indices[0].len() >= 3 && bucket.lod_indices[0].iter().all(|i| (*i as usize) < bucket.vertices.len())) {
                        BodyShape::TriangleMesh { vertices: bucket.vertices.iter().map(|v| v.position).collect(), indices: bucket.lod_indices[0].clone() }
                    } else if !saved_physics.mesh_vertices.is_empty() && saved_physics.mesh_indices.len() >= 3 {
                        BodyShape::TriangleMesh { vertices: saved_physics.mesh_vertices.clone(), indices: saved_physics.mesh_indices.clone() }
                    } else { log::warn!("[RuntimePhysics] Mesh collider on '{}' has no compatible parent mesh; using cube guard", saved.name); BodyShape::Box { half_extents: Vec3::splat(0.75) } }
                }
                kind => { log::warn!("[RuntimePhysics] Unsupported saved collider shape {kind} on '{}'; using cube guard", saved.name); BodyShape::Box { half_extents: Vec3::splat(0.75) } }
            };
            let motion = match saved_physics.motion { 0 => MotionType::Static, 1 => MotionType::Kinematic, _ => MotionType::Dynamic };
            physics.add_body(entity, transform, BodyDesc { shape: shape.clone(), motion, mass: saved_physics.mass.max(0.001), restitution: saved_physics.restitution.clamp(0.0, 1.0) });
            #[cfg(feature = "web-physics-worker")]
            {
                let entity_key = format!("scene-entity-{}-{:?}", scene.transforms.slot_of(entity).unwrap_or(0), entity);
                let scaled_shape = voodoo_runtime::physics::scaled_body_shape(&shape, world_scale);
                let shape_payload = worker_shape_payload(&scaled_shape);
                let worker_motion = if matches!(shape, BodyShape::Plane { .. } | BodyShape::TriangleMesh { .. }) {
                    MotionType::Static
                } else { motion };
                let payload = serde_json::json!({
                    "entityKey": entity_key,
                    "shape": shape_payload,
                    "motionType": worker_motion as u8,
                    "mass": saved_physics.mass.max(0.001),
                    "transform": {
                        "position": world_translation.to_array(),
                        "rotation": world_rotation.to_array()
                    }
                });
                worker_bodies.push((entity, entity_key, payload));
            }
            registered_bodies += 1;
        }
        #[cfg(not(feature = "web-physics-worker"))]
        let capabilities = physics.capabilities();
        #[cfg(feature = "web-physics-worker")]
        log::info!("[RuntimePhysics] Standby backend: {}; registered {} saved bodies. Active simulation is delegated to the Jolt worker.", physics.backend_name(), registered_bodies);
        #[cfg(not(feature = "web-physics-worker"))]
        log::info!("[RuntimePhysics] Backend: {}; registered {} saved bodies; rigid_body_dynamics={}, collision_events={}, triangle_mesh_collision={}, convex_hull_collision={}", physics.backend_name(), registered_bodies, capabilities.rigid_body_dynamics, capabilities.collision_events, capabilities.triangle_mesh_collision, capabilities.convex_hull_collision);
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
        log::info!("[RuntimeNet] Restored {} entity replication configuration(s)", network_settings.len());
        Ok((scene, doc.camera_mode, script, entity_sub_scripts, physics, soft_bodies, orbit, runtime_animations, cinematic_paths, network_settings, worker_bodies, video_materials))
    }

    struct RuntimeScriptHost<'a> {
        scene: &'a mut Scene,
        physics: &'a mut PhysicsWorld,
        renderer: &'a mut VoodooRenderer,
        rhi: &'a mut dyn RhiDevice,
        net: &'a mut NetworkSession,
        animations: &'a mut Vec<RuntimeAnimation>,
        cinematic_paths: &'a [SavedCinematicPath],
        cinematic_playback: &'a mut RuntimeCinematicPlayback,
        active_script_entity: Option<EntityId>,
        worker_mode: bool,
        worker_body_keys: &'a HashMap<EntityId, String>,
        dt: f32,
    }

    impl RuntimeScriptHost<'_> {
        fn slot_entity(&self, slot: usize) -> Option<EntityId> {
            (slot < self.scene.transforms.len()).then(|| self.scene.transforms.entity_at_slot(slot))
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
                }
            }
        }

        fn translate_entity(&mut self, slot: usize, delta: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.translation += delta;
                    self.scene.transforms.set_local(entity, transform);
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
                    }
                }
            }
        }

        fn set_scale(&mut self, slot: usize, scale: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.scale = scale;
                    self.scene.transforms.set_local(entity, transform);
                }
            }
        }

        fn scale_entity(&mut self, slot: usize, factor: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.scale *= factor;
                    self.scene.transforms.set_local(entity, transform);
                }
            }
        }

        fn add_scale(&mut self, slot: usize, delta: Vec3) {
            if let Some(entity) = self.slot_entity(slot) {
                if let Some(mut transform) = self.scene.transforms.local(entity) {
                    transform.scale = (transform.scale + delta).max(Vec3::splat(0.01));
                    self.scene.transforms.set_local(entity, transform);
                }
            }
        }

        fn despawn_entity(&mut self, slot: usize) {
            if let Some(entity) = self.slot_entity(slot) {
                if self.worker_mode {
                    if let Some(entity_key) = self.worker_body_keys.get(&entity) {
                        #[cfg(feature = "web-physics-worker")]
                        physics_worker_enqueue("remove_body", &serde_json::json!({
                            "entityKey": entity_key
                        }));
                    }
                }
                self.physics.remove_entity(entity);
                self.animations.retain(|animation| !animation.references_entity(entity));
                self.scene.despawn_entity(entity);
            }
        }

        fn apply_impulse(&mut self, slot: usize, impulse: Vec3) {
            let Some(entity) = self.slot_entity(slot) else { return };
            if !self.physics.has_body(entity) {
                log::warn!("[VisualScript] Apply Impulse target has no registered physics body (slot={slot})");
                return;
            }
            // Keep the deterministic fallback warm for worker-failure recovery.
            self.physics.apply_impulse(entity, impulse);
            if self.worker_mode {
                if let Some(entity_key) = self.worker_body_keys.get(&entity) {
                    #[cfg(feature = "web-physics-worker")]
                    physics_worker_enqueue("apply_impulse", &serde_json::json!({
                        "entityKey": entity_key,
                        "impulse": impulse.to_array()
                    }));
                }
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


    #[cfg(feature = "web-physics-worker")]
    fn worker_shape_payload(shape: &BodyShape) -> serde_json::Value {
        match shape {
            BodyShape::Box { half_extents } => serde_json::json!({
                "type": "box", "halfExtents": half_extents.to_array()
            }),
            BodyShape::Sphere { radius } => serde_json::json!({
                "type": "sphere", "radius": radius
            }),
            BodyShape::ConvexHull { points, max_convex_radius } => serde_json::json!({
                "type": "convex_hull", "points": points, "maxConvexRadius": max_convex_radius
            }),
            BodyShape::TriangleMesh { vertices, indices } => serde_json::json!({
                "type": "triangle_mesh", "vertices": vertices, "indices": indices
            }),
            BodyShape::Plane { half_extents } => {
                let hx = half_extents.x;
                let hz = half_extents.y;
                serde_json::json!({
                    "type": "triangle_mesh",
                    "vertices": [[-hx,0.0,-hz],[hx,0.0,-hz],[hx,0.0,hz],[-hx,0.0,hz]],
                    "indices": [0,2,1,0,3,2]
                })
            }
        }
    }

    #[cfg(feature = "web-physics-worker")]
    fn physics_worker_eval(script: &str) {
        let Ok(script) = CString::new(script) else {
            log::error!("Physics worker bridge call contained an invalid NUL byte");
            return;
        };
        unsafe { emscripten_run_script(script.as_ptr()); }
    }

    #[cfg(feature = "web-physics-worker")]
    fn physics_worker_start() {
        physics_worker_eval(
            "globalThis.VoodooPhysicsWorkerBridgePromise?.then(bridge => bridge.start({workerUrl:'./physics-worker/worker.mjs',gravity:[0,-9.81,0]})).catch(error => console.error('Physics worker failed:', error));"
        );
    }

    #[cfg(feature = "web-physics-worker")]
    fn physics_worker_enqueue(command: &str, payload: &serde_json::Value) {
        let command = match serde_json::to_string(command) {
            Ok(value) => value,
            Err(error) => { log::error!("Physics worker command encoding failed: {error}"); return; }
        };
        let payload = match serde_json::to_string(payload) {
            Ok(value) => value,
            Err(error) => { log::error!("Physics worker payload encoding failed: {error}"); return; }
        };
        physics_worker_eval(&format!(
            "globalThis.VoodooPhysicsWorkerBridgePromise?.then(bridge => bridge.enqueue({command},{payload})).catch(error => console.error('Physics worker failed:', error));"
        ));
    }

    #[cfg(feature = "web-physics-worker")]
    fn physics_worker_enqueue_frame(commands: &[serde_json::Value], elapsed_seconds: f32) {
        let commands = match serde_json::to_string(commands) {
            Ok(value) => value,
            Err(error) => { log::error!("Physics worker frame encoding failed: {error}"); return; }
        };
        physics_worker_eval(&format!(
            "globalThis.VoodooPhysicsWorkerBridgePromise?.then(bridge => bridge.enqueueFrame({commands},{elapsed_seconds})).catch(error => console.error('Physics worker failed:', error));"
        ));
    }

    #[cfg(feature = "web-physics-worker")]
    fn physics_worker_poll() -> Option<serde_json::Value> {
        let script = CString::new(
            "(()=>{const bridge=globalThis.VoodooPhysicsWorkerBridge;if(!bridge)return JSON.stringify({state:globalThis.VoodooPhysicsWorkerBridgeLoadError?'failed':'loading',error:globalThis.VoodooPhysicsWorkerBridgeLoadError||''});const value=bridge.takeState();if(value.snapshot){globalThis.__voodooWorkerRuntimeSnapshotCount=(globalThis.__voodooWorkerRuntimeSnapshotCount||0)+1;if(value.snapshot.collisions?.length)globalThis.__voodooWorkerRuntimeCollisionSnapshotCount=(globalThis.__voodooWorkerRuntimeCollisionSnapshotCount||0)+value.snapshot.collisions.length;}if(value.character)globalThis.__voodooWorkerRuntimeCharacterSnapshotCount=(globalThis.__voodooWorkerRuntimeCharacterSnapshotCount||0)+1;return JSON.stringify(value);})()"
        ).ok()?;
        let pointer = unsafe { emscripten_run_script_string(script.as_ptr()) };
        if pointer.is_null() { return None; }
        let text = unsafe { CStr::from_ptr(pointer) }.to_string_lossy();
        serde_json::from_str(&text).ok()
    }

    extern "C" fn runtime_mouse_move(
        _: c_int,
        event: *const RuntimeMouseEvent,
        arg: *mut c_void,
    ) -> c_int {
        let state = unsafe { state_from_arg(arg) };
        let event = unsafe { &*event };
        let x = event.client_x as f32;
        let y = event.client_y as f32;
        state.look_dragging = event.buttons & 0x03 != 0;
        let look_active = state.camera_mode == 1 || state.look_dragging;
        if look_active {
            // With the ABI verified above, movementX/Y can be read safely.
            // Prefer relative deltas (including pointer-lock motion); when a
            // browser reports zero deltas, use ordinary client-coordinate
            // movement so pointer capture still supports drag-look.
            let client_dx = if state.cursor_initialized { x - state.cursor_x } else { 0.0 };
            let client_dy = if state.cursor_initialized { y - state.cursor_y } else { 0.0 };
            let (dx, dy) = if event.movement_x != 0 || event.movement_y != 0 {
                (event.movement_x as f32, event.movement_y as f32)
            } else {
                (client_dx, client_dy)
            };
            if state.camera_mode == 0 {
                state.orbit.rotate(dx, dy);
                state.scene.camera.position = state.orbit.position();
                state.scene.camera.forward = state.orbit.forward();
            } else {
                state.camera_yaw -= dx * 0.005;
                state.camera_pitch = (state.camera_pitch - dy * 0.005).clamp(-1.52, 1.52);
                state.scene.camera.forward = Vec3::new(
                    state.camera_pitch.cos() * state.camera_yaw.sin(),
                    state.camera_pitch.sin(),
                    state.camera_pitch.cos() * state.camera_yaw.cos(),
                ).normalize_or_zero();
            }
        }
        state.cursor_x = x;
        state.cursor_y = y;
        state.cursor_initialized = true;
        0
    }

    extern "C" fn runtime_mouse_button(
        _: c_int,
        event: *const RuntimeMouseEvent,
        arg: *mut c_void,
    ) -> c_int {
        let state = unsafe { state_from_arg(arg) };
        let event = unsafe { &*event };
        state.look_dragging = (event.buttons & 0b011) != 0;
        state.cursor_x = event.client_x as f32;
        state.cursor_y = event.client_y as f32;
        state.cursor_initialized = true;
        0
    }

    extern "C" fn runtime_wheel(
        _: c_int,
        event: *const RuntimeWheelEvent,
        arg: *mut c_void,
    ) -> c_int {
        let state = unsafe { state_from_arg(arg) };
        if state.camera_mode == 1 {
            return 0;
        }
        let event = unsafe { &*event };
        if state.camera_mode == 0 {
            state.orbit.zoom(-(event.delta_y as f32) * 0.01);
            state.scene.camera.position = state.orbit.position();
            state.scene.camera.forward = state.orbit.forward();
        } else {
            let forward = state.scene.camera.forward.normalize_or_zero();
            state.scene.camera.position += forward * (-(event.delta_y as f32) * 0.01).clamp(-2.0, 2.0);
        }
        0
    }

    fn update_runtime_key(
        state: &mut RuntimeState,
        event: *const RuntimeKeyboardEvent,
        pressed: bool,
    ) -> c_int {
        let event = unsafe { &*event };
        let code = unsafe { CStr::from_ptr(event.code.as_ptr()) }.to_string_lossy();
        let index = match code.as_ref() {
            "KeyW" | "ArrowUp" => Some(0),
            "KeyS" | "ArrowDown" => Some(1),
            "KeyA" | "ArrowLeft" => Some(2),
            "KeyD" | "ArrowRight" => Some(3),
            "KeyQ" => Some(4),
            "KeyE" => Some(5),
            "ShiftLeft" | "ShiftRight" => Some(6),
            "Space" => Some(7),
            _ => None,
        };
        if let Some(index) = index {
            state.keys[index] = pressed;
            1
        } else {
            0
        }
    }

    extern "C" fn runtime_key_down(
        _: c_int,
        event: *const RuntimeKeyboardEvent,
        arg: *mut c_void,
    ) -> c_int {
        let state = unsafe { state_from_arg(arg) };
        update_runtime_key(state, event, true)
    }

    extern "C" fn runtime_key_up(
        _: c_int,
        event: *const RuntimeKeyboardEvent,
        arg: *mut c_void,
    ) -> c_int {
        let state = unsafe { state_from_arg(arg) };
        update_runtime_key(state, event, false)
    }

    fn register_runtime_input(state_ptr: *mut c_void) {
        let canvas = std::ffi::CString::new("#canvas").unwrap();
        unsafe {
            let results = [
                emscripten_set_mousemove_callback_on_thread(
                    canvas.as_ptr(),
                    state_ptr,
                    1,
                    runtime_mouse_move,
                    std::ptr::null_mut(),
                ),
                emscripten_set_mousedown_callback_on_thread(
                    canvas.as_ptr(),
                    state_ptr,
                    1,
                    runtime_mouse_button,
                    std::ptr::null_mut(),
                ),
                emscripten_set_mouseup_callback_on_thread(
                    canvas.as_ptr(),
                    state_ptr,
                    1,
                    runtime_mouse_button,
                    std::ptr::null_mut(),
                ),
                emscripten_set_wheel_callback_on_thread(
                    canvas.as_ptr(),
                    state_ptr,
                    1,
                    runtime_wheel,
                    std::ptr::null_mut(),
                ),
                emscripten_set_keydown_callback_on_thread(
                    canvas.as_ptr(),
                    state_ptr,
                    1,
                    runtime_key_down,
                    std::ptr::null_mut(),
                ),
                emscripten_set_keyup_callback_on_thread(
                    canvas.as_ptr(),
                    state_ptr,
                    1,
                    runtime_key_up,
                    std::ptr::null_mut(),
                ),
            ];
            for (event, result) in [
                "canvas mousemove",
                "canvas mousedown",
                "canvas mouseup",
                "canvas wheel",
                "canvas keydown",
                "canvas keyup",
            ]
            .into_iter()
            .zip(results)
            {
                if result != 0 {
                    let message = CString::new(format!(
                        "Runtime event callback {event} callback registration failed: {result}"
                    ))
                    .expect("registration diagnostic contains no NUL bytes");
                    emscripten_console_log(message.as_ptr());
                }
            }
        }
    }

    struct RuntimeState {
        rhi: EmdawnRhiDevice,
        renderer: VoodooRenderer,
        scene: Scene,
        net: NetworkSession,
        net_entities_scratch: Vec<EntityId>,
        remote_motion_types: HashMap<EntityId, MotionType>,
        physics: PhysicsWorld,
        worker_mode: bool,
        worker_body_keys: HashMap<EntityId, String>,
        #[cfg(feature = "web-physics-worker")]
        worker_body_order: Vec<EntityId>,
        #[cfg(feature = "web-physics-worker")]
        worker_entity_keys: HashMap<String, EntityId>,
        physics_collisions: Vec<CollisionEvent>,
        collision_entities_scratch: Vec<EntityId>,
        soft_bodies: SoftBodyRuntimeSystem,
        animations: Vec<RuntimeAnimation>,
        cinematic_paths: Vec<SavedCinematicPath>,
        cinematic_playback: RuntimeCinematicPlayback,
        orbit: OrbitCameraController,
        last_ms: f64,
        width: u32,
        height: u32,
        camera_yaw: f32,
        camera_pitch: f32,
        cursor_x: f32,
        cursor_y: f32,
        cursor_initialized: bool,
        look_dragging: bool,
        keys: [bool; 8],
        camera_mode: u8,
        script: CompiledProgram,
        script_vm: ScriptVm,
        script_started: bool,
        entity_sub_scripts: HashMap<EntityId, CompiledProgram>,
        entity_sub_script_vms: HashMap<EntityId, ScriptVm>,
        sub_scripts_dispatched_loaded: HashSet<EntityId>,
        active_sub_script_ids: Vec<EntityId>,
        fps_feet: Vec3,
        fps_velocity: Vec3,
        fps_grounded: bool,
        fps_character_controller: bool,
        fps_bob_phase: f32,
        video_source_id: Option<String>,
        video_frame_header: [u32; 5],
        video_frame_pixels: Vec<u8>,
        video_sequence: u64,
    }

    /// # Safety
    /// arg must be the live pointer created by Box::into_raw in run().
    /// Emscripten serializes this callback on the browser main thread.
    unsafe fn state_from_arg<'a>(arg: *mut c_void) -> &'a mut RuntimeState {
        unsafe { &mut *(arg as *mut RuntimeState) }
    }

    fn start_video_materials(
        materials: &[(voodoo_core::MaterialId, voodoo_gltf::VideoMaterialAsset)],
    ) -> Option<String> {
        let mut selected: Option<&voodoo_gltf::VideoMaterialAsset> = None;
        for (_, settings) in materials {
            if !settings.autoplay { continue; }
            let Some(source) = settings.source.as_ref() else { continue; };
            if let Some(first) = selected.and_then(|settings| settings.source.as_ref()) {
                if first != source {
                    log::warn!("[RuntimeVideo] This renderer currently shares one live video feed; additional distinct sources are deferred.");
                }
            } else {
                selected = Some(settings);
            }
        }
        let settings = selected?;
        let source_id = "runtime-video-0";
        let id_json = serde_json::to_string(source_id).ok()?;
        let options = serde_json::json!({
            "loop": settings.looping,
            "muted": settings.muted,
        });
        let options_json = serde_json::to_string(&options).ok()?;
        let mut file_payload: Option<Vec<u8>> = None;
        let script = match settings.source.as_ref()? {
            voodoo_gltf::VideoMaterialSource::File { asset } => {
                let bytes = match read_runtime_asset_bytes(asset) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        log::warn!("[RuntimeVideo] {error}");
                        return None;
                    }
                };
                let bytes_ptr = bytes.as_ptr() as usize;
                let byte_length = bytes.len();
                let asset_json = serde_json::to_string(asset).ok()?;
                file_payload = Some(bytes);
                format!("window.VoodooVideoBridge.startFileFromWasm({id_json}, {bytes_ptr}, {byte_length}, {asset_json}, {options_json}).catch(e => console.warn('Video source failed:', e));")
            }
            voodoo_gltf::VideoMaterialSource::Webcam { device_id } => {
                let constraints = device_id.as_ref().map(|device_id| {
                    serde_json::json!({ "deviceId": { "exact": device_id } })
                }).unwrap_or_else(|| serde_json::json!({}));
                let constraints_json = serde_json::to_string(&constraints).ok()?;
                format!("window.VoodooVideoBridge.queueWebcam({id_json}, {constraints_json}, {options_json});")
            }
            voodoo_gltf::VideoMaterialSource::CameraRenderTarget { .. } => {
                log::warn!("[RuntimeVideo] Camera render-target sources are renderer-bound and do not start a browser media stream.");
                return None;
            }
        };
        if let Ok(script) = CString::new(script) {
            unsafe { emscripten_run_script(script.as_ptr()); }
            drop(file_payload);
            Some(source_id.to_string())
        } else {
            None
        }
    }

    fn copy_video_frame_to_wasm(state: &mut RuntimeState, source_id: &str) {
        let header_ptr = state.video_frame_header.as_mut_ptr() as usize;
        let pixels_ptr = state.video_frame_pixels.as_mut_ptr() as usize;
        let capacity = state.video_frame_pixels.len();
        state.video_frame_header = [0; 5];
        let id_json = match serde_json::to_string(source_id) {
            Ok(value) => value,
            Err(_) => return,
        };
        let script = format!(
            "window.VoodooVideoBridge.copyFrameToWasm({id_json}, {header_ptr}, {pixels_ptr}, {capacity});"
        );
        let Ok(script) = CString::new(script) else { return; };
        unsafe { emscripten_run_script(script.as_ptr()); }
    }

    fn poll_video_frame(state: &mut RuntimeState) {
        let Some(source_id) = state.video_source_id.clone() else { return; };
        let mut required = 0usize;
        for _ in 0..3 {
            copy_video_frame_to_wasm(state, &source_id);
            required = state.video_frame_header[4] as usize;
            if required == 0 {
                return;
            }
            if required <= state.video_frame_pixels.len() {
                break;
            }
            state.video_frame_pixels.resize(required, 0);
        }
        copy_video_frame_to_wasm(state, &source_id);
        let required = state.video_frame_header[4] as usize;
        if required == 0 || required > state.video_frame_pixels.len() {
            return;
        }
        let width = state.video_frame_header[0];
        let height = state.video_frame_header[1];
        let sequence = ((state.video_frame_header[3] as u64) << 32)
            | state.video_frame_header[2] as u64;
        let byte_len = width as usize * height as usize * 4;
        if width == 0 || height == 0 || byte_len > state.video_frame_pixels.len()
            || sequence <= state.video_sequence
        {
            return;
        }
        let pixels = &state.video_frame_pixels[..byte_len];
        if state.renderer.upload_video_frame(&mut state.rhi, width, height, sequence, pixels) {
            state.video_sequence = sequence;
        }
    }

    extern "C" fn frame(arg: *mut c_void) {
        let state = unsafe { state_from_arg(arg) };
        let now = unsafe { emscripten_get_now() };
        let dt = (((now - state.last_ms) * 0.001) as f32).clamp(0.001, 0.1);
        state.last_ms = now;

        let (width, height) = state.rhi.surface_size();
        if width == 0 || height == 0 {
            return;
        }
        if width != state.width || height != state.height {
            state.width = width;
            state.height = height;
            state.renderer.resize(&mut state.rhi, width, height);
        }

        state.scene.time_sec += dt;
        state.scene.camera.aspect = width as f32 / height as f32;
        poll_video_frame(state);

        let mut incoming_net = Vec::new();
        let mut has_net_events = false;
        for event in state.net.poll_events() {
            match event {
                NetworkEvent::Connected { peer_id } => {
                    has_net_events = true;
                    log::info!("[RuntimeNet] Connected and joined room '{}'; local_peer_id={peer_id}", state.net.room());
                }
                NetworkEvent::PeerJoined { peer_id } => {
                    has_net_events = true;
                    log::info!("[RuntimeNet] Peer joined '{}'; sending current authoritative scene snapshot", peer_id);
                    state.net.force_emit_owned_snapshots();
                }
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
                    if !peer_id.is_empty() && state.net.entity_owner(slot) != Some(peer_id.as_str()) {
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
                    has_net_events = true;
                }
                NetworkEvent::ObjectOwner { entity_slot, peer_id } => {
                    has_net_events = true;
                    let slot = entity_slot as usize;
                    if slot < state.scene.transforms.len() {
                        let entity = state.scene.transforms.entity_at_slot(slot);
                        if state.net.local_peer_id() == Some(peer_id.as_str()) {
                            if let Some(motion) = state.remote_motion_types.remove(&entity) {
                                state.physics.set_motion_type(entity, motion);
                                #[cfg(feature = "web-physics-worker")]
                                if state.worker_mode {
                                    if let Some(key) = state.worker_body_keys.get(&entity) {
                                        physics_worker_enqueue("set_motion_type", &serde_json::json!({"entityKey": key, "motionType": motion as u8}));
                                    }
                                }
                            }
                        } else if !state.remote_motion_types.contains_key(&entity) {
                            if let Some(motion) = state.physics.motion_type(entity) {
                                state.remote_motion_types.insert(entity, motion);
                                if motion == MotionType::Dynamic {
                                    state.physics.switch_to_kinematic(entity);
                                    #[cfg(feature = "web-physics-worker")]
                                    if state.worker_mode {
                                        if let Some(key) = state.worker_body_keys.get(&entity) {
                                            physics_worker_enqueue("set_motion_type", &serde_json::json!({"entityKey": key, "motionType": MotionType::Kinematic as u8}));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    log::info!("[RuntimeNet] Ownership assigned: entity_slot={entity_slot}, owner={peer_id}");
                }
                NetworkEvent::ObjectOwnerReleased { entity_slot, peer_id } => {
                    has_net_events = true;
                    let slot = entity_slot as usize;
                    if slot < state.scene.transforms.len() {
                        let entity = state.scene.transforms.entity_at_slot(slot);
                        if let Some(motion) = state.remote_motion_types.remove(&entity) {
                            state.physics.set_motion_type(entity, motion);
                            #[cfg(feature = "web-physics-worker")]
                            if state.worker_mode {
                                if let Some(key) = state.worker_body_keys.get(&entity) {
                                    physics_worker_enqueue("set_motion_type", &serde_json::json!({"entityKey": key, "motionType": motion as u8}));
                                }
                            }
                        }
                    }
                    log::info!("[RuntimeNet] Ownership released: entity_slot={entity_slot}, previous_owner={peer_id}");
                }
                NetworkEvent::EntitySpawned { request_id, network_entity_id, owner_peer_id, prefab_key, .. } => {
                    has_net_events = true;
                    log::warn!("[RuntimeNet] Spawn event received but prefab instantiation is not implemented yet: network_entity_id={network_entity_id}, owner={owner_peer_id}, prefab={prefab_key}, request_id={request_id}");
                }
                NetworkEvent::EntityDespawned { network_entity_id, owner_peer_id } => {
                    has_net_events = true;
                    log::warn!("[RuntimeNet] Despawn event received but network-ID scene cleanup is not implemented yet: network_entity_id={network_entity_id}, owner={owner_peer_id}");
                }
                NetworkEvent::SpawnRejected { request_id, reason } => {
                    has_net_events = true;
                    log::warn!("[RuntimeNet] Spawn rejected: request_id={request_id}, reason={reason}");
                }
            }
        }
        state.physics_collisions.clear();
        if state.worker_mode {
            #[cfg(feature = "web-physics-worker")]
            if let Some(worker_state) = physics_worker_poll() {
                if worker_state.get("state").and_then(serde_json::Value::as_str) == Some("failed") {
                    let error = worker_state.get("error").and_then(serde_json::Value::as_str).unwrap_or("unknown worker startup/runtime error");
                    log::error!("Physics worker failed; switching to deterministic main-thread fallback: {error}");
                    physics_worker_eval("if (globalThis.document) { const status = document.getElementById('runtime-status'); if (status) status.textContent = 'VOODOO RUST RUNTIME · PHYSICS WORKER FAILED — USING FALLBACK'; }");
                    state.worker_mode = false;
                } else {
                    if let Some(snapshot) = worker_state.get("snapshot").filter(|value| value.is_object()) {
                        if let Some(transforms) = snapshot.get("transforms").and_then(serde_json::Value::as_array) {
                            for item in transforms {
                                let Some(key) = item.get("entityKey").and_then(serde_json::Value::as_str) else { continue };
                                let Some(&entity) = state.worker_entity_keys.get(key) else { continue };
                                if state.physics.motion_type(entity) != Some(MotionType::Dynamic) { continue; }
                                let position = item.get("position").cloned().and_then(|value| serde_json::from_value::<[f32; 3]>(value).ok());
                                let rotation = item.get("rotation").cloned().and_then(|value| serde_json::from_value::<[f32; 4]>(value).ok());
                                if let (Some(position), Some(rotation), Some(mut transform)) =
                                    (position, rotation, state.scene.transforms.local(entity)) {
                                    transform.translation = Vec3::from_array(position);
                                    transform.rotation = Quat::from_array(rotation).normalize();
                                    state.scene.transforms.set_local(entity, transform);
                                    // Keep the deterministic fallback at the latest worker pose so
                                    // a worker crash does not reset bodies to their spawn positions.
                                    state.physics.teleport_body(entity, transform.translation, transform.rotation);
                                }
                            }
                        }
                        if let Some(contacts) = snapshot.get("characterContacts").and_then(serde_json::Value::as_array) {
                            for contact in contacts {
                                let Some(key) = contact.as_str() else { continue };
                                let Some(&entity) = state.worker_entity_keys.get(key) else { continue };
                                if !matches!(state.remote_motion_types.get(&entity), Some(MotionType::Dynamic)) {
                                    continue;
                                }
                                for slot in 0..state.scene.transforms.len() {
                                    if state.scene.transforms.entity_at_slot(slot) == entity
                                        && !state.net.owns_entity(slot as u32)
                                    {
                                                            state.net.request_ownership_transfer(slot as u32);
                                        break;
                                    }
                                }
                            }
                        }
                        if let Some(collisions) = snapshot.get("collisions").and_then(serde_json::Value::as_array) {
                            for item in collisions {
                                let Some(a) = item.get("entityA").and_then(serde_json::Value::as_str).and_then(|key| state.worker_entity_keys.get(key)).copied() else { continue };
                                let Some(b) = item.get("entityB").and_then(serde_json::Value::as_str).and_then(|key| state.worker_entity_keys.get(key)).copied() else { continue };
                                if state.scene.transforms.local(a).is_none() || state.scene.transforms.local(b).is_none() {
                                    continue;
                                }
                                let impulse = item.get("impulse").and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32;
                                state.physics_collisions.push(CollisionEvent { entity_a: a, entity_b: b, impulse });
                            }
                        }
                    }
                    if let Some(character) = worker_state.get("character") {
                        if let (Some(position), Some(velocity), Some(grounded)) = (
                            character.get("position").cloned().and_then(|value| serde_json::from_value::<[f32; 3]>(value).ok()),
                            character.get("velocity").cloned().and_then(|value| serde_json::from_value::<[f32; 3]>(value).ok()),
                            character.get("grounded").and_then(serde_json::Value::as_bool),
                        ) {
                            state.fps_feet = Vec3::from_array(position);
                            state.fps_velocity = Vec3::from_array(velocity);
                            state.fps_grounded = grounded;
                                    // Keep the standby character near the active worker controller.
                            state.physics.teleport_character(state.fps_feet);
                        }
                    }
                }
            }
        }
        if !state.worker_mode {
            state.physics.step_and_sync_into(dt, &mut state.scene.transforms, &mut state.physics_collisions);
        }
        state.scene.transforms.propagate();
        let has_collisions = !state.physics_collisions.is_empty();
        #[cfg(feature = "web-physics-worker")]
        if state.worker_mode {
            for packet in &incoming_net {
                if let ReplicationPacket::ApplyImpulseRpc { entity_slot, impulse } = packet {
                    let slot = *entity_slot as usize;
                    if slot < state.scene.transforms.len() {
                        let entity = state.scene.transforms.entity_at_slot(slot);
                        if let Some(key) = state.worker_body_keys.get(&entity) {
                            physics_worker_enqueue("apply_impulse", &serde_json::json!({
                                "entityKey": key, "impulse": impulse
                            }));
                        }
                    }
                }
            }
        }
        {
            let (scene, physics, renderer, rhi) = (&mut state.scene, &mut state.physics, &mut state.renderer, &mut state.rhi);
            voodoo_runtime::apply_replication_packets(scene, physics, &incoming_net, |material_id, base_color, metallic, roughness, emissive| {
                renderer.update_material(rhi, material_id, base_color, metallic, roughness, emissive);
            });
        }
        state.collision_entities_scratch.clear();
        for collision in &state.physics_collisions { state.collision_entities_scratch.push(collision.entity_a); state.collision_entities_scratch.push(collision.entity_b); }
        state.collision_entities_scratch.sort_unstable();
        state.collision_entities_scratch.dedup();
        {
            let mut host = RuntimeScriptHost {
                scene: &mut state.scene,
                physics: &mut state.physics,
                renderer: &mut state.renderer,
                rhi: &mut state.rhi,
                net: &mut state.net,
                animations: &mut state.animations,
                cinematic_paths: &state.cinematic_paths,
                cinematic_playback: &mut state.cinematic_playback,
                active_script_entity: None,
                worker_mode: state.worker_mode,
                worker_body_keys: &state.worker_body_keys,
                dt,
            };
            execute_main_script_frame(
                &mut state.script_vm,
                &state.script,
                &mut state.script_started,
                has_collisions,
                has_net_events,
                &mut host,
            );
        }
        #[cfg(feature = "web-physics-worker")]
        if state.worker_mode && has_collisions {
            let count = state.physics_collisions.len();
            physics_worker_eval(&format!(
                "globalThis.__voodooWorkerRuntimeCollisionDispatchCount=(globalThis.__voodooWorkerRuntimeCollisionDispatchCount||0)+{count};"
            ));
        }

        state.net_entities_scratch.clear();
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
            if slot < state.scene.transforms.len() {
                state.net_entities_scratch.push(state.scene.transforms.entity_at_slot(slot));
            }
        }
        state.net_entities_scratch.sort_unstable();
        state.net_entities_scratch.dedup();

        state.active_sub_script_ids.clear();
        for &entity in state.entity_sub_scripts.keys() {
            if state.scene.entities.contains_key(entity) {
                state.active_sub_script_ids.push(entity);
            }
        }
        {
            let mut host = RuntimeScriptHost {
                scene: &mut state.scene,
                physics: &mut state.physics,
                renderer: &mut state.renderer,
                rhi: &mut state.rhi,
                net: &mut state.net,
                animations: &mut state.animations,
                cinematic_paths: &state.cinematic_paths,
                cinematic_playback: &mut state.cinematic_playback,
                active_script_entity: None,
                worker_mode: state.worker_mode,
                worker_body_keys: &state.worker_body_keys,
                dt,
            };
            execute_sub_script_frame(
                &state.entity_sub_scripts,
                &mut state.entity_sub_script_vms,
                &mut state.sub_scripts_dispatched_loaded,
                &state.active_sub_script_ids,
                &state.collision_entities_scratch,
                &state.net_entities_scratch,
                &mut host,
            );
        }



        for (slot_u32, _) in state.net.tracked_slots() {
            if !state.net.owns_entity(slot_u32) { continue; }
            let slot = slot_u32 as usize;
            if slot >= state.scene.transforms.len() { continue; }
            let entity = state.scene.transforms.entity_at_slot(slot);
            let Some(transform) = state.scene.transforms.local(entity) else { continue; };
            let instance = state.scene.instances.iter().find(|instance| instance.entity == entity);
            let anim = instance.map(|i| (i.vertex_anim.mode as u32, i.vertex_anim.speed, i.vertex_anim.amplitude, i.vertex_anim.frequency, i.vertex_anim.morph_weight));
            let sprite = instance.map(|i| (i.sprite.enabled, i.sprite.start_frame, i.sprite.frame_count, i.sprite.fps, i.sprite.flip_x));
            let material = instance.and_then(|i| state.renderer.material_snapshot(i.material));
            state.net.emit_tracked_deltas(slot_u32, dt, transform.translation.to_array(), transform.rotation.to_array(), transform.scale.to_array(), anim, sprite, material);
        }

        let animation_time = state.scene.time_sec;
        for animation in &mut state.animations {
            animation.update(animation_time, &mut state.scene.transforms);
        }
        state.scene.transforms.propagate();
        state.soft_bodies.step(dt, &state.scene, &mut state.renderer, &mut state.rhi);

        let forward = state.scene.camera.forward.normalize_or_zero();
        if state.camera_mode == 1 {
            let yaw_forward =
                Vec3::new(state.camera_yaw.sin(), 0.0, state.camera_yaw.cos()).normalize_or_zero();
            let right = yaw_forward.cross(Vec3::Y).normalize_or_zero();
            let move_x = (state.keys[3] as i8 - state.keys[2] as i8) as f32;
            let move_z = (state.keys[0] as i8 - state.keys[1] as i8) as f32;
            let wish_dir = (yaw_forward * move_z + right * move_x).normalize_or_zero();
            let speed = 6.2 * if state.keys[6] { 1.65 } else { 1.0 };
            let target_velocity = wish_dir * speed;
            let acceleration = if state.fps_grounded { 18.0 } else { 5.5 };
            let blend = (acceleration * dt).clamp(0.0, 1.0);
            state.fps_velocity.x += (target_velocity.x - state.fps_velocity.x) * blend;
            state.fps_velocity.z += (target_velocity.z - state.fps_velocity.z) * blend;

            if state.fps_character_controller {
                if state.fps_grounded {
                    if state.fps_velocity.y < 0.0 {
                        state.fps_velocity.y = 0.0;
                    }
                    if state.keys[7] {
                        state.fps_velocity.y = 8.0;
                        state.fps_grounded = false;
                    }
                } else {
                    state.fps_velocity.y -= 21.0 * dt;
                }
                if !state.worker_mode {
                    if let Some(character) = state.physics.move_character(state.fps_velocity, dt) {
                        state.fps_feet = character.position;
                        state.fps_velocity = character.velocity;
                        state.fps_grounded = character.grounded;
                    }
                }
            } else {
                if state.fps_grounded && state.keys[7] {
                    state.fps_velocity.y = 8.0;
                    state.fps_grounded = false;
                }
                state.fps_velocity.y -= 21.0 * dt;
                state.fps_feet += state.fps_velocity * dt;
                if state.fps_feet.y <= 0.0 {
                    state.fps_feet.y = 0.0;
                    state.fps_velocity.y = 0.0;
                    state.fps_grounded = true;
                } else {
                    state.fps_grounded = false;
                }
            }

            let horizontal_speed = state.fps_velocity.x.hypot(state.fps_velocity.z);
            if state.fps_grounded && horizontal_speed > 0.4 {
                state.fps_bob_phase += dt * horizontal_speed * 2.1;
            } else {
                state.fps_bob_phase *= (1.0 - 10.0 * dt).max(0.0);
            }
            let bob = if state.fps_grounded {
                state.fps_bob_phase.sin() * 0.055
            } else {
                0.0
            };
            state.scene.camera.position = state.fps_feet + Vec3::Y * (1.72 + bob);
            state.scene.camera.forward = Vec3::new(
                state.camera_pitch.cos() * state.camera_yaw.sin(),
                state.camera_pitch.sin(),
                state.camera_pitch.cos() * state.camera_yaw.cos(),
            )
            .normalize_or_zero();
        } else if state.camera_mode == 0 {
            let speed = 6.0 * dt * if state.keys[6] { 1.65 } else { 1.0 };
            let horizontal = (state.keys[3] as i8 - state.keys[2] as i8) as f32 * speed;
            let forward = (state.keys[0] as i8 - state.keys[1] as i8) as f32 * speed;
            let vertical = (state.keys[5] as i8 - state.keys[4] as i8) as f32 * speed;
            state.orbit.pan(horizontal, vertical, forward);
            state.scene.camera.position = state.orbit.position();
            state.scene.camera.forward = state.orbit.forward();
        } else {
            let right = Vec3::new(forward.z, 0.0, -forward.x).normalize_or_zero();
            let speed = 6.0 * dt * if state.keys[6] { 1.65 } else { 1.0 };
            if state.keys[0] {
                state.scene.camera.position += forward * speed;
            }
            if state.keys[1] {
                state.scene.camera.position -= forward * speed;
            }
            if state.keys[2] {
                state.scene.camera.position -= right * speed;
            }
            if state.keys[3] {
                state.scene.camera.position += right * speed;
            }
            if state.keys[4] {
                state.scene.camera.position.y -= speed;
            }
            if state.keys[5] {
                state.scene.camera.position.y += speed;
            }
        }

        if let Some(pose) = state.cinematic_playback.update(&state.cinematic_paths, dt) {
            state.scene.camera.position = pose.position;
            state.scene.camera.forward = (pose.look_at - pose.position).normalize_or_zero();
            state.scene.camera.fov_y_rad = pose.fov_deg.to_radians();
        }
        #[cfg(feature = "web-physics-worker")]
        if state.worker_mode {
            // Rebuild worker colliders only when the scene/world scale changes.
            // The worker preserves dynamic linear/angular velocity across replacement.
            let scale_updates: Vec<(EntityId, String, Transform, BodyDesc, Vec3)> = state.worker_body_order.iter()
                .filter_map(|entity| {
                    let key = state.worker_body_keys.get(entity)?;
                    let world = state.scene.transforms.world(*entity)?;
                    let (scale, rotation, position) = world.to_scale_rotation_translation();
                    if state.physics.applied_scale(*entity) == Some(scale) {
                        return None;
                    }
                    let desc = state.physics.body_desc(*entity)?.clone();
                    let physics_scale = state.physics.physics_scale(*entity).unwrap_or(Vec3::ONE);
                    Some((
                        *entity,
                        key.clone(),
                        Transform { translation: position, rotation: rotation.normalize(), scale },
                        desc,
                        physics_scale,
                    ))
                })
                .collect();
            for (entity, key, transform, desc, physics_scale) in scale_updates {
                let scaled_shape = voodoo_runtime::physics::scaled_body_shape(
                    &desc.shape,
                    transform.scale * physics_scale,
                );
                let shape_payload = worker_shape_payload(&scaled_shape);
                let motion = if matches!(scaled_shape, BodyShape::Plane { .. } | BodyShape::TriangleMesh { .. }) {
                    MotionType::Static
                } else {
                    desc.motion
                };
                let payload = serde_json::json!({
                    "entityKey": key,
                    "shape": shape_payload,
                    "motionType": motion as u8,
                    "mass": desc.mass.max(0.001),
                    "transform": {
                        "position": transform.translation.to_array(),
                        "rotation": transform.rotation.to_array()
                    }
                });
                physics_worker_enqueue("replace_body", &payload);
                state.physics.sync_body_transform(entity, transform);
            }

            let mut commands = Vec::with_capacity(state.worker_body_keys.len() + 1);
            for entity in &state.worker_body_order {
                let Some(key) = state.worker_body_keys.get(entity) else { continue };
                if state.physics.motion_type(*entity) != Some(MotionType::Kinematic) { continue; }
                let Some(world) = state.scene.transforms.world(*entity) else { continue };
                let (_, rotation, position) = world.to_scale_rotation_translation();
                commands.push(serde_json::json!({
                    "command": "set_kinematic_target",
                    "payload": {
                        "entityKey": key,
                        "position": position.to_array(),
                        "rotation": rotation.normalize().to_array(),
                        "elapsedSeconds": dt
                    }
                }));
            }
            if state.fps_character_controller {
                    commands.push(serde_json::json!({
                    "command": "character_move",
                    "payload": {
                        "velocity": state.fps_velocity.to_array(),
                        "elapsedSeconds": dt
                    }
                }));
            }
            physics_worker_enqueue_frame(&commands, dt);
        }

        let surface_view = match state.rhi.acquire_surface_view() {
            Ok(view) => view,
            Err(error) => {
                log::warn!("Runtime surface acquisition failed: {error}");
                return;
            }
        };
        let mut encoder = state.rhi.create_command_encoder("Voodoo Runtime Frame");
        state
            .renderer
            .render_frame(&mut state.rhi, &state.scene, surface_view, encoder.as_mut());
        state.rhi.submit_and_present(encoder, surface_view);
    }

    pub fn run() {
        initialize_browser_logging();
        log::info!("[Runtime] Starting Web Runtime");
        let mut rhi =
            EmdawnRhiDevice::new("#canvas", 1280, 720).expect("initialize Voodoo Emscripten RHI");
        let (width, height) = rhi.surface_size();
        let mut renderer = VoodooRenderer::new(&mut rhi);
        let (scene, camera_mode, script, entity_sub_scripts, mut physics, soft_bodies, orbit, animations, cinematic_paths, network_settings, worker_bodies, video_materials) = match load_project(&mut rhi, &mut renderer) {
            Ok(project) => project,
            Err(error) => {
                panic!("Voodoo Runtime project startup failed: {error}");
            }
        };
        let video_source_id = start_video_materials(&video_materials);
        let forward = scene.camera.forward.normalize_or_zero();
        let fps_feet = scene.camera.position - Vec3::Y * 1.72;
        // Match the native runtime: FPS movement must be resolved by the physics
        // character controller, not by moving the camera through scene geometry.
        let fps_character_controller = if camera_mode == 1 {
            let created = physics.create_character(fps_feet, 0.35, 0.55);
            if created {
                #[cfg(feature = "web-physics-worker")]
                log::info!("[RuntimePhysics] Standby FPS character controller created at {:?}; active controller will be created in the Jolt worker.", fps_feet);
                #[cfg(not(feature = "web-physics-worker"))]
                log::info!("[RuntimePhysics] FPS character controller created at {:?} (backend: {})", fps_feet, physics.backend_name());
            } else {
                log::error!("[RuntimePhysics] FPS character controller creation failed; using legacy movement");
            }
            created
        } else {
            false
        };
        #[cfg(feature = "web-physics-worker")]
        let worker_mode = true;
        #[cfg(not(feature = "web-physics-worker"))]
        let worker_mode = false;
        #[cfg(feature = "web-physics-worker")]
        let mut worker_body_keys = HashMap::with_capacity(worker_bodies.len());
        #[cfg(not(feature = "web-physics-worker"))]
        let worker_body_keys = HashMap::new();
        #[cfg(feature = "web-physics-worker")]
        let worker_body_order: Vec<EntityId> = worker_bodies.iter().map(|(entity, _, _)| *entity).collect();
        #[cfg(not(feature = "web-physics-worker"))]
        let _ = worker_bodies;
        #[cfg(feature = "web-physics-worker")]
        let mut worker_entity_keys = HashMap::with_capacity(worker_bodies.len());
        #[cfg(feature = "web-physics-worker")]
        if worker_mode {
            physics_worker_start();
            for (entity, entity_key, payload) in &worker_bodies {
                worker_body_keys.insert(*entity, entity_key.clone());
                worker_entity_keys.insert(entity_key.clone(), *entity);
                physics_worker_enqueue("create_body", payload);
            }
            if camera_mode == 1 {
                physics_worker_enqueue("character_create", &serde_json::json!({
                    "position": fps_feet.to_array(),
                    "radius": 0.35,
                    "halfHeight": 0.55
                }));
            }
            log::info!("Jolt worker initialized with {} body registration(s)", worker_bodies.len());
        }
        let boxed = Box::new(RuntimeState {
            rhi,
            renderer,
            scene,
            net: {
                let mut net = NetworkSession::new();
                for (slot, mask, rate_hz) in network_settings {
                    net.set_entity_sync(slot, NetEmitMask(mask), rate_hz);
                }
                net
            },
            net_entities_scratch: Vec::with_capacity(128),
            remote_motion_types: HashMap::with_capacity(64),
            physics,
            worker_mode,
            worker_body_keys,
            #[cfg(feature = "web-physics-worker")]
            worker_body_order,
            #[cfg(feature = "web-physics-worker")]
            worker_entity_keys,
            physics_collisions: Vec::with_capacity(64),
            collision_entities_scratch: Vec::with_capacity(64),
            soft_bodies,
            animations,
            cinematic_playback: RuntimeCinematicPlayback::default(),
            cinematic_paths,
            orbit,
            script,
            script_vm: ScriptVm::new(),
            script_started: false,
            entity_sub_script_vms: entity_sub_scripts.keys().copied().map(|entity| (entity, ScriptVm::new())).collect(),
            sub_scripts_dispatched_loaded: HashSet::with_capacity(entity_sub_scripts.len()),
            active_sub_script_ids: Vec::with_capacity(entity_sub_scripts.len()),
            entity_sub_scripts,
            last_ms: unsafe { emscripten_get_now() },
            width,
            height,
            camera_yaw: forward.x.atan2(forward.z),
            camera_pitch: forward.y.clamp(-1.0, 1.0).asin(),
            cursor_x: 0.0,
            cursor_y: 0.0,
            cursor_initialized: false,
            look_dragging: false,
            keys: [false; 8],
            camera_mode,
            fps_feet,
            fps_velocity: Vec3::ZERO,
            fps_grounded: true,
            fps_character_controller,
            fps_bob_phase: 0.0,
            video_source_id,
            video_frame_header: [0; 5],
            video_frame_pixels: vec![0; 4],
            video_sequence: 0,
        });
        let state_ptr = Box::into_raw(boxed) as *mut c_void;
        register_runtime_input(state_ptr);
        unsafe {
            emscripten_set_main_loop_arg(frame, state_ptr, 0, 1);
        }
    }
}

#[cfg(target_os = "emscripten")]
fn main() {
    web::run();
}

#[cfg(not(target_os = "emscripten"))]
fn main() {
    eprintln!("voodoo-runtime-web must be built for wasm32-unknown-emscripten");
}
