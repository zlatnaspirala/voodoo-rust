use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use voodoo_graph::{NodeGraph, ShaderNodeKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    ModelGlb,
    ModelObj,
    ModelPly,
    TerrainJson,
    Texture,
    Material,
    AnimBvh,
    Font,
    Other,
}

impl AssetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::ModelGlb => "GLB",
            Self::ModelObj => "OBJ",
            Self::ModelPly => "PLY",
            Self::TerrainJson => "JSON",
            Self::Texture => "TEX",
            Self::Material => "MAT",
            Self::AnimBvh => "BVH",
            Self::Font => "FONT",
            Self::Other => "FILE",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AssetEntry {
    pub rel_path: String,
    pub kind: AssetKind,
    pub byte_len: usize,
}

/// Decoded CPU-side texture data ready for upload by the renderer.
/// Pixel rows are tightly packed RGBA8; the renderer chooses sRGB or linear GPU formats
/// according to the material channel using the image.
#[derive(Debug, Clone)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

pub fn decode_texture_rgba8(bytes: &[u8]) -> Result<DecodedTexture, image::ImageError> {
    let decoded = image::load_from_memory(bytes)?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(DecodedTexture {
        width,
        height,
        rgba8: rgba.into_raw(),
    })
}

/// Reusable material asset document stored as a `.material` file.
/// The shader graph is optional: a material without one uses the built-in PBR shader.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PbrMaterialDocument {
    #[serde(default = "default_material_schema_version")]
    pub schema_version: u32,
    pub type_name: String,
    pub name: String,
    #[serde(default)]
    pub textures: voodoo_gltf::PbrMaterialTextureSet,
    /// Optional live video source settings; frames and GPU handles are runtime-only.
    #[serde(default)]
    pub video: Option<voodoo_gltf::VideoMaterialAsset>,
    #[serde(default = "default_factor")]
    pub metallic_factor: f32,
    #[serde(default = "default_factor")]
    pub roughness_factor: f32,
    #[serde(default = "default_color")]
    pub base_color_factor: [f32; 4],
    #[serde(default = "default_emissive")]
    pub emissive_factor: [f32; 3],
    /// Material-owned shader graph. None means use the standard PBR material pipeline.
    #[serde(default)]
    pub shader_graph: Option<NodeGraph<ShaderNodeKind>>,
}

fn default_material_schema_version() -> u32 { 1 }
fn default_factor() -> f32 { 1.0 }
fn default_color() -> [f32; 4] { [1.0; 4] }
fn default_emissive() -> [f32; 3] { [0.0; 3] }

impl PbrMaterialDocument {
    pub fn new_pbr(name: impl Into<String>) -> Self {
        Self {
            schema_version: default_material_schema_version(),
            type_name: "PBR".into(),
            name: name.into(),
            textures: Default::default(),
            video: None,
            metallic_factor: 1.0,
            roughness_factor: 1.0,
            base_color_factor: [1.0; 4],
            emissive_factor: [0.0; 3],
            shader_graph: None,
        }
    }
}

/// Infer common PBR filename suffixes from assets in one folder, grouping by shared stem.
pub fn detect_pbr_texture_sets(entries: &[AssetEntry], folder: &str) -> Vec<PbrMaterialDocument> {
    let mut groups: BTreeMap<String, PbrMaterialDocument> = BTreeMap::new();
    for entry in entries.iter().filter(|e| e.kind == AssetKind::Texture && e.folder() == folder) {
        let stem = Path::new(entry.file_name()).file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let lower = stem.to_ascii_lowercase();
        let Some((base, role)) = [
            ("_basecolor", "base"), ("_base_color", "base"), ("_albedo", "base"), ("_diffuse", "base"),
            ("_normaldx", "normal_dx"), ("_normal_gl", "normal_gl"), ("_normal", "normal"), ("_nrm", "normal"),
            ("_metallicroughness", "orm"), ("_metallic_roughness", "orm"), ("_orm", "orm"),
            ("_roughness", "rough"), ("_rough", "rough"), ("_metallic", "metal"), ("_metalness", "metal"),
            ("_ao", "ao"), ("_occlusion", "ao"), ("_height", "height"), ("_displacement", "height"),
        ].iter().find_map(|(suffix, role)| lower.strip_suffix(suffix).map(|base| (base.to_string(), *role))) else { continue };
        let doc = groups.entry(base.clone()).or_insert_with(|| PbrMaterialDocument::new_pbr(base));
        let path = entry.rel_path.clone();
        match role {
            "base" => doc.textures.base_color = Some(path),
            "normal" | "normal_gl" => { doc.textures.normal = Some(path); doc.textures.normal_map_type = voodoo_gltf::NormalMapType::OpenGL; },
            "normal_dx" => { doc.textures.normal = Some(path); doc.textures.normal_map_type = voodoo_gltf::NormalMapType::DirectX; },
            "orm" => doc.textures.orm = Some(path), "rough" => doc.textures.roughness = Some(path),
            "metal" => doc.textures.metallic = Some(path), "ao" => doc.textures.ao = Some(path),
            "height" => doc.textures.displacement = Some(path), _ => {}
        }
    }
    groups.into_values().collect()
}

impl AssetEntry {
    pub fn file_name(&self) -> &str {
        self.rel_path.rsplit('/').next().unwrap_or(&self.rel_path)
    }

    pub fn folder(&self) -> &str {
        if let Some(idx) = self.rel_path.rfind('/') {
            &self.rel_path[..idx]
        } else {
            ""
        }
    }

    pub fn extension(&self) -> String {
        Path::new(&self.rel_path)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default()
    }
}

const BUNDLED_PYRAMID_GLB: &[u8] = include_bytes!("../../../assets/models/obj/pyramid.glb");
const BUNDLED_CRYSTAL_GLB: &[u8] = include_bytes!("../../../assets/models/obj/crystal.glb");
const BUNDLED_TERRAIN_JSON: &[u8] = include_bytes!("../../../assets/terrains/rolling_hills.json");

pub struct AssetRegistry {
    pub root_dir: Option<PathBuf>,
    pub entries: Vec<AssetEntry>,
    bundled: BTreeMap<String, &'static [u8]>,
}

impl Default for AssetRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl AssetRegistry {
    pub fn new() -> Self {
        let mut bundled = BTreeMap::new();
        bundled.insert("models/obj/pyramid.glb".to_string(), BUNDLED_PYRAMID_GLB);
        bundled.insert("models/obj/crystal.glb".to_string(), BUNDLED_CRYSTAL_GLB);
        bundled.insert("terrains/rolling_hills.json".to_string(), BUNDLED_TERRAIN_JSON);

        let root_dir = detect_assets_root();
        let mut reg = Self {
            root_dir,
            entries: Vec::new(),
            bundled,
        };
        reg.rescan();
        reg
    }

    /// Returns true for engine-bundled assets that are read-only in the editor.
    pub fn is_bundled_asset(&self, rel_path: &str) -> bool {
        sanitize_rel_path(rel_path)
            .is_some_and(|normalized| self.bundled.contains_key(&normalized))
    }

    /// Delete exactly one user-owned asset file under the configured assets root.
    /// Canonical path validation prevents traversal and symlink escapes.
    pub fn delete_asset(&mut self, rel_path: &str) -> Result<(), String> {
        let normalized = sanitize_rel_path(rel_path)
            .ok_or_else(|| "Invalid asset path".to_string())?;
        if self.bundled.contains_key(&normalized) {
            return Err("Bundled engine assets cannot be deleted".into());
        }
        let root = self.root_dir.as_ref()
            .ok_or_else(|| "Assets folder is unavailable".to_string())?;
        let canonical_root = std::fs::canonicalize(root)
            .map_err(|error| format!("Could not resolve assets folder: {error}"))?;
        let candidate = root.join(&normalized);
        let canonical_file = std::fs::canonicalize(&candidate)
            .map_err(|error| format!("Could not find assets/{normalized}: {error}"))?;
        if !canonical_file.starts_with(&canonical_root) || !canonical_file.is_file() {
            return Err("Selected asset is not a file inside the assets folder".into());
        }
        std::fs::remove_file(&canonical_file)
            .map_err(|error| format!("Could not delete assets/{normalized}: {error}"))?;
        self.rescan();
        Ok(())
    }

    pub fn rescan(&mut self) {
        self.root_dir = detect_assets_root();
        let mut map: BTreeMap<String, AssetEntry> = BTreeMap::new();

        for (rel, bytes) in &self.bundled {
            map.insert(
                rel.clone(),
                AssetEntry {
                    rel_path: rel.clone(),
                    kind: classify_extension(Path::new(rel)),
                    byte_len: bytes.len(),
                },
            );
        }

        if let Some(root) = &self.root_dir {
            scan_dir_recursive(root, root, &mut map);
        }

        self.entries = map.into_values().collect();
    }

    pub fn read_bytes(&self, rel_path: &str) -> Option<Vec<u8>> {
        let normalized = sanitize_rel_path(rel_path)?;
        if let Some(bytes) = self.read_exact_normalized(&normalized) {
            return Some(bytes);
        }
        if let Some(aliased) = legacy_alias(&normalized) {
            if let Some(bytes) = self.read_exact_normalized(aliased) {
                return Some(bytes);
            }
        }
        None
    }

    fn read_exact_normalized(&self, normalized: &str) -> Option<Vec<u8>> {
        if let Some(root) = &self.root_dir {
            let full = root.join(normalized);
            if let Ok(bytes) = std::fs::read(&full) {
                return Some(bytes);
            }
        }

        self.bundled
            .get(normalized)
            .map(|slice| (*slice).to_vec())
    }

    pub fn read_text(&self, rel_path: &str) -> Option<String> {
        let bytes = self.read_bytes(rel_path)?;
        String::from_utf8(bytes).ok()
    }

    /// Load a reusable material asset by its path relative to the assets root.
    pub fn load_material_document(
        &self,
        rel_path: &str,
    ) -> Result<Option<PbrMaterialDocument>, String> {
        let Some(text) = self.read_text(rel_path) else {
            return Ok(None);
        };
        let document = serde_json::from_str::<PbrMaterialDocument>(&text)
            .map_err(|error| format!("Invalid material asset {rel_path}: {error}"))?;
        Ok(Some(document))
    }

    /// Save a material asset beneath the configured assets root. Paths are sanitized so
    /// material references cannot escape the assets directory.
    pub fn save_material_document(
        &mut self,
        rel_path: &str,
        document: &PbrMaterialDocument,
    ) -> Result<(), String> {
        let normalized = sanitize_rel_path(rel_path)
            .ok_or_else(|| "Invalid material asset path".to_string())?;
        if Path::new(&normalized).extension().and_then(|ext| ext.to_str()) != Some("material") {
            return Err("Material assets must use the .material extension".into());
        }
        let root = self.root_dir.as_ref()
            .ok_or_else(|| "Assets folder is unavailable".to_string())?;
        let path = root.join(&normalized);
        let parent = path.parent()
            .ok_or_else(|| "Invalid material asset destination".to_string())?;
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create material directory: {error}"))?;
        let json = serde_json::to_vec_pretty(document)
            .map_err(|error| format!("Could not serialize material asset: {error}"))?;
        std::fs::write(&path, json)
            .map_err(|error| format!("Could not save {}: {error}", path.display()))?;
        self.rescan();
        Ok(())
    }

    /// Rename a material asset and keep its embedded display name in sync.
    /// Texture references remain unchanged because they are project-relative paths.
    pub fn rename_material_asset(&mut self, rel_path: &str, requested_name: &str) -> Result<String, String> {
        let normalized = sanitize_rel_path(rel_path)
            .ok_or_else(|| "Invalid material asset path".to_string())?;
        if Path::new(&normalized).extension().and_then(|ext| ext.to_str()) != Some("material") {
            return Err("Only .material assets can be renamed here".into());
        }
        if self.bundled.contains_key(&normalized) {
            return Err("Bundled engine assets cannot be renamed".into());
        }

        let name = requested_name.trim();
        let safe_name: String = name.chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                    character
                } else {
                    '_'
                }
            })
            .collect();
        let safe_name = safe_name.trim_matches('_');
        if safe_name.is_empty() {
            return Err("Enter a valid material name".into());
        }

        let old_file_name = Path::new(&normalized).file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| "Invalid current material filename".to_string())?;
        if old_file_name == safe_name {
            return Ok(normalized);
        }

        let root = self.root_dir.as_ref()
            .ok_or_else(|| "Assets folder is unavailable".to_string())?;
        let old_path = root.join(&normalized);
        let canonical_root = std::fs::canonicalize(root)
            .map_err(|error| format!("Could not resolve assets folder: {error}"))?;
        let canonical_old = std::fs::canonicalize(&old_path)
            .map_err(|error| format!("Could not resolve selected material: {error}"))?;
        if !canonical_old.starts_with(&canonical_root) || !canonical_old.is_file() {
            return Err("Selected material is not a file inside the assets folder".into());
        }

        let parent_rel = Path::new(&normalized).parent().unwrap_or_else(|| Path::new(""));
        let new_rel = parent_rel.join(format!("{safe_name}.material"))
            .to_string_lossy().replace('\\', "/");
        let new_path = root.join(&new_rel);
        if new_path.exists() {
            return Err(format!("A material named '{safe_name}' already exists in this folder"));
        }

        let bytes = std::fs::read(&canonical_old)
            .map_err(|error| format!("Could not read material asset: {error}"))?;
        let mut document = serde_json::from_slice::<PbrMaterialDocument>(&bytes)
            .map_err(|error| format!("Invalid material asset {normalized}: {error}"))?;
        document.name = safe_name.to_string();
        let updated = serde_json::to_vec_pretty(&document)
            .map_err(|error| format!("Could not serialize renamed material: {error}"))?;

        std::fs::write(&new_path, updated)
            .map_err(|error| format!("Could not write renamed material: {error}"))?;
        if let Err(error) = std::fs::remove_file(&canonical_old) {
            let _ = std::fs::remove_file(&new_path);
            return Err(format!("Could not remove old material file: {error}"));
        }
        self.rescan();
        Ok(new_rel)
    }

    /// Create a uniquely named standard PBR material in materials/ and return its asset path.
    pub fn create_pbr_material(&mut self, base_name: &str) -> Result<String, String> {
        let safe_name: String = base_name.trim().chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                    character
                } else {
                    '_'
                }
            })
            .collect();
        let safe_name = if safe_name.is_empty() { "NewPBR".to_string() } else { safe_name };
        let root = self.root_dir.clone()
            .ok_or_else(|| "Assets folder is unavailable".to_string())?;
        let dir = root.join("materials");
        let mut name = safe_name.clone();
        let mut suffix = 1usize;
        while dir.join(format!("{name}.material")).exists() {
            name = format!("{safe_name}{suffix}");
            suffix += 1;
        }
        let rel_path = format!("materials/{name}.material");
        let document = PbrMaterialDocument::new_pbr(name);
        self.save_material_document(&rel_path, &document)?;
        Ok(rel_path)
    }

    /// Create a reusable video material asset. The source can be selected later in the Inspector.
    pub fn create_video_material(&mut self, base_name: &str) -> Result<String, String> {
        let safe_name: String = base_name.trim().chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                    character
                } else {
                    '_'
                }
            })
            .collect();
        let safe_name = if safe_name.is_empty() { "NewVideo".to_string() } else { safe_name };
        let root = self.root_dir.as_ref()
            .ok_or_else(|| "Assets folder is unavailable".to_string())?;
        let dir = root.join("materials");
        let mut name = safe_name.clone();
        let mut suffix = 1usize;
        while dir.join(format!("{name}.material")).exists() {
            name = format!("{safe_name}{suffix}");
            suffix += 1;
        }
        let rel_path = format!("materials/{name}.material");
        let mut document = PbrMaterialDocument::new_pbr(name);
        document.video = Some(voodoo_gltf::VideoMaterialAsset::default());
        self.save_material_document(&rel_path, &document)?;
        Ok(rel_path)
    }

    /// Save generated engine-owned data beneath Assets using a deterministic content hash.
    /// Identical bytes and asset kinds resolve to the same project-relative path.
    pub fn save_internal_asset(
        &mut self,
        category: &str,
        extension: &str,
        bytes: &[u8],
    ) -> Result<String, String> {
        let valid_pair = matches!((category, extension), ("meshes", "vmesh") | ("colliders", "vcol"));
        if !valid_pair {
            return Err("Internal assets must use meshes/.vmesh or colliders/.vcol".into());
        }
        let root = self.root_dir.as_ref()
            .ok_or_else(|| "Assets folder is unavailable; cannot persist generated geometry".to_string())?;
        let hash = stable_asset_hash(bytes);
        let rel_path = format!("internal/{category}/{hash}.{extension}");
        let destination = root.join(&rel_path);
        let parent = destination.parent()
            .ok_or_else(|| "Invalid internal asset destination".to_string())?;
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create internal asset directory: {error}"))?;

        if destination.exists() {
            let existing = std::fs::read(&destination)
                .map_err(|error| format!("Could not verify existing internal asset {}: {error}", destination.display()))?;
            if existing != bytes {
                return Err(format!("Content-hash collision while saving {}", destination.display()));
            }
        } else {
            std::fs::write(&destination, bytes)
                .map_err(|error| format!("Could not save internal asset {}: {error}", destination.display()))?;
        }

        Ok(rel_path)
    }

    /// Reads and decodes a project texture. Missing paths return None; corrupt or unsupported
    /// image data is returned as an ImageError so the editor can report the exact asset failure.
    pub fn decode_texture(&self, rel_path: &str) -> Result<Option<DecodedTexture>, image::ImageError> {
        let Some(bytes) = self.read_bytes(rel_path) else {
            return Ok(None);
        };
        decode_texture_rgba8(&bytes).map(Some)
    }
}

/// Stable FNV-1a 64-bit hash for deterministic internal asset filenames.
fn stable_asset_hash(bytes: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn legacy_alias(normalized: &str) -> Option<&'static str> {
    match normalized {
        "models/pyramid.glb" | "models/pyramid.obj" | "pyramid.glb" | "pyramid.obj" => {
            Some("models/obj/pyramid.glb")
        }
        "models/crystal.glb" | "models/crystal.obj" | "crystal.glb" | "crystal.obj" => {
            Some("models/obj/crystal.glb")
        }
        _ => None,
    }
}

fn sanitize_rel_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim().replace('\\', "/");
    let stripped = trimmed
        .strip_prefix("./assets/")
        .or_else(|| trimmed.strip_prefix("/assets/"))
        .or_else(|| trimmed.strip_prefix("assets/"))
        .or_else(|| trimmed.strip_prefix("./"))
        .unwrap_or(&trimmed);

    if stripped.is_empty()
        || stripped.starts_with('/')
        || stripped.contains(':')
        || stripped.contains('\0')
        || Path::new(stripped).is_absolute()
        || !Path::new(stripped)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    Some(stripped.to_string())
}

fn classify_extension(path: &Path) -> AssetKind {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("glb") | Some("gltf") => AssetKind::ModelGlb,
        Some("obj") => AssetKind::ModelObj,
        Some("ply") => AssetKind::ModelPly,
        Some("json") => AssetKind::TerrainJson,
        Some("material") => AssetKind::Material,
        Some("png") | Some("jpg") | Some("jpeg") | Some("webp") | Some("tga") | Some("bmp") => {
            AssetKind::Texture
        }
        Some("bvh") => AssetKind::AnimBvh,
        Some("ttf") | Some("otf") => AssetKind::Font,
        _ => AssetKind::Other,
    }
}

fn detect_assets_root() -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("VOODOO_ASSETS_DIR") {
        let p = PathBuf::from(env_dir);
        if p.is_dir() {
            return Some(p);
        }
    }

    let candidates = [
        PathBuf::from("assets"),
        PathBuf::from("voodoo-rust/assets"),
        PathBuf::from("../assets"),
        PathBuf::from("../../assets"),
        PathBuf::from("/assets"),
    ];
    for c in candidates {
        if c.is_dir() {
            return Some(c);
        }
    }
    None
}

fn scan_dir_recursive(root: &Path, dir: &Path, out: &mut BTreeMap<String, AssetEntry>) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_dir_recursive(root, &path, out);
            continue;
        }
        let kind = classify_extension(&path);
        // Keep unrecognized extensions visible in the asset browser. They use the
        // dedicated unknown-file icon and remain available for inspection.
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let byte_len = entry.metadata().map(|m| m.len() as usize).unwrap_or(0);
        out.insert(
            rel_str.clone(),
            AssetEntry {
                rel_path: rel_str,
                kind,
                byte_len,
            },
        );
    }
}


#[cfg(test)]
mod texture_decode_tests {
    use super::{decode_texture_rgba8, stable_asset_hash};

    #[test]
    fn internal_asset_hash_is_stable_and_content_sensitive() {
        assert_eq!(stable_asset_hash(b"geometry"), stable_asset_hash(b"geometry"));
        assert_ne!(stable_asset_hash(b"geometry"), stable_asset_hash(b"other geometry"));
        assert_eq!(stable_asset_hash(b""), "cbf29ce484222325");
    }

    #[test]
    fn rejects_non_image_texture_bytes() {
        assert!(decode_texture_rgba8(b"not an image").is_err());
    }
}


#[cfg(test)]
mod material_asset_tests {
    use super::PbrMaterialDocument;

    #[test]
    fn legacy_material_documents_load_with_new_defaults() {
        let legacy = r#"{
            "type_name": "PBR",
            "name": "Stone",
            "metallic_factor": 0.2,
            "roughness_factor": 0.8,
            "base_color_factor": [0.4, 0.5, 0.6, 1.0]
        }"#;

        let material: PbrMaterialDocument = serde_json::from_str(legacy).unwrap();
        assert_eq!(material.schema_version, 1);
        assert_eq!(material.name, "Stone");
        assert_eq!(material.emissive_factor, [0.0; 3]);
        assert!(material.shader_graph.is_none());
    }

    #[test]
    fn video_material_documents_round_trip_source_and_playback_settings() {
        let mut material = PbrMaterialDocument::new_pbr("Screen");
        material.video = Some(voodoo_gltf::VideoMaterialAsset {
            source: Some(voodoo_gltf::VideoMaterialSource::Webcam { device_id: None }),
            autoplay: false,
            looping: true,
            muted: true,
            fit: voodoo_gltf::VideoMaterialFit::Contain,
            uv_scale: [1.0, 1.0],
            uv_offset: [0.0, 0.0],
        });
        let json = serde_json::to_string(&material).unwrap();
        let decoded: PbrMaterialDocument = serde_json::from_str(&json).unwrap();
        assert!(matches!(decoded.video.unwrap().source,
            Some(voodoo_gltf::VideoMaterialSource::Webcam { device_id: None })));
    }

    #[test]
    fn new_material_documents_round_trip_as_reusable_assets() {
        let material = PbrMaterialDocument::new_pbr("ReusableStone");
        let json = serde_json::to_string(&material).unwrap();
        let decoded: PbrMaterialDocument = serde_json::from_str(&json).unwrap();

        assert_eq!(decoded.schema_version, 1);
        assert_eq!(decoded.name, "ReusableStone");
        assert_eq!(decoded.type_name, "PBR");
        assert!(decoded.shader_graph.is_none());
    }
}
