//! 场景方块资源包：扫描 meta.json / model.glb 或 texture.png，安装模拟 catalog，并提供表现侧注册表

mod glb;
mod load;
mod meta;
mod mipmaps;
mod registry;
/// 加载世界纹理的加权花色图集。
pub(crate) mod variant_atlas;

#[cfg(all(feature = "native-tools", not(target_arch = "wasm32")))]
pub mod bake_icons;

pub use glb::{
    FactoryGltfPart, SceneGltfHandles, load_collision_triangles, load_factory_glb, load_scene_glb,
};
pub use load::load_global_scene_blocks;
pub(crate) use load::prepare_scene_packs;
pub use registry::{SceneBlockPresentation, SceneBlockRegistry};

/// 从磁盘加载预烘焙 icon.png（UI 用线性采样）
pub fn load_icon_png(
    path: &std::path::Path,
    images: &mut bevy::prelude::Assets<bevy::prelude::Image>,
) -> Option<bevy::prelude::Handle<bevy::prelude::Image>> {
    load_png_with_sampler(
        path,
        images,
        bevy::image::ImageSamplerDescriptor::linear(),
        true,
    )
}

/// 载入方块颜色贴图，近处保留像素边缘，远处采样缩小级别。
pub fn load_block_texture_png(
    path: &std::path::Path,
    images: &mut bevy::prelude::Assets<bevy::prelude::Image>,
) -> Option<bevy::prelude::Handle<bevy::prelude::Image>> {
    let mut image = read_png(path, true)?;
    mipmaps::build_mip_chain(&mut image);
    image.sampler = bevy::image::ImageSampler::Descriptor(block_sampler("block_texture"));
    Some(images.add(image))
}

/// 读取连接图集并把缩小级别限制在格子的像素扩边内。
pub(crate) fn read_connected_texture_atlas(
    path: &std::path::Path,
) -> Result<bevy::prelude::Image, String> {
    use crate::game::world::rendering::connected_texture::{ATLAS_COLUMNS, ATLAS_PADDING};
    use bevy::image::{ImageAddressMode, ImageSampler};

    let mut image = read_png(path, true)
        .ok_or_else(|| format!("{}: unreadable connected texture atlas", path.display()))?;
    let (width, height) = (image.width(), image.height());
    if width != height
        || !width.is_multiple_of(ATLAS_COLUMNS)
        || width / ATLAS_COLUMNS <= 2 * ATLAS_PADDING
        || width > 4096
    {
        return Err(format!(
            "{}: connected texture atlas needs 8 × 8 equal padded tiles",
            path.display()
        ));
    }
    let last_level = (width / ATLAS_COLUMNS)
        .trailing_zeros()
        .min(ATLAS_PADDING.trailing_zeros());
    mipmaps::build_mip_chain_to(&mut image, last_level);
    image.sampler = ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        lod_max_clamp: last_level as f32,
        ..block_sampler("connected_texture")
    });
    Ok(image)
}

/// 载入线性法线贴图，缩小过滤以避免细节在远处闪烁。
pub fn load_block_normal_png(
    path: &std::path::Path,
    images: &mut bevy::prelude::Assets<bevy::prelude::Image>,
) -> Option<bevy::prelude::Handle<bevy::prelude::Image>> {
    let mut image = read_png(path, false)?;
    mipmaps::build_mip_chain(&mut image);
    image.sampler = bevy::image::ImageSampler::Descriptor(block_sampler("block_normal"));
    Some(images.add(image))
}

/// 世界贴图放大用最近点，缩小时在 mip 之间平滑过渡。
fn block_sampler(label: &str) -> bevy::image::ImageSamplerDescriptor {
    use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSamplerDescriptor};

    ImageSamplerDescriptor {
        label: Some(label.into()),
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::default()
    }
}

/// 载入按 UI 采样的单级 PNG。
fn load_png_with_sampler(
    path: &std::path::Path,
    images: &mut bevy::prelude::Assets<bevy::prelude::Image>,
    sampler: bevy::image::ImageSamplerDescriptor,
    is_srgb: bool,
) -> Option<bevy::prelude::Handle<bevy::prelude::Image>> {
    let mut image = read_png(path, is_srgb)?;
    image.sampler = bevy::image::ImageSampler::Descriptor(sampler);
    Some(images.add(image))
}

/// 通过资源读取层统一解码不同平台上的 PNG。
fn read_png(path: &std::path::Path, is_srgb: bool) -> Option<bevy::prelude::Image> {
    use bevy::asset::RenderAssetUsages;
    use bevy::prelude::*;

    let bytes = crate::shared::asset_io::read_bytes(path).ok()?;
    Image::from_buffer(
        &bytes,
        bevy::image::ImageType::Format(bevy::image::ImageFormat::Png),
        bevy::image::CompressedImageFormats::NONE,
        is_srgb,
        bevy::image::ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .ok()
}
