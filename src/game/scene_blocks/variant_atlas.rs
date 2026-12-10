//! 把独立 PNG 合成世界纹理图集，让一个区块里的不同花色共用材质。

use std::path::Path;

use bevy::{image::ImageSampler, prelude::*};
use image::RgbaImage;

use crate::game::world::rendering::world_texture::{TextureVariant, atlas_cell};
use crate::shared::asset_io;

/// 成对加载颜色和可选法线，任一图集失败时调用方可以完整回退。
pub(crate) fn read_variant_textures(
    dir: &Path,
    variants: &[TextureVariant],
    grid: UVec2,
    normal: Option<&Path>,
) -> Result<(Image, Option<Image>), String> {
    let color = read_variant_atlas(dir, variants, grid, None)?;
    let normal = normal
        .map(|path| read_variant_atlas(dir, variants, grid, Some(path)))
        .transpose()?;
    Ok((color, normal))
}

/// 加载颜色变体，或为每个花色复用同一张线性法线图。
fn read_variant_atlas(
    dir: &Path,
    variants: &[TextureVariant],
    grid: UVec2,
    normal: Option<&Path>,
) -> Result<Image, String> {
    let read = |path: &Path| -> Result<RgbaImage, String> {
        let bytes = asset_io::read_bytes(path)?;
        let mut reader =
            image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096 / grid.x);
        limits.max_image_height = Some(4096 / grid.y);
        reader.limits(limits);
        reader
            .decode()
            .map(|image| image.into_rgba8())
            .map_err(|e| format!("{}: {e}", path.display()))
    };
    let first = read(normal.unwrap_or(&dir.join(&variants[0].texture)))?;
    let (w, h) = first.dimensions();
    let mut atlas = RgbaImage::new(w * grid.x, h * grid.y);
    for (index, variant) in variants.iter().enumerate() {
        let tile;
        let pixels = if index == 0 || normal.is_some() {
            &first
        } else {
            let path = dir.join(&variant.texture);
            tile = read(&path)?;
            if tile.dimensions() != (w, h) {
                return Err(format!(
                    "{}: expected a {w} × {h} world texture variant",
                    path.display()
                ));
            }
            &tile
        };
        let [x, y] = (atlas_cell(index as u32, grid) * UVec2::new(w, h)).to_array();
        image::imageops::replace(&mut atlas, pixels, i64::from(x), i64::from(y));
    }
    let mut image = Image::from_dynamic(atlas.into(), normal.is_none(), default());
    // 只生成每个花色边界仍落在整数像素上的级别，避免远处串色。
    let last_level = w.trailing_zeros().min(h.trailing_zeros());
    super::mipmaps::build_mip_chain_to(&mut image, last_level);
    image.sampler = ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
        lod_max_clamp: last_level as f32,
        ..super::block_sampler("world_texture_variants")
    });
    Ok(image)
}
