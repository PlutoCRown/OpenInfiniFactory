//! 将会话的关卡光照同步到灯光、环境反射和天空。

use super::components::GameplayScene;
use super::procedural_sky::ProceduralSky;
use super::style::RenderStyleProfile;
use crate::game::cameras::GameplayCamera;
use crate::shared::config::GameConfig;
use crate::shared::save::PuzzleLighting;
use bevy::asset::RenderAssetUsages;
use bevy::light::{AmbientLight, EnvironmentMapLight, Skybox};
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDataOrder, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::render::view::ColorGrading;

/// 贴图天空亮度为零时使用统一默认值。
pub(super) fn image_skybox_brightness(lighting: &PuzzleLighting) -> f32 {
    if lighting.skybox_brightness > 0.0 {
        lighting.skybox_brightness
    } else {
        1000.0
    }
}

/// Bevy 沿局部 -Z 投光，令局部 +Z 与天空太阳方向一致。
pub fn transform_for_sun_direction(dir: Option<Vec3>) -> Transform {
    Transform::from_rotation(Quat::from_rotation_arc(
        Vec3::Z,
        resolved_sun_direction(dir),
    ))
}

/// 获取从场景指向太阳的单位向量，默认从斜上方照亮工作面。
pub fn resolved_sun_direction(dir: Option<Vec3>) -> Vec3 {
    dir.and_then(Vec3::try_normalize)
        .unwrap_or_else(|| Vec3::new(-0.78, 0.94, 0.34).normalize())
}

/// 将均匀补光限定在游玩相机，方向性的环境漫反射由探针提供。
pub(crate) fn gameplay_ambient_light(lighting: &PuzzleLighting) -> AmbientLight {
    AmbientLight {
        color: lighting.ambient_color,
        brightness: lighting.ambient_brightness
            * RenderStyleProfile::resolve(lighting.render_style).ambient_scale,
        ..default()
    }
}

/// 利用现有 IBL 采样提供冷色顶部和暖色地面反射，随粗糙度扩大高光。
pub fn environment_map_light(
    images: &mut Assets<Image>,
    lighting: &PuzzleLighting,
) -> EnvironmentMapLight {
    let mut light = EnvironmentMapLight::hemispherical_gradient(
        images,
        Color::linear_rgb(0.39, 0.46, 0.55),
        Color::linear_rgb(0.19, 0.22, 0.27),
        Color::linear_rgb(0.075, 0.063, 0.055),
    );
    light.specular_map = images.add(specular_environment());
    sync_environment(&mut light, lighting);
    light
}

/// 生成低分辨率立方体与预模糊 mip，给光滑金属保留清楚的反射形状。
fn specular_environment() -> Image {
    const SIZE: u32 = 32;
    const LEVELS: u32 = SIZE.ilog2() + 1;
    let mut image = Image::new_uninit(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data_order = TextureDataOrder::LayerMajor;
    image.texture_descriptor.mip_level_count = LEVELS;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    let mut pixels = Vec::new();
    for face in 0..6 {
        for level in 0..LEVELS {
            let extent = SIZE >> level;
            let blur = level as f32 / (LEVELS - 1) as f32;
            for y in 0..extent {
                for x in 0..extent {
                    let u = (x as f32 + 0.5) * 2.0 / extent as f32 - 1.0;
                    let v = (y as f32 + 0.5) * 2.0 / extent as f32 - 1.0;
                    let dir = match face {
                        0 => Vec3::new(1.0, -v, -u),
                        1 => Vec3::new(-1.0, -v, u),
                        2 => Vec3::new(u, 1.0, v),
                        3 => Vec3::new(u, -1.0, -v),
                        4 => Vec3::new(u, -v, 1.0),
                        _ => Vec3::new(-u, -v, -1.0),
                    }
                    .normalize();
                    let sky = (0.5 + 0.5 * dir.y).powi(2);
                    let mut rgb =
                        Vec3::new(0.075, 0.063, 0.055).lerp(Vec3::new(0.38, 0.48, 0.63), sky);
                    let axis = Vec3::new(-0.65, 0.7, 0.28).normalize();
                    let shoulder = dir.dot(axis).max(0.0).powf(18.0 - 15.0 * blur);
                    rgb += Vec3::new(0.55, 0.47, 0.34) * shoulder;
                    rgb = rgb.lerp(Vec3::new(0.24, 0.26, 0.29), blur);
                    pixels.extend(
                        rgb.to_array()
                            .map(|channel| (channel * 255.0).round() as u8),
                    );
                    pixels.push(255);
                }
            }
        }
    }
    image.data = Some(pixels);
    image
}

/// 环境反射跟随关卡补光，零补光时不额外抬亮暗面。
fn sync_environment(env: &mut EnvironmentMapLight, lighting: &PuzzleLighting) {
    env.intensity = lighting.ambient_brightness
        * RenderStyleProfile::resolve(lighting.render_style).reflection_scale;
}

/// 把 PuzzleLighting 同步到平行光、环境光、贴图天空亮度与程序化天空
pub(super) fn sync_puzzle_lighting(
    lighting: Res<PuzzleLighting>,
    config: Res<GameConfig>,
    mut lights: Query<(&mut Transform, &mut DirectionalLight), With<GameplayScene>>,
    mut skyboxes: Query<&mut Skybox, With<GameplayCamera>>,
    mut env_maps: Query<&mut EnvironmentMapLight, With<GameplayCamera>>,
    mut procedural_skies: Query<&mut ProceduralSky>,
    mut grading: Query<&mut ColorGrading, With<GameplayCamera>>,
    mut ambients: Query<&mut AmbientLight, With<GameplayCamera>>,
) {
    if !lighting.is_changed() && !config.is_changed() {
        return;
    }
    let tf = transform_for_sun_direction(lighting.direction);
    for (mut light_tf, mut light) in &mut lights {
        *light_tf = tf;
        light.illuminance = lighting.illuminance;
        light.color = lighting.color;
        light.shadow_maps_enabled = config.shadows_enabled;
    }
    for mut skybox in &mut skyboxes {
        skybox.brightness = image_skybox_brightness(&lighting);
    }
    for mut env in &mut env_maps {
        sync_environment(&mut env, &lighting);
    }
    for mut sky in &mut procedural_skies {
        sky.sun_dir = resolved_sun_direction(lighting.direction);
    }
    for mut grade in &mut grading {
        *grade = RenderStyleProfile::resolve(lighting.render_style).grading;
    }
    for mut ambient in &mut ambients {
        *ambient = gameplay_ambient_light(&lighting);
    }
}
