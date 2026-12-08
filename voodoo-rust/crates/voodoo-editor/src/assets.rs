use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    ModelGlb,
    ModelObj,
    ModelPly,
    TerrainJson,
    Texture,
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
        if kind == AssetKind::Other {
            continue;
        }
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
