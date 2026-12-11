use crate::geometry::{GeometryBucket, PackedVertex, PbrMaterialAsset, compute_bounds};
use crate::loader::{GltfError, ImportedMesh, ImportedNode, ImportedSplatCloud, SceneImport};
use crate::lod_builder::{build_lod_chain, build_meshlets};
use glam::{Quat, Vec3};
use voodoo_core::{BoundingSphere, GaussianSplat, Transform};

const SH_C0: f32 = 0.282_094_8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlyFormat {
    Ascii,
    BinaryLittleEndian,
    BinaryBigEndian,
}

impl PlyFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ascii => "ASCII",
            Self::BinaryLittleEndian => "Binary Little-Endian",
            Self::BinaryBigEndian => "Binary Big-Endian",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlyKind {
    Mesh,
    GaussianSplat,
    PointCloud,
}

impl PlyKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mesh => "Triangle Mesh",
            Self::GaussianSplat => "3D Gaussian Splat (3DGS)",
            Self::PointCloud => "Point Cloud",
        }
    }
}

#[cfg(feature = "editor-inspection")]
#[derive(Debug, Clone)]
pub struct PlySummary {
    pub format: PlyFormat,
    pub kind: PlyKind,
    pub vertex_count: usize,
    pub face_count: usize,
    pub property_names: Vec<String>,
    pub has_normals: bool,
    pub has_uvs: bool,
    pub has_colors: bool,
    pub is_gaussian_splat: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlyScalarType {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl PlyScalarType {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "char" | "int8" => Some(Self::I8),
            "uchar" | "uint8" => Some(Self::U8),
            "short" | "int16" => Some(Self::I16),
            "ushort" | "uint16" => Some(Self::U16),
            "int" | "int32" => Some(Self::I32),
            "uint" | "uint32" => Some(Self::U32),
            "float" | "float32" => Some(Self::F32),
            "double" | "float64" => Some(Self::F64),
            _ => None,
        }
    }

    #[inline]
    fn byte_size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    #[inline]
    fn is_integer_color(self) -> bool {
        matches!(self, Self::U8 | Self::U16)
    }
}

#[derive(Debug, Clone)]
enum PlyPropKind {
    Scalar(PlyScalarType),
    List(PlyScalarType, PlyScalarType),
}

#[derive(Debug, Clone)]
struct PlyProperty {
    name: String,
    kind: PlyPropKind,
}

#[derive(Debug, Clone)]
struct PlyElement {
    name: String,
    count: usize,
    properties: Vec<PlyProperty>,
}

#[derive(Debug, Clone)]
struct PlyHeader {
    format: PlyFormat,
    elements: Vec<PlyElement>,
    data_offset: usize,
}

fn read_line_slice(bytes: &[u8], pos: &mut usize) -> Option<String> {
    if *pos >= bytes.len() {
        return None;
    }
    let start = *pos;
    while *pos < bytes.len() && bytes[*pos] != b'\n' {
        *pos += 1;
    }
    let mut end = *pos;
    if *pos < bytes.len() && bytes[*pos] == b'\n' {
        *pos += 1;
    }
    if end > start && bytes[end - 1] == b'\r' {
        end -= 1;
    }
    Some(String::from_utf8_lossy(&bytes[start..end]).into_owned())
}

fn parse_ply_header(bytes: &[u8]) -> Result<PlyHeader, GltfError> {
    let mut pos = 0usize;
    let first = read_line_slice(bytes, &mut pos)
        .ok_or_else(|| GltfError::PlyDecode("Empty PLY file".into()))?;
    if first.trim() != "ply" {
        return Err(GltfError::PlyDecode("Missing 'ply' magic header".into()));
    }

    let mut format: Option<PlyFormat> = None;
    let mut elements: Vec<PlyElement> = Vec::new();
    let mut found_end = false;

    while let Some(raw_line) = read_line_slice(bytes, &mut pos) {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "end_header" {
            found_end = true;
            break;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        match tokens[0] {
            "comment" | "obj_info" => {}
            "format" => {
                if tokens.len() < 2 {
                    return Err(GltfError::PlyDecode("Invalid PLY format line".into()));
                }
                format = Some(match tokens[1] {
                    "ascii" => PlyFormat::Ascii,
                    "binary_little_endian" => PlyFormat::BinaryLittleEndian,
                    "binary_big_endian" => PlyFormat::BinaryBigEndian,
                    other => {
                        return Err(GltfError::PlyDecode(format!(
                            "Unsupported PLY format '{other}'"
                        )));
                    }
                });
            }
            "element" => {
                if tokens.len() < 3 {
                    return Err(GltfError::PlyDecode("Invalid PLY element line".into()));
                }
                let count = tokens[2].parse::<usize>().map_err(|_| {
                    GltfError::PlyDecode(format!("Invalid element count '{}'", tokens[2]))
                })?;
                elements.push(PlyElement {
                    name: tokens[1].to_string(),
                    count,
                    properties: Vec::new(),
                });
            }
            "property" => {
                let elem = elements.last_mut().ok_or_else(|| {
                    GltfError::PlyDecode("PLY 'property' before any 'element'".into())
                })?;
                if tokens.len() >= 5 && tokens[1] == "list" {
                    let count_ty = PlyScalarType::from_str(tokens[2]).ok_or_else(|| {
                        GltfError::PlyDecode(format!("Unknown list count type '{}'", tokens[2]))
                    })?;
                    let item_ty = PlyScalarType::from_str(tokens[3]).ok_or_else(|| {
                        GltfError::PlyDecode(format!("Unknown list item type '{}'", tokens[3]))
                    })?;
                    elem.properties.push(PlyProperty {
                        name: tokens[4].to_string(),
                        kind: PlyPropKind::List(count_ty, item_ty),
                    });
                } else if tokens.len() >= 3 {
                    let scalar_ty = PlyScalarType::from_str(tokens[1]).ok_or_else(|| {
                        GltfError::PlyDecode(format!("Unknown property type '{}'", tokens[1]))
                    })?;
                    elem.properties.push(PlyProperty {
                        name: tokens[2].to_string(),
                        kind: PlyPropKind::Scalar(scalar_ty),
                    });
                } else {
                    return Err(GltfError::PlyDecode(format!(
                        "Malformed PLY property '{line}'"
                    )));
                }
            }
            _ => {}
        }
    }

    if !found_end {
        return Err(GltfError::PlyDecode("Missing 'end_header' in PLY".into()));
    }
    let format = format.ok_or_else(|| GltfError::PlyDecode("Missing PLY format".into()))?;
    Ok(PlyHeader {
        format,
        elements,
        data_offset: pos,
    })
}

#[cfg(feature = "editor-inspection")]
pub fn inspect_ply_summary(bytes: &[u8]) -> Result<PlySummary, GltfError> {
    let header = parse_ply_header(bytes)?;
    let vertex_elem = header.elements.iter().find(|e| e.name == "vertex");
    let face_elem = header.elements.iter().find(|e| e.name == "face");

    let vertex_count = vertex_elem.map(|e| e.count).unwrap_or(0);
    let face_count = face_elem.map(|e| e.count).unwrap_or(0);
    let property_names: Vec<String> = vertex_elem
        .map(|e| e.properties.iter().map(|p| p.name.clone()).collect())
        .unwrap_or_default();

    let has_prop = |name: &str| property_names.iter().any(|p| p == name);
    let has_normals = has_prop("nx") && has_prop("ny") && has_prop("nz");
    let has_uvs = (has_prop("s") && has_prop("t"))
        || (has_prop("u") && has_prop("v"))
        || (has_prop("texture_u") && has_prop("texture_v"));
    let has_colors = (has_prop("red") && has_prop("green") && has_prop("blue"))
        || (has_prop("r") && has_prop("g") && has_prop("b"))
        || (has_prop("f_dc_0") && has_prop("f_dc_1") && has_prop("f_dc_2"));
    let is_gaussian_splat = (has_prop("f_dc_0") && has_prop("f_dc_1") && has_prop("f_dc_2"))
        || has_prop("opacity")
        || (has_prop("scale_0") && has_prop("scale_1") && has_prop("scale_2"))
        || (has_prop("rot_0") && has_prop("rot_1") && has_prop("rot_2") && has_prop("rot_3"));

    let kind = if is_gaussian_splat {
        PlyKind::GaussianSplat
    } else if face_count > 0 {
        PlyKind::Mesh
    } else {
        PlyKind::PointCloud
    };

    Ok(PlySummary {
        format: header.format,
        kind,
        vertex_count,
        face_count,
        property_names,
        has_normals,
        has_uvs,
        has_colors,
        is_gaussian_splat,
    })
}

struct BinCursor<'a> {
    data: &'a [u8],
    pos: usize,
    big_endian: bool,
}

impl<'a> BinCursor<'a> {
    #[inline]
    fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], GltfError> {
        if self.pos + N > self.data.len() {
            return Err(GltfError::PlyDecode("Unexpected EOF in binary PLY".into()));
        }
        let mut out = [0u8; N];
        out.copy_from_slice(&self.data[self.pos..self.pos + N]);
        self.pos += N;
        Ok(out)
    }

    #[inline]
    fn skip(&mut self, len: usize) -> Result<(), GltfError> {
        if self.pos + len > self.data.len() {
            return Err(GltfError::PlyDecode("Unexpected EOF skipping PLY bytes".into()));
        }
        self.pos += len;
        Ok(())
    }

    #[inline]
    fn read_f64(&mut self, ty: PlyScalarType) -> Result<f64, GltfError> {
        Ok(match ty {
            PlyScalarType::I8 => self.read_bytes::<1>()?[0] as i8 as f64,
            PlyScalarType::U8 => self.read_bytes::<1>()?[0] as f64,
            PlyScalarType::I16 => {
                let b = self.read_bytes::<2>()?;
                (if self.big_endian { i16::from_be_bytes(b) } else { i16::from_le_bytes(b) }) as f64
            }
            PlyScalarType::U16 => {
                let b = self.read_bytes::<2>()?;
                (if self.big_endian { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) }) as f64
            }
            PlyScalarType::I32 => {
                let b = self.read_bytes::<4>()?;
                (if self.big_endian { i32::from_be_bytes(b) } else { i32::from_le_bytes(b) }) as f64
            }
            PlyScalarType::U32 => {
                let b = self.read_bytes::<4>()?;
                (if self.big_endian { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }) as f64
            }
            PlyScalarType::F32 => {
                let b = self.read_bytes::<4>()?;
                (if self.big_endian { f32::from_be_bytes(b) } else { f32::from_le_bytes(b) }) as f64
            }
            PlyScalarType::F64 => {
                let b = self.read_bytes::<8>()?;
                if self.big_endian { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) }
            }
        })
    }

    #[inline]
    fn read_usize(&mut self, ty: PlyScalarType) -> Result<usize, GltfError> {
        let v = self.read_f64(ty)?;
        if !v.is_finite() || v < 0.0 {
            return Err(GltfError::PlyDecode("Negative/NaN PLY index".into()));
        }
        Ok(v as usize)
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    c.clamp(0.0, 1.0).powf(2.2)
}

#[derive(Default)]
struct VertexPropIndices {
    x: Option<usize>,
    y: Option<usize>,
    z: Option<usize>,
    nx: Option<usize>,
    ny: Option<usize>,
    nz: Option<usize>,
    u: Option<usize>,
    v: Option<usize>,
    r: Option<(usize, PlyScalarType)>,
    g: Option<(usize, PlyScalarType)>,
    b: Option<(usize, PlyScalarType)>,
    a: Option<(usize, PlyScalarType)>,
    f_dc: [Option<usize>; 3],
    opacity: Option<usize>,
    scale: [Option<usize>; 3],
    rot: [Option<usize>; 4],
}

impl VertexPropIndices {
    fn from_element(elem: &PlyElement) -> Self {
        let mut idx = Self::default();
        for (i, prop) in elem.properties.iter().enumerate() {
            let scalar_ty = match prop.kind {
                PlyPropKind::Scalar(t) => t,
                PlyPropKind::List(_, _) => continue,
            };
            match prop.name.as_str() {
                "x" => idx.x = Some(i),
                "y" => idx.y = Some(i),
                "z" => idx.z = Some(i),
                "nx" => idx.nx = Some(i),
                "ny" => idx.ny = Some(i),
                "nz" => idx.nz = Some(i),
                "s" | "u" | "texture_u" => idx.u = Some(i),
                "t" | "v" | "texture_v" => idx.v = Some(i),
                "red" | "r" => idx.r = Some((i, scalar_ty)),
                "green" | "g" => idx.g = Some((i, scalar_ty)),
                "blue" | "b" => idx.b = Some((i, scalar_ty)),
                "alpha" | "a" => idx.a = Some((i, scalar_ty)),
                "f_dc_0" => idx.f_dc[0] = Some(i),
                "f_dc_1" => idx.f_dc[1] = Some(i),
                "f_dc_2" => idx.f_dc[2] = Some(i),
                "opacity" => idx.opacity = Some(i),
                "scale_0" => idx.scale[0] = Some(i),
                "scale_1" => idx.scale[1] = Some(i),
                "scale_2" => idx.scale[2] = Some(i),
                "rot_0" => idx.rot[0] = Some(i),
                "rot_1" => idx.rot[1] = Some(i),
                "rot_2" => idx.rot[2] = Some(i),
                "rot_3" => idx.rot[3] = Some(i),
                _ => {}
            }
        }
        idx
    }

    fn has_3dgs(&self) -> bool {
        (self.f_dc[0].is_some() && self.f_dc[1].is_some() && self.f_dc[2].is_some())
            || self.opacity.is_some()
            || (self.scale[0].is_some() && self.scale[1].is_some() && self.scale[2].is_some())
            || (self.rot[0].is_some()
                && self.rot[1].is_some()
                && self.rot[2].is_some()
                && self.rot[3].is_some())
    }
}

#[derive(Clone, Copy)]
struct DecodedVertexRow {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    rgb_linear: Option<[f32; 3]>,
    alpha: Option<f32>,
    scale: Option<[f32; 3]>,
    rot_xyzw: Option<[f32; 4]>,
}

fn color_val_to_norm(raw: f64, ty: PlyScalarType) -> f32 {
    if ty.is_integer_color() {
        let denom = if ty == PlyScalarType::U16 { 65535.0 } else { 255.0 };
        (raw as f32 / denom).clamp(0.0, 1.0)
    } else if raw > 1.0 {
        // ASCII PLY sometimes stores float-parsed integers 0..255
        (raw as f32 / 255.0).clamp(0.0, 1.0)
    } else {
        (raw as f32).clamp(0.0, 1.0)
    }
}

fn finalize_row(vals: &[f64], map: &VertexPropIndices, is_ascii: bool) -> DecodedVertexRow {
    let get = |opt: Option<usize>, default: f32| -> f32 {
        opt.and_then(|i| vals.get(i).copied())
            .filter(|v| v.is_finite())
            .map(|v| v as f32)
            .unwrap_or(default)
    };
    let pos = [get(map.x, 0.0), get(map.y, 0.0), get(map.z, 0.0)];
    let n_raw = Vec3::new(get(map.nx, 0.0), get(map.ny, 1.0), get(map.nz, 0.0));
    let normal = if n_raw.length_squared() > 1e-8 {
        n_raw.normalize().to_array()
    } else {
        [0.0, 1.0, 0.0]
    };
    let uv = [get(map.u, 0.0), get(map.v, 0.0)];

    let rgb_linear = if let (Some(i0), Some(i1), Some(i2)) = (map.f_dc[0], map.f_dc[1], map.f_dc[2])
    {
        let r = (0.5 + SH_C0 * get(Some(i0), 0.0)).clamp(0.0, 1.0);
        let g = (0.5 + SH_C0 * get(Some(i1), 0.0)).clamp(0.0, 1.0);
        let b = (0.5 + SH_C0 * get(Some(i2), 0.0)).clamp(0.0, 1.0);
        Some([srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)])
    } else if let (Some((ir, tr)), Some((ig, tg)), Some((ib, tb))) = (map.r, map.g, map.b) {
        let vr = vals[ir];
        let vg = vals[ig];
        let vb = vals[ib];
        let norm_fn = |val: f64, ty: PlyScalarType| -> f32 {
            if is_ascii {
                if ty.is_integer_color() || val > 1.0 {
                    (val as f32 / if ty == PlyScalarType::U16 { 65535.0 } else { 255.0 })
                        .clamp(0.0, 1.0)
                } else {
                    (val as f32).clamp(0.0, 1.0)
                }
            } else {
                color_val_to_norm(val, ty)
            }
        };
        Some([
            srgb_to_linear(norm_fn(vr, tr)),
            srgb_to_linear(norm_fn(vg, tg)),
            srgb_to_linear(norm_fn(vb, tb)),
        ])
    } else {
        None
    };

    let alpha = if let Some(iop) = map.opacity {
        let raw = get(Some(iop), 0.0).clamp(-20.0, 20.0);
        Some((1.0 / (1.0 + (-raw).exp())).clamp(0.0, 1.0))
    } else if let Some((ia, ta)) = map.a {
        Some(color_val_to_norm(vals[ia], ta))
    } else {
        None
    };

    let scale = if let (Some(i0), Some(i1), Some(i2)) = (map.scale[0], map.scale[1], map.scale[2]) {
        Some([
            get(Some(i0), -4.0).clamp(-10.0, 5.0).exp().clamp(1e-4, 25.0),
            get(Some(i1), -4.0).clamp(-10.0, 5.0).exp().clamp(1e-4, 25.0),
            get(Some(i2), -4.0).clamp(-10.0, 5.0).exp().clamp(1e-4, 25.0),
        ])
    } else {
        None
    };

    // Standard INRIA 3DGS PLY stores rot_0..3 as [w, x, y, z]
    let rot_xyzw = if let (Some(i0), Some(i1), Some(i2), Some(i3)) =
        (map.rot[0], map.rot[1], map.rot[2], map.rot[3])
    {
        let w = get(Some(i0), 1.0);
        let x = get(Some(i1), 0.0);
        let y = get(Some(i2), 0.0);
        let z = get(Some(i3), 0.0);
        let q = Quat::from_xyzw(x, y, z, w);
        if q.length_squared() > 1e-8 {
            Some(q.normalize().to_array())
        } else {
            Some([0.0, 0.0, 0.0, 1.0])
        }
    } else {
        None
    };

    DecodedVertexRow {
        pos,
        normal,
        uv,
        rgb_linear,
        alpha,
        scale,
        rot_xyzw,
    }
}

pub fn load_ply_bytes(bytes: &[u8]) -> Result<SceneImport, GltfError> {
    let header = parse_ply_header(bytes)?;
    let vertex_elem = header
        .elements
        .iter()
        .find(|e| e.name == "vertex")
        .ok_or_else(|| GltfError::PlyDecode("PLY file missing 'vertex' element".into()))?;
    if vertex_elem.count == 0 {
        return Err(GltfError::PlyDecode("PLY file has 0 vertices".into()));
    }

    let vmap = VertexPropIndices::from_element(vertex_elem);
    if vmap.x.is_none() || vmap.y.is_none() || vmap.z.is_none() {
        return Err(GltfError::PlyDecode(
            "PLY vertex element missing x/y/z coordinates".into(),
        ));
    }

    let has_normals = vmap.nx.is_some() && vmap.ny.is_some() && vmap.nz.is_some();
    let is_3dgs = vmap.has_3dgs();

    let mut rows: Vec<DecodedVertexRow> = Vec::with_capacity(vertex_elem.count);
    let mut indices: Vec<u32> = Vec::new();

    match header.format {
        PlyFormat::Ascii => {
            let text = std::str::from_utf8(&bytes[header.data_offset..])
                .map_err(|e| GltfError::PlyDecode(format!("Invalid UTF-8 ASCII PLY body: {e}")))?;
            let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
            let mut vals: Vec<f64> = vec![0.0; vertex_elem.properties.len()];

            for elem in &header.elements {
                if elem.name == "vertex" {
                    for row_idx in 0..elem.count {
                        let line = lines.next().ok_or_else(|| {
                            GltfError::PlyDecode(format!(
                                "Unexpected EOF at ASCII vertex {row_idx}"
                            ))
                        })?;
                        let mut toks = line.split_whitespace();
                        for (pi, prop) in elem.properties.iter().enumerate() {
                            match prop.kind {
                                PlyPropKind::Scalar(_) => {
                                    let tok = toks.next().ok_or_else(|| {
                                        GltfError::PlyDecode(format!(
                                            "Missing ASCII vertex column at row {row_idx}"
                                        ))
                                    })?;
                                    vals[pi] = tok.parse::<f64>().unwrap_or(0.0);
                                }
                                PlyPropKind::List(_, _) => {
                                    let count: usize = toks
                                        .next()
                                        .and_then(|s| s.parse().ok())
                                        .unwrap_or(0);
                                    for _ in 0..count {
                                        let _ = toks.next();
                                    }
                                    vals[pi] = 0.0;
                                }
                            }
                        }
                        rows.push(finalize_row(&vals, &vmap, true));
                    }
                } else if elem.name == "face" && !is_3dgs {
                    let list_idx = elem
                        .properties
                        .iter()
                        .position(|p| matches!(p.kind, PlyPropKind::List(_, _)))
                        .unwrap_or(0);
                    let mut poly: Vec<u32> = Vec::with_capacity(8);
                    for face_idx in 0..elem.count {
                        let line = lines.next().ok_or_else(|| {
                            GltfError::PlyDecode(format!("Unexpected EOF at ASCII face {face_idx}"))
                        })?;
                        let mut toks = line.split_whitespace();
                        for (pi, prop) in elem.properties.iter().enumerate() {
                            match prop.kind {
                                PlyPropKind::Scalar(_) => {
                                    let _ = toks.next();
                                }
                                PlyPropKind::List(_, _) => {
                                    let count: usize = toks
                                        .next()
                                        .and_then(|s| s.parse().ok())
                                        .unwrap_or(0);
                                    if pi == list_idx {
                                        poly.clear();
                                        for _ in 0..count {
                                            if let Some(v) =
                                                toks.next().and_then(|s| s.parse::<u32>().ok())
                                            {
                                                if (v as usize) < rows.len() {
                                                    poly.push(v);
                                                }
                                            }
                                        }
                                        if poly.len() >= 3 {
                                            for i in 1..(poly.len() - 1) {
                                                indices.push(poly[0]);
                                                indices.push(poly[i]);
                                                indices.push(poly[i + 1]);
                                            }
                                        }
                                    } else {
                                        for _ in 0..count {
                                            let _ = toks.next();
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    for _ in 0..elem.count {
                        let _ = lines.next();
                    }
                }
            }
        }
        PlyFormat::BinaryLittleEndian | PlyFormat::BinaryBigEndian => {
            let mut cur = BinCursor {
                data: bytes,
                pos: header.data_offset,
                big_endian: header.format == PlyFormat::BinaryBigEndian,
            };
            let mut vals: Vec<f64> = vec![0.0; vertex_elem.properties.len()];

            for elem in &header.elements {
                if elem.name == "vertex" {
                    for _ in 0..elem.count {
                        for (pi, prop) in elem.properties.iter().enumerate() {
                            match prop.kind {
                                PlyPropKind::Scalar(ty) => {
                                    vals[pi] = cur.read_f64(ty)?;
                                }
                                PlyPropKind::List(cty, ity) => {
                                    let cnt = cur.read_usize(cty)?;
                                    cur.skip(cnt * ity.byte_size())?;
                                    vals[pi] = 0.0;
                                }
                            }
                        }
                        rows.push(finalize_row(&vals, &vmap, false));
                    }
                } else if elem.name == "face" && !is_3dgs {
                    let list_idx = elem
                        .properties
                        .iter()
                        .position(|p| matches!(p.kind, PlyPropKind::List(_, _)))
                        .unwrap_or(0);
                    let mut poly: Vec<u32> = Vec::with_capacity(8);
                    for _ in 0..elem.count {
                        for (pi, prop) in elem.properties.iter().enumerate() {
                            match prop.kind {
                                PlyPropKind::Scalar(ty) => {
                                    cur.skip(ty.byte_size())?;
                                }
                                PlyPropKind::List(cty, ity) => {
                                    let cnt = cur.read_usize(cty)?;
                                    if pi == list_idx {
                                        poly.clear();
                                        for _ in 0..cnt {
                                            let idx = cur.read_usize(ity)?;
                                            if idx < rows.len() {
                                                poly.push(idx as u32);
                                            }
                                        }
                                        if poly.len() >= 3 {
                                            for i in 1..(poly.len() - 1) {
                                                indices.push(poly[0]);
                                                indices.push(poly[i]);
                                                indices.push(poly[i + 1]);
                                            }
                                        }
                                    } else {
                                        cur.skip(cnt * ity.byte_size())?;
                                    }
                                }
                            }
                        }
                    }
                } else {
                    for _ in 0..elem.count {
                        for prop in &elem.properties {
                            match prop.kind {
                                PlyPropKind::Scalar(ty) => cur.skip(ty.byte_size())?,
                                PlyPropKind::List(cty, ity) => {
                                    let cnt = cur.read_usize(cty)?;
                                    cur.skip(cnt * ity.byte_size())?;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Mesh PLY path when faces are present and file isn't a 3DGS splat cloud
    if !indices.is_empty() && !is_3dgs {
        let mut vertices: Vec<PackedVertex> = rows
            .iter()
            .map(|r| PackedVertex {
                position: r.pos,
                normal: r.normal,
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv: r.uv,
            })
            .collect();

        if !has_normals {
            let mut accum = vec![Vec3::ZERO; vertices.len()];
            for tri in indices.chunks_exact(3) {
                let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                let p0 = Vec3::from_array(vertices[i0].position);
                let p1 = Vec3::from_array(vertices[i1].position);
                let p2 = Vec3::from_array(vertices[i2].position);
                let face_n = (p1 - p0).cross(p2 - p0);
                accum[i0] += face_n;
                accum[i1] += face_n;
                accum[i2] += face_n;
            }
            for (v, acc) in vertices.iter_mut().zip(accum.into_iter()) {
                let n = acc.normalize_or_zero();
                v.normal = if n.length_squared() > 1e-8 {
                    n.to_array()
                } else {
                    [0.0, 1.0, 0.0]
                };
            }
        }

        let mut avg_rgb = Vec3::ZERO;
        let mut color_samples = 0usize;
        for r in &rows {
            if let Some(c) = r.rgb_linear {
                avg_rgb += Vec3::from_array(c);
                color_samples += 1;
            }
        }
        let mat = if color_samples > 0 {
            let c = avg_rgb / color_samples as f32;
            PbrMaterialAsset {
                name: "PlyMeshMaterial".into(),
                base_color: [c.x, c.y, c.z, 1.0],
                ..PbrMaterialAsset::default()
            }
        } else {
            PbrMaterialAsset {
                name: "PlyMeshMaterial".into(),
                ..PbrMaterialAsset::default()
            }
        };

        let (mut lod_indices, lod_thresholds) = build_lod_chain(&vertices, &indices);
        let (meshlets, meshlet_indices) = build_meshlets(&vertices, &lod_indices[0]);
        lod_indices[0] = meshlet_indices;
        let bounds = compute_bounds(&vertices);

        return Ok(SceneImport {
            meshes: vec![ImportedMesh {
                name: "PlyMesh".into(),
                geometry: GeometryBucket {
                    vertices,
                    lod_indices,
                    lod_thresholds,
                    meshlets,
                    bounds,
                },
                material_index: 0,
            }],
            splats: Vec::new(),
            materials: vec![mat],
            nodes: vec![ImportedNode {
                name: "PlyMesh".into(),
                transform: Transform::default(),
                parent: None,
                mesh_indices: vec![0],
                splat_indices: Vec::new(),
            }],
            lights: Vec::new(),
            animations: Vec::new(),
        });
    }

    // 3D Gaussian Splat / Point Cloud PLY path
    let mut min_p = Vec3::splat(f32::MAX);
    let mut max_p = Vec3::splat(f32::MIN);
    for r in &rows {
        let p = Vec3::from_array(r.pos);
        if p.is_finite() {
            min_p = min_p.min(p);
            max_p = max_p.max(p);
        }
    }
    let center = if min_p.x <= max_p.x {
        (min_p + max_p) * 0.5
    } else {
        Vec3::ZERO
    };
    let mut radius = 0.0_f32;
    for r in &rows {
        let p = Vec3::from_array(r.pos);
        if p.is_finite() {
            radius = radius.max((p - center).length());
        }
    }
    let adaptive_point_radius =
        ((radius * 2.0) / (rows.len().max(1) as f32).cbrt().max(1.0) * 0.45).clamp(0.004, 0.25);

    let mut splats = Vec::with_capacity(rows.len());
    let mut max_splat_r = adaptive_point_radius;
    for r in &rows {
        let p = Vec3::from_array(r.pos);
        if !p.is_finite() {
            continue;
        }
        let opacity = r.alpha.unwrap_or(1.0).clamp(0.0, 1.0);
        if opacity < 0.002 {
            continue;
        }
        let scale = r.scale.unwrap_or([adaptive_point_radius; 3]);
        max_splat_r = max_splat_r.max(scale[0].max(scale[1]).max(scale[2]));
        let rotation = r.rot_xyzw.unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let rgb = r.rgb_linear.unwrap_or_else(|| {
            if has_normals {
                [
                    srgb_to_linear(r.normal[0] * 0.5 + 0.5),
                    srgb_to_linear(r.normal[1] * 0.5 + 0.5),
                    srgb_to_linear(r.normal[2] * 0.5 + 0.5),
                ]
            } else {
                [0.52, 0.58, 0.68]
            }
        });
        splats.push(GaussianSplat {
            position_opacity: [p.x, p.y, p.z, opacity],
            scale_pad: [scale[0], scale[1], scale[2], 0.0],
            rotation,
            color: [rgb[0], rgb[1], rgb[2], 1.0],
        });
    }

    if splats.is_empty() {
        return Err(GltfError::PlyDecode(
            "PLY produced zero valid splats or triangles".into(),
        ));
    }

    let bounds = BoundingSphere {
        center,
        radius: (radius + max_splat_r).max(0.01),
    };

    Ok(SceneImport {
        meshes: Vec::new(),
        splats: vec![ImportedSplatCloud {
            name: if is_3dgs {
                "GaussianSplat".into()
            } else {
                "PointCloud".into()
            },
            splats,
            bounds,
            is_3dgs,
        }],
        materials: vec![PbrMaterialAsset::default()],
        nodes: vec![ImportedNode {
            name: if is_3dgs {
                "GaussianSplat".into()
            } else {
                "PointCloud".into()
            },
            transform: Transform::default(),
            parent: None,
            mesh_indices: Vec::new(),
            splat_indices: vec![0],
        }],
        lights: Vec::new(),
        animations: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "editor-inspection")]
    #[test]
    fn ascii_mesh_ply_triangulates_quad_and_generates_normals() {
        let ply = b"\
ply\n\
format ascii 1.0\n\
element vertex 4\n\
property float x\n\
property float y\n\
property float z\n\
element face 1\n\
property list uchar int vertex_indices\n\
end_header\n\
0 0 0\n\
1 0 0\n\
1 0 1\n\
0 0 1\n\
4 0 1 2 3\n";

        let summary = inspect_ply_summary(ply).unwrap();
        assert_eq!(summary.format, PlyFormat::Ascii);
        assert_eq!(summary.kind, PlyKind::Mesh);
        assert_eq!(summary.vertex_count, 4);
        assert_eq!(summary.face_count, 1);

        let imported = load_ply_bytes(ply).unwrap();
        assert_eq!(imported.meshes.len(), 1);
        assert!(imported.splats.is_empty());
        assert_eq!(imported.meshes[0].geometry.vertices.len(), 4);
        assert_eq!(imported.meshes[0].geometry.lod_indices[0].len(), 6);
    }

    #[test]
    fn binary_le_mesh_with_extra_properties_decodes() {
        let header = "ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nproperty float mixamorig:Hips\nelement face 1\nproperty list uchar uint vertex_indices\nend_header\n";
        let mut bytes = header.as_bytes().to_vec();
        let verts = [
            [0.0_f32, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5],
            [1.0_f32, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5],
            [0.0_f32, 0.0, 1.0, 0.0, 1.0, 0.0, 0.5],
        ];
        for v in verts {
            for f in v {
                bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
        bytes.push(3u8);
        for i in 0..3u32 {
            bytes.extend_from_slice(&i.to_le_bytes());
        }

        let imported = load_ply_bytes(&bytes).unwrap();
        assert_eq!(imported.meshes.len(), 1);
        assert_eq!(imported.meshes[0].geometry.vertices.len(), 3);
        assert_eq!(imported.meshes[0].geometry.lod_indices[0].len(), 3);
    }

    #[cfg(feature = "editor-inspection")]
    #[test]
    fn binary_be_gaussian_splat_decodes_sh_opacity_scale_rot() {
        let header = "ply\nformat binary_big_endian 1.0\nelement vertex 2\nproperty float x\nproperty float y\nproperty float z\nproperty float f_dc_0\nproperty float f_dc_1\nproperty float f_dc_2\nproperty float opacity\nproperty float scale_0\nproperty float scale_1\nproperty float scale_2\nproperty float rot_0\nproperty float rot_1\nproperty float rot_2\nproperty float rot_3\nend_header\n";
        let mut bytes = header.as_bytes().to_vec();
        let splat0 = [
            1.0_f32, 2.0, 3.0, 0.0, 0.0, 0.0, 0.0, -2.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0,
        ];
        let splat1 = [
            -1.0_f32, 0.0, 0.5, 1.0, -1.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.70710677, 0.0, 0.70710677,
            0.0,
        ];
        for row in [splat0, splat1] {
            for f in row {
                bytes.extend_from_slice(&f.to_be_bytes());
            }
        }

        let summary = inspect_ply_summary(&bytes).unwrap();
        assert_eq!(summary.kind, PlyKind::GaussianSplat);
        assert!(summary.is_gaussian_splat);

        let imported = load_ply_bytes(&bytes).unwrap();
        assert!(imported.meshes.is_empty());
        assert_eq!(imported.splats.len(), 1);
        assert!(imported.splats[0].is_3dgs);
        assert_eq!(imported.splats[0].splats.len(), 2);

        let s0 = imported.splats[0].splats[0];
        assert!((s0.position_opacity[0] - 1.0).abs() < 1e-5);
        assert!((s0.position_opacity[3] - 0.5).abs() < 1e-5);
        assert!((s0.scale_pad[0] - (-2.0_f32).exp()).abs() < 1e-5);
        assert!((s0.rotation[3] - 1.0).abs() < 1e-5);
    }

    #[cfg(feature = "editor-inspection")]
    #[test]
    fn ascii_point_cloud_synthesizes_adaptive_splats() {
        let ply = b"\
ply\n\
format ascii 1.0\n\
element vertex 2\n\
property float x\n\
property float y\n\
property float z\n\
property uchar red\n\
property uchar green\n\
property uchar blue\n\
end_header\n\
0 0 0 255 0 0\n\
2 0 0 0 255 0\n";

        let summary = inspect_ply_summary(ply).unwrap();
        assert_eq!(summary.kind, PlyKind::PointCloud);

        let imported = load_ply_bytes(ply).unwrap();
        assert_eq!(imported.splats.len(), 1);
        assert!(!imported.splats[0].is_3dgs);
        assert_eq!(imported.splats[0].splats.len(), 2);
        assert!(imported.splats[0].splats[0].color[0] > 0.9);
        assert!(imported.splats[0].splats[1].color[1] > 0.9);
    }
}
