use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// 程序化方块纹理的边长。
pub const SIZE: u32 = 32;

/// 逐像素生成可重复平铺的方块纹理。
pub fn from_fn(pixel: impl Fn(u32, u32) -> [u8; 3]) -> Image {
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);

    for y in 0..SIZE {
        for x in 0..SIZE {
            let [r, g, b] = pixel(x, y);
            data.extend_from_slice(&[r, g, b, 255]);
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.set_address_mode(ImageAddressMode::Repeat);
    image.sampler = ImageSampler::Descriptor(sampler);
    image
}

/// 从平台中心向边缘渐变。
pub fn platform_pixel(x: u32, y: u32) -> [u8; 3] {
    let center = (SIZE as f32 - 1.0) * 0.5;
    let dx = (x as f32 - center) / center.max(1.0);
    let dy = (y as f32 - center) / center.max(1.0);
    let t = (dx * dx + dy * dy).sqrt().clamp(0.0, 1.0);
    if t <= 0.60 {
        [110, 180, 216]
    } else {
        let edge_t = ((t - 0.60) / 0.40).clamp(0.0, 1.0);
        lerp_rgb([110, 180, 216], [84, 141, 185], edge_t)
    }
}

/// MC 白桦木：浅奶油底 + 细竖纹
pub fn birch_wood_pixel(x: u32, y: u32) -> [u8; 3] {
    let noise = texture_noise(x, y, 307);
    let grain = ((x * 3 + noise as u32 / 22) % 11) < 3;
    let knot = ((x * 13 + y * 17 + 41) % 47) < 2;
    if knot {
        shade([168, 148, 110], noise, -18)
    } else if grain {
        shade([214, 198, 158], noise, -14)
    } else {
        shade([232, 220, 186], noise, 12)
    }
}

/// MC 缺失贴图：洋红 / 黑 2×2 交替
pub fn missing_texture_pixel(x: u32, y: u32) -> [u8; 3] {
    let cell = SIZE / 2;
    if ((x / cell) + (y / cell)) % 2 == 0 {
        [255, 0, 255]
    } else {
        [0, 0, 0]
    }
}

/// 缺失贴图 Image（Nearest + Repeat，避免糊成粉灰）
pub fn missing_texture_image() -> Image {
    let mut image = from_fn(missing_texture_pixel);
    let sampler = image.sampler.get_or_init_descriptor();
    sampler.label = Some("missing_texture".into());
    sampler.set_filter(bevy::image::ImageFilterMode::Nearest);
    image
}

/// 在两个颜色之间按通道插值。
fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// 根据坐标和种子生成稳定的噪声值。
fn texture_noise(x: u32, y: u32, seed: u32) -> u8 {
    let mut value = x
        .wrapping_mul(73_856_093)
        .wrapping_add(y.wrapping_mul(19_349_663))
        .wrapping_add(seed.wrapping_mul(83_492_791));
    value ^= value >> 13;
    value = value.wrapping_mul(1_274_126_177);
    ((value ^ (value >> 16)) & 0xff) as u8
}

/// 按噪声统一调整三个颜色通道的亮度。
fn shade(base: [u8; 3], noise: u8, amount: i16) -> [u8; 3] {
    let delta = (noise as i16 - 128) * amount / 128;
    base.map(|value| (value as i16 + delta).clamp(0, 255) as u8)
}
