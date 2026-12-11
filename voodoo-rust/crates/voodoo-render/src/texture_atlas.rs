use std::collections::BTreeMap;

/// A decoded texture image identified by its project-relative asset path.
#[derive(Debug, Clone)]
pub struct AtlasImage {
    pub key: String,
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGBA8 pixels.
    pub rgba8: Vec<u8>,
}

/// UV rectangle for the non-padded image region: [u, v, width, height].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasRegion {
    pub uv_rect: [f32; 4],
}

/// CPU-built RGBA8 atlas. All source images are copied with a two-pixel edge gutter
/// so bilinear filtering cannot bleed neighboring materials into one another.
#[derive(Debug, Clone)]
pub struct PackedTextureAtlas {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    pub regions: BTreeMap<String, AtlasRegion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtlasBuildError {
    InvalidDimensions,
    InvalidPixelData,
    DuplicateKey,
    ExceedsMaximumDimension,
}

impl std::fmt::Display for AtlasBuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDimensions => f.write_str("texture atlas image dimensions must be non-zero"),
            Self::InvalidPixelData => f.write_str("texture atlas image must contain width * height * 4 RGBA bytes"),
            Self::DuplicateKey => f.write_str("texture atlas image keys must be unique"),
            Self::ExceedsMaximumDimension => f.write_str("texture atlas exceeds the configured maximum dimension"),
        }
    }
}

impl std::error::Error for AtlasBuildError {}

const GUTTER: u32 = 2;

/// Packs decoded images into one power-of-two atlas without rescaling source pixels.
/// The atlas is bounded by max_dimension and reports overflow instead of silently
/// degrading texture resolution.
pub fn build_texture_atlas(
    images: &[AtlasImage],
    max_dimension: u32,
) -> Result<PackedTextureAtlas, AtlasBuildError> {
    let requested_max = max_dimension.max(1).min(8192);
    let max_dimension = 1_u32 << (31 - requested_max.leading_zeros());
    if images.is_empty() {
        return Ok(PackedTextureAtlas {
            width: 1,
            height: 1,
            rgba8: vec![255; 4],
            regions: BTreeMap::new(),
        });
    }

    let mut seen = BTreeMap::new();
    let mut order = Vec::with_capacity(images.len());
    let mut area = 0_u64;
    let mut widest = 1_u32;
    for (index, image) in images.iter().enumerate() {
        if image.width == 0 || image.height == 0 {
            return Err(AtlasBuildError::InvalidDimensions);
        }
        let expected = image.width as u64 * image.height as u64 * 4;
        if expected != image.rgba8.len() as u64 {
            return Err(AtlasBuildError::InvalidPixelData);
        }
        if seen.insert(image.key.as_str(), ()).is_some() {
            return Err(AtlasBuildError::DuplicateKey);
        }
        let outer_width = image.width.saturating_add(GUTTER * 2);
        let outer_height = image.height.saturating_add(GUTTER * 2);
        if outer_width > max_dimension || outer_height > max_dimension {
            return Err(AtlasBuildError::ExceedsMaximumDimension);
        }
        widest = widest.max(outer_width);
        area = area.saturating_add(outer_width as u64 * outer_height as u64);
        order.push(index);
    }

    order.sort_by_key(|&index| {
        let image = &images[index];
        (std::cmp::Reverse(image.height), std::cmp::Reverse(image.width))
    });

    let area_width = (area as f64).sqrt().ceil() as u32;
    let requested_width = widest.max(area_width).next_power_of_two();
    let atlas_width = requested_width.min(max_dimension.next_power_of_two().min(max_dimension));
    if atlas_width < widest {
        return Err(AtlasBuildError::ExceedsMaximumDimension);
    }

    let mut placements = vec![(0_u32, 0_u32); images.len()];
    let mut x = 0_u32;
    let mut y = 0_u32;
    let mut row_height = 0_u32;
    let mut used_width = 0_u32;
    let mut used_height = 0_u32;

    for index in order {
        let image = &images[index];
        let outer_width = image.width + GUTTER * 2;
        let outer_height = image.height + GUTTER * 2;
        if x + outer_width > atlas_width {
            x = 0;
            y = y.saturating_add(row_height);
            row_height = 0;
        }
        if y + outer_height > max_dimension {
            return Err(AtlasBuildError::ExceedsMaximumDimension);
        }
        placements[index] = (x, y);
        x += outer_width;
        row_height = row_height.max(outer_height);
        used_width = used_width.max(x);
        used_height = used_height.max(y + outer_height);
    }

    let width = used_width.max(1).next_power_of_two();
    let height = used_height.max(1).next_power_of_two();
    if width > max_dimension || height > max_dimension {
        return Err(AtlasBuildError::ExceedsMaximumDimension);
    }

    let pixel_count = width as usize * height as usize;
    let mut rgba8 = vec![255_u8; pixel_count * 4];
    let mut regions = BTreeMap::new();

    for (index, image) in images.iter().enumerate() {
        let (outer_x, outer_y) = placements[index];
        for gutter_y in 0..(image.height + GUTTER * 2) {
            let source_y = gutter_y.saturating_sub(GUTTER).min(image.height - 1);
            for gutter_x in 0..(image.width + GUTTER * 2) {
                let source_x = gutter_x.saturating_sub(GUTTER).min(image.width - 1);
                let source_offset = ((source_y * image.width + source_x) * 4) as usize;
                let target_x = outer_x + gutter_x;
                let target_y = outer_y + gutter_y;
                let target_offset = ((target_y * width + target_x) * 4) as usize;
                rgba8[target_offset..target_offset + 4]
                    .copy_from_slice(&image.rgba8[source_offset..source_offset + 4]);
            }
        }

        regions.insert(
            image.key.clone(),
            AtlasRegion {
                uv_rect: [
                    (outer_x + GUTTER) as f32 / width as f32,
                    (outer_y + GUTTER) as f32 / height as f32,
                    image.width as f32 / width as f32,
                    image.height as f32 / height as f32,
                ],
            },
        );
    }

    Ok(PackedTextureAtlas {
        width,
        height,
        rgba8,
        regions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_images_and_preserves_pixel_data() {
        let atlas = build_texture_atlas(
            &[
                AtlasImage {
                    key: "red".into(),
                    width: 2,
                    height: 2,
                    rgba8: vec![255, 0, 0, 255].repeat(4),
                },
                AtlasImage {
                    key: "green".into(),
                    width: 1,
                    height: 1,
                    rgba8: vec![0, 255, 0, 255],
                },
            ],
            32,
        )
        .expect("small images should fit");

        assert!(atlas.width.is_power_of_two());
        assert!(atlas.height.is_power_of_two());
        assert!(atlas.regions.contains_key("red"));
        assert!(atlas.regions.contains_key("green"));

        let red = atlas.regions["red"].uv_rect;
        let x = (red[0] * atlas.width as f32) as u32;
        let y = (red[1] * atlas.height as f32) as u32;
        let offset = ((y * atlas.width + x) * 4) as usize;
        assert_eq!(&atlas.rgba8[offset..offset + 4], &[255, 0, 0, 255]);
    }

    #[test]
    fn rejects_invalid_rgba_payload() {
        let result = build_texture_atlas(
            &[AtlasImage {
                key: "broken".into(),
                width: 2,
                height: 2,
                rgba8: vec![0; 4],
            }],
            32,
        );
        assert!(matches!(result, Err(AtlasBuildError::InvalidPixelData)));
    }

    #[test]
    fn empty_atlas_has_white_fallback_pixel() {
        let atlas = build_texture_atlas(&[], 32).expect("empty atlas is valid");
        assert_eq!((atlas.width, atlas.height), (1, 1));
        assert_eq!(atlas.rgba8, vec![255; 4]);
        assert!(atlas.regions.is_empty());
    }
}
