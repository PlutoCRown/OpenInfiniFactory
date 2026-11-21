//! 把独立 PNG 合成世界纹理图集，让一个区块里的不同花色共用材质。

use std::path::Path;

use bevy::{image::ImageSampler, prelude::*};
use image::RgbaImage;

use crate::game::world::rendering::world_texture::TextureVariant;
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
        let x = index as u32 % grid.x * w;
        let y = index as u32 / grid.x * h;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::persistent_storage::write_ephemeral_save;

    /// 用关卡资源读取入口验证颜色缩小级别、共享法线和尺寸不一致的错误。
    #[test]
    fn variant_textures_preserve_pixels_and_separate_mips() {
        let save = "test-world-texture-atlas";
        let dir = asset_io::save_directory(save);
        let write = |name, w, color| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            let texture = RgbaImage::from_pixel(w, 2, image::Rgba(color));
            texture
                .write_to(&mut bytes, image::ImageFormat::Png)
                .unwrap();
            write_ephemeral_save(save, name, bytes.get_ref());
        };
        let red = [255, 0, 0, 255];
        let green = [0, 255, 0, 255];
        let normal = [128, 128, 255, 255];
        write("red.png", 2, red);
        write("green.png", 2, green);
        write("normal.png", 2, normal);
        let variants: Vec<TextureVariant> = serde_json::from_str(
            r#"[{"texture":"red.png","weight":1},{"texture":"green.png","weight":1}]"#,
        )
        .unwrap();
        let grid = UVec2::new(2, 1);
        let (color, normals) =
            read_variant_textures(&dir, &variants, grid, Some(&dir.join("normal.png"))).unwrap();
        assert_eq!((color.width(), color.height()), (4, 2));
        assert_eq!(color.texture_descriptor.mip_level_count, 2);
        assert_eq!(&color.data.unwrap()[32..], [red, green].concat());
        assert!(
            normals
                .unwrap()
                .data
                .unwrap()
                .chunks_exact(4)
                .all(|p| p == normal)
        );
        write("green.png", 3, green);
        assert!(read_variant_textures(&dir, &variants, grid, None).is_err());
    }
}
