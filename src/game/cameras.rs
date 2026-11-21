use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass};
use bevy::light::ShadowFilteringMethod;
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::camera::TemporalJitter;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, DebandDither, Tonemapping};
use bevy::window::PrimaryWindow;

use crate::game::player::controller::{EYE_HEIGHT, FlyCamera};
use crate::game::world::rendering::{
    GameplayScene, environment_map_light, gameplay_ambient_light, gameplay_ssao,
};
use crate::shared::config::{ConfigGameplayRenderRate, GameConfig};
use crate::shared::launch::LaunchOptions;
use crate::shared::save::PuzzleLighting;

#[derive(Component)]
pub struct UiCamera;

#[derive(Component)]
pub struct GameplayCamera;

/// 可供世界动画读取朝向的位置相机，包含玩家视角和菜单橱窗视角。
#[derive(Component)]
pub struct WorldViewCamera;

/// 记录 3D 离屏画面的刷新节奏，不影响 UI、输入和模拟更新
#[derive(Resource, Default)]
pub struct GameplayRenderThrottle {
    elapsed: f64,
    rate: Option<ConfigGameplayRenderRate>,
}

/// 游玩 UI 叠加相机：只向窗口画 2D UI，不画 3D
#[derive(Component)]
pub struct PlayingUiCamera;

/// 全屏显示 3D 离屏纹理的 UI 底图
#[derive(Component)]
pub struct GameplayViewBackdrop;

/// 3D 视角离屏渲染目标，封面截图直接读此 Image
#[derive(Resource, Clone)]
pub struct GameplayViewImage(pub Handle<Image>);

pub const MENU_CLEAR: Color = Color::srgb(0.58, 0.68, 0.76);
const INITIAL_PLAYER_EYE_Y: f32 = 1.0 + EYE_HEIGHT + 0.08 + 1.2;

/// 游玩和橱窗相机共用的工业画面调色。
pub(crate) fn gameplay_color_grading() -> ColorGrading {
    ColorGrading {
        global: ColorGradingGlobal {
            post_saturation: 0.88,
            ..default()
        },
        ..default()
    }
}

/// 统一玩法泛光预设，空场景恢复首个网格时沿用完全相同的视觉参数。
pub(crate) fn gameplay_bloom() -> Bloom {
    // 光晕围绕高亮的工作灯和特效，限制低频扩散和中间纹理开销。
    Bloom {
        intensity: 0.45,
        low_frequency_boost: 0.35,
        low_frequency_boost_curvature: 0.60,
        high_pass_frequency: 0.3,
        prefilter: BloomPrefilter {
            threshold: 5.0,
            threshold_softness: 0.5,
        },
        composite_mode: BloomCompositeMode::Additive,
        max_mip_dimension: 320,
        ..Bloom::NATURAL
    }
}

/// 创建玩法 3D 离屏相机与覆盖其上的 2D UI 相机
pub fn spawn_player(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    window: Query<&Window, With<PrimaryWindow>>,
    config: Res<GameConfig>,
    lighting: Res<PuzzleLighting>,
    launch: Option<Res<LaunchOptions>>,
) {
    let size = window
        .single()
        .map(|window| window.resolution.physical_size())
        .unwrap_or(UVec2::new(1280, 720));
    let (width, height) = scaled_view_size(size, config.render_scale);
    let image_handle = images.add(new_gameplay_view_image(width, height));
    commands.insert_resource(GameplayViewImage(image_handle.clone()));

    let clear_color = if config.skybox_enabled {
        ClearColorConfig::Custom(Color::BLACK)
    } else {
        ClearColorConfig::Custom(MENU_CLEAR)
    };
    let fly_camera = FlyCamera::default();
    let camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                order: 0,
                clear_color,
                ..default()
            },
            Projection::Perspective(PerspectiveProjection {
                fov: config.fov_degrees.to_radians(),
                ..default()
            }),
            RenderTarget::Image(image_handle.into()),
            Transform::from_xyz(0.5, INITIAL_PLAYER_EYE_Y, 10.5)
                .with_rotation(fly_camera.view_rotation()),
            fly_camera,
            GameplayCamera,
            crate::game::world::rendering::SceneFrameReady::default(),
            WorldViewCamera,
            GameplayScene,
            SpatialListener::new(0.25),
            environment_map_light(&mut images, &lighting),
            gameplay_ambient_light(&lighting),
        ))
        .insert((
            Hdr,
            Msaa::Off,
            Tonemapping::TonyMcMapface,
            gameplay_color_grading(),
            DebandDither::Enabled,
            ShadowFilteringMethod::Temporal,
        ))
        .id();

    let disable_taa = launch
        .as_ref()
        .is_some_and(|launch| launch.benchmark_render && launch.benchmark_no_taa);
    let disable_bloom = launch
        .as_ref()
        .is_some_and(|launch| launch.benchmark_render && launch.benchmark_no_bloom);
    if !disable_taa {
        commands.entity(camera).insert((
            TemporalAntiAliasing::default(),
            TemporalJitter::default(),
            DepthPrepass,
            MotionVectorPrepass,
        ));
    }
    if !disable_bloom {
        commands.entity(camera).insert(gameplay_bloom());
    }

    // SSAO 让接缝和贴地接触变暗；强阳光下效果会偏淡。
    if let Some(ssao) = gameplay_ssao(config.ssao_quality) {
        commands.entity(camera).insert(ssao);
    }

    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Msaa::Off,
        IsDefaultUiCamera,
        PlayingUiCamera,
        // UI 节点按目标相机绘制；排除世界网格，避免额外的 3D 可见性计算。
        RenderLayers::none(),
        GameplayScene,
    ));
}

/// 按物理像素缩放三维渲染目标，每个方向至少保留一个像素。
pub(crate) fn scaled_view_size(size: UVec2, scale: f32) -> (u32, u32) {
    let size = (size.as_vec2() * scale).round().as_uvec2().max(UVec2::ONE);
    (size.x, size.y)
}

/// 创建由相机清屏并绘制的离屏纹理，调整尺寸时无需从 CPU 上传空白图像。
pub fn new_gameplay_view_image(width: u32, height: u32) -> Image {
    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        default(),
    );
    image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
    image.texture_descriptor.view_formats = &[TextureFormat::Rgba8UnormSrgb];
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        format: Some(TextureFormat::Rgba8UnormSrgb),
        ..default()
    });
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

pub fn spawn_ui_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(MENU_CLEAR),
            ..default()
        },
        Msaa::Off,
        IsDefaultUiCamera,
        UiCamera,
        // 纯 UI 相机不参与世界网格可见性，节点和离屏图片仍正常绘制。
        RenderLayers::none(),
    ));
}

pub fn configure_ui_camera_for_playing(
    mut ui_cameras: Query<(Entity, &mut Camera), With<UiCamera>>,
    mut commands: Commands,
) {
    if let Ok((entity, mut camera)) = ui_cameras.single_mut() {
        camera.is_active = false;
        commands.entity(entity).remove::<IsDefaultUiCamera>();
    }
}

pub fn configure_ui_camera_for_start_menu(
    mut ui_cameras: Query<(Entity, &mut Camera), With<UiCamera>>,
    mut commands: Commands,
) {
    if let Ok((entity, mut camera)) = ui_cameras.single_mut() {
        camera.is_active = true;
        camera.order = 0;
        camera.clear_color = ClearColorConfig::Custom(MENU_CLEAR);
        commands.entity(entity).insert(IsDefaultUiCamera);
    }
}

pub fn sync_gameplay_view_image_size(
    window: Query<Ref<Window>, With<PrimaryWindow>>,
    config: Res<GameConfig>,
    mut images: ResMut<Assets<Image>>,
    view: Option<Res<GameplayViewImage>>,
    mut frames: Query<&mut crate::game::world::rendering::SceneFrameReady, With<GameplayCamera>>,
) {
    let Some(view) = view else {
        return;
    };
    let Ok(window) = window.single() else {
        return;
    };
    if !window.is_changed() && !config.is_changed() {
        return;
    }
    let (width, height) = scaled_view_size(window.resolution.physical_size(), config.render_scale);
    let Some(mut image) = images.get_mut(&view.0) else {
        return;
    };
    if image.width() == width && image.height() == height {
        return;
    }
    image.resize(Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    });
    // 新纹理尚未绘制，撤销旧尺寸的回执，并由限帧系统保证本帧绘制。
    for mut frame in &mut frames {
        *frame = crate::game::world::rendering::SceneFrameReady::default();
    }
}

/// 按设置跳过部分 3D 相机渲染帧，UI 相机继续复用上一张离屏画面
pub fn sync_gameplay_render_rate(
    time: Res<Time<Real>>,
    config: Res<GameConfig>,
    mut throttle: ResMut<GameplayRenderThrottle>,
    mut cameras: Query<
        (&mut Camera, &crate::game::world::rendering::SceneFrameReady),
        With<GameplayCamera>,
    >,
) {
    let Ok((mut camera, frame)) = cameras.single_mut() else {
        throttle.elapsed = 0.0;
        throttle.rate = None;
        return;
    };

    let rate = config.gameplay_render_rate;
    let render = if !frame.is_ready() && !frame.is_failed() {
        throttle.elapsed = 0.0;
        true
    } else if let Some(fps) = rate.fps() {
        let interval = 1.0 / fps;
        if throttle.rate != Some(rate) {
            throttle.elapsed = 0.0;
            true
        } else {
            throttle.elapsed += time.delta_secs_f64();
            if throttle.elapsed >= interval {
                throttle.elapsed %= interval;
                true
            } else {
                false
            }
        }
    } else {
        throttle.elapsed = 0.0;
        true
    };
    throttle.rate = Some(rate);
    if camera.is_active != render {
        camera.is_active = render;
    }
}

/// 纯 UI 相机隔离世界网格后，主菜单和游玩模式切换仍保留正确的相机角色。
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    /// 诊断开关只能在显式基准模式中移除 TAA、预通道和泛光组件。
    #[test]
    fn benchmark_post_process_flags_do_not_change_normal_launch_quality() {
        for benchmark_render in [false, true] {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .insert_resource(GameConfig {
                    ssao_quality: crate::shared::config::ConfigSsaoQuality::Off,
                    ..default()
                })
                .init_resource::<PuzzleLighting>()
                .insert_resource(LaunchOptions {
                    benchmark_render,
                    benchmark_no_taa: true,
                    benchmark_no_bloom: true,
                    ..default()
                })
                .add_systems(Startup, spawn_player);
            app.update();
            let world = app.world_mut();
            let mut cameras = world.query_filtered::<Entity, With<GameplayCamera>>();
            let camera = cameras.single(world).unwrap();
            assert_eq!(
                world.get::<TemporalAntiAliasing>(camera).is_some(),
                !benchmark_render
            );
            assert_eq!(
                world.get::<TemporalJitter>(camera).is_some(),
                !benchmark_render
            );
            assert_eq!(
                world.get::<DepthPrepass>(camera).is_some(),
                !benchmark_render
            );
            assert_eq!(
                world.get::<MotionVectorPrepass>(camera).is_some(),
                !benchmark_render
            );
            assert_eq!(world.get::<Bloom>(camera).is_some(), !benchmark_render);
        }
    }

    /// 实际创建两种 UI 相机及玩法相机，并在模式切换后验证渲染层隔离。
    #[test]
    fn ui_camera_layers_exclude_world_meshes_across_mode_switches() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<GameConfig>()
            .init_resource::<PuzzleLighting>()
            .add_systems(Startup, (spawn_ui_camera, spawn_player));
        app.update();
        for configure in [
            configure_ui_camera_for_playing,
            configure_ui_camera_for_start_menu,
        ] {
            app.world_mut().run_system_once(configure).unwrap();
            let world = app.world_mut();
            let mut cameras = world.query::<(
                Option<&RenderLayers>,
                Has<UiCamera>,
                Has<PlayingUiCamera>,
                Has<GameplayCamera>,
            )>();
            let mut ui_count = 0;
            let mut game_count = 0;
            for (layers, menu_ui, playing_ui, gameplay) in cameras.iter(world) {
                if menu_ui || playing_ui {
                    ui_count += 1;
                    assert!(!layers.unwrap().intersects(&RenderLayers::default()));
                }
                if gameplay {
                    game_count += 1;
                    assert!(
                        layers
                            .unwrap_or_default()
                            .intersects(&RenderLayers::default())
                    );
                }
            }
            assert_eq!(ui_count, 2);
            assert_eq!(game_count, 1);
        }
    }
}
