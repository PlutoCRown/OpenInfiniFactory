//! 为世界材质生成缩小级别，保留近处纹理并压低远处高频噪声。

use bevy::prelude::Image;
use bevy::render::render_resource::TextureFormat;

/// 对颜色在线性空间求平均，对法线及参数贴图直接过滤数据。
pub(super) fn build_mip_chain(image: &mut Image) {
    build_mip_chain_to(image, u32::MAX);
}

/// 生成链接图集允许的级数，后续级数会把不同面片混在一起。
pub(super) fn build_mip_chain_to(image: &mut Image, last_level: u32) {
    let format = image.texture_descriptor.format;
    let channels = match format {
        TextureFormat::R8Unorm => 1,
        TextureFormat::Rg8Unorm => 2,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => 4,
        _ => return,
    };
    let size = image.texture_descriptor.size;
    let Some(pixels) = image.data.as_mut() else {
        return;
    };
    let (mut width, mut height) = (size.width as usize, size.height as usize);
    if size.depth_or_array_layers != 1 || pixels.len() != width * height * channels {
        return;
    }
    let srgb = format == TextureFormat::Rgba8UnormSrgb;
    let decode: [f32; 256] = std::array::from_fn(|i| {
        let value = i as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    let mut offset = 0;
    while (width > 1 || height > 1) && image.texture_descriptor.mip_level_count <= last_level {
        let (next_width, next_height) = ((width / 2).max(1), (height / 2).max(1));
        let next_offset = pixels.len();
        pixels.reserve(next_width * next_height * channels);
        for y in 0..next_height {
            let rows = y * height / next_height..(y + 1) * height / next_height;
            for x in 0..next_width {
                let cols = x * width / next_width..(x + 1) * width / next_width;
                let count = (rows.len() * cols.len()) as f32;
                let mut sum = [0.0; 4];
                for row in rows.clone() {
                    for col in cols.clone() {
                        let start = offset + (row * width + col) * channels;
                        for (channel, value) in pixels[start..start + channels].iter().enumerate() {
                            sum[channel] += if srgb && channel < 3 {
                                decode[*value as usize]
                            } else {
                                f32::from(*value) / 255.0
                            };
                        }
                    }
                }
                for (channel, sum) in sum.into_iter().take(channels).enumerate() {
                    let value = sum / count;
                    let encoded = if srgb && channel < 3 {
                        if value <= 0.0031308 {
                            12.92 * value
                        } else {
                            1.055 * value.powf(1.0 / 2.4) - 0.055
                        }
                    } else {
                        value
                    };
                    pixels.push((encoded * 255.0).round() as u8);
                }
            }
        }
        offset = next_offset;
        width = next_width;
        height = next_height;
        image.texture_descriptor.mip_level_count += 1;
    }
}
