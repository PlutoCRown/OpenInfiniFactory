//! 天空盒：存档贴图优先，否则给游玩相机提供分层天气和远景雾。

use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::light::Skybox;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureViewDescriptor, TextureViewDimension};

use super::view_layers::ProceduralSky;
use crate::game::cameras::{GameplayCamera, MENU_CLEAR};
use crate::shared::config::GameConfig;
use crate::shared::persistent_storage;
use crate::shared::save::{PuzzleLighting, SaveSlot, SaveState, SkyPreset};
use crate::shared::save_format::SKYBOX_FILE;

/// 当前已应用到相机的贴图天空（puzzle 名）
#[derive(Default)]
pub(super) struct AppliedImageSkybox {
    puzzle: Option<String>,
    source: Option<Arc<[u8]>>,
    camera: Option<Entity>,
    enabled: Option<bool>,
    preset: Option<SkyPreset>,
}

/// 存档贴图优先；关闭天空或贴图可用时移除程序化天气和配套远景雾。
pub(super) fn sync_skybox(
    save_state: Res<SaveState>,
    config: Res<GameConfig>,
    lighting: Res<PuzzleLighting>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
    mut cameras: Query<(Entity, &mut Camera), With<GameplayCamera>>,
    mut applied: Local<AppliedImageSkybox>,
) {
    let puzzle = save_state.current.as_ref().map(|slot| slot.puzzle.as_str());
    let want_sky = config.skybox_enabled;

    if config.is_changed() {
        let clear = if want_sky { Color::BLACK } else { MENU_CLEAR };
        for (_, mut camera) in &mut cameras {
            camera.clear_color = ClearColorConfig::Custom(clear);
        }
    }
    let Ok((camera, _)) = cameras.single() else {
        *applied = AppliedImageSkybox::default();
        return;
    };
    let source = puzzle
        .filter(|_| want_sky && lighting.sky_preset.is_none())
        .and_then(|name| {
            persistent_storage::read_save_asset(&SaveSlot::puzzle(name).storage_path(), SKYBOX_FILE)
        });
    let same_source = match (&applied.source, &source) {
        (Some(old), Some(new)) => Arc::ptr_eq(old, new),
        (None, None) => true,
        _ => false,
    };
    if applied.camera == Some(camera)
        && applied.enabled == Some(want_sky)
        && applied.puzzle.as_deref() == puzzle
        && applied.preset == lighting.sky_preset
        && same_source
    {
        return;
    }
    // 失败也记录输入身份，内容更新前不逐帧重试损坏图片。
    *applied = AppliedImageSkybox {
        camera: Some(camera),
        enabled: Some(want_sky),
        puzzle: puzzle.map(str::to_owned),
        source,
        preset: lighting.sky_preset,
    };
    let mut target = commands.entity(camera);
    if let Some(bytes) = &applied.source {
        match horizontal_cross_png_to_cubemap(bytes) {
            Ok(image) => {
                target
                    .remove::<(ProceduralSky, DistanceFog)>()
                    .insert(Skybox {
                        image: Some(images.add(image)),
                        brightness: super::lighting::image_skybox_brightness(&lighting),
                        ..default()
                    });
                return;
            }
            Err(err) => warn!("skybox.png load failed: {err}"),
        }
    }
    target.remove::<Skybox>();
    if !want_sky {
        target.remove::<(ProceduralSky, DistanceFog)>();
        return;
    }
    target.insert(ProceduralSky::from_lighting(&lighting));
    if lighting.sky_preset.unwrap_or_default() == SkyPreset::Clouds {
        target.insert(DistanceFog {
            color: Color::linear_rgba(0.29, 0.53, 0.80, 0.84),
            directional_light_color: Color::NONE,
            falloff: FogFalloff::Linear {
                start: 28.0,
                end: 150.0,
            },
            ..default()
        });
    } else {
        target.remove::<DistanceFog>();
    }
}

/// 水平十字 PNG（4×3）→ 竖直六面立方体贴图 Image
fn horizontal_cross_png_to_cubemap(png_bytes: &[u8]) -> Result<Image, String> {
    let rgba = image::load_from_memory(png_bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    if width % 4 != 0 || height % 3 != 0 || width / 4 != height / 3 {
        return Err(format!(
            "expected 4×3 horizontal cross cubemap, got {width}×{height}"
        ));
    }
    let face = width / 4;
    // 十字格 (col, row)：中行 -X +Z +X -Z；上 +Y；下 -Y
    // 竖直堆叠顺序：+X -X +Y -Y +Z -Z（Bevy / wgpu）
    let faces = [(2u32, 1), (0, 1), (1, 0), (1, 2), (1, 1), (3, 1)];
    let mut stacked = image::RgbaImage::new(face, face * 6);
    for (layer, &(col, row)) in faces.iter().enumerate() {
        let x0 = col * face;
        let y0 = row * face;
        for y in 0..face {
            for x in 0..face {
                stacked.put_pixel(x, layer as u32 * face + y, *rgba.get_pixel(x0 + x, y0 + y));
            }
        }
    }

    let mut image = Image::from_dynamic(
        image::DynamicImage::ImageRgba8(stacked),
        true,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
        .reinterpret_stacked_2d_as_array(6)
        .map_err(|e| format!("{e:?}"))?;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    Ok(image)
}
