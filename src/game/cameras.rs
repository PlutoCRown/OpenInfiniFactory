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

/// 标记菜单界面的默认相机。
#[derive(Component)]
pub struct UiCamera;

/// 标记玩家控制的离屏三维相机。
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

/// 菜单和关闭天空盒时的清屏色。
pub const MENU_CLEAR: Color = Color::srgb(0.58, 0.68, 0.76);
/// 玩家初始视点的竖直坐标。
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

/// 为游玩视角和橱窗提供相同的离屏目标、调色和环境光。
pub(crate) fn world_camera(
    images: &mut Assets<Image>,
    view: Handle<Image>,
    lighting: &PuzzleLighting,
    clear: Color,
) -> impl Bundle {
    (
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(clear),
            ..default()
        },
        RenderTarget::Image(view.into()),
        WorldViewCamera,
        Hdr,
        Msaa::Off,
        Tonemapping::TonyMcMapface,
        gameplay_color_grading(),
        DebandDither::Enabled,
        environment_map_light(images, lighting),
        gameplay_ambient_light(lighting),
    )
}

/// 给菜单和游玩视图建立不参与三维可见性计算的 UI 相机。
fn ui_camera(order: isize, clear_color: ClearColorConfig) -> impl Bundle {
    (
        Camera2d,
        Camera {
            order,
            clear_color,
            ..default()
        },
        Msaa::Off,
        IsDefaultUiCamera,
        RenderLayers::none(),
    )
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

    let clear = if config.skybox_enabled {
        Color::BLACK
    } else {
        MENU_CLEAR
    };
    let fly_camera = FlyCamera::default();
    let mut camera = commands.spawn((
        world_camera(&mut images, image_handle, &lighting, clear),
        Projection::Perspective(PerspectiveProjection {
            fov: config.fov_degrees.to_radians(),
            ..default()
        }),
        Transform::from_xyz(0.5, INITIAL_PLAYER_EYE_Y, 10.5)
            .with_rotation(fly_camera.view_rotation()),
        fly_camera,
        GameplayCamera,
        crate::game::world::rendering::SceneFrameReady::default(),
        GameplayScene,
        SpatialListener::new(0.25),
        ShadowFilteringMethod::Temporal,
    ));
    let benchmark = launch.as_deref().filter(|opts| opts.benchmark_render);
    if !benchmark.is_some_and(|opts| opts.benchmark_no_taa) {
        camera.insert((
            TemporalAntiAliasing::default(),
            TemporalJitter::default(),
            DepthPrepass,
            MotionVectorPrepass,
        ));
    }
    if !benchmark.is_some_and(|opts| opts.benchmark_no_bloom) {
        camera.insert(gameplay_bloom());
    }

    // SSAO 让接缝和贴地接触变暗；强阳光下效果会偏淡。
    if let Some(ssao) = gameplay_ssao(config.ssao_quality) {
        camera.insert(ssao);
    }

    commands.spawn((
        ui_camera(1, ClearColorConfig::None),
        PlayingUiCamera,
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

/// 创建主菜单相机并隔离三维场景。
pub fn spawn_ui_camera(mut commands: Commands) {
    commands.spawn((ui_camera(0, ClearColorConfig::Custom(MENU_CLEAR)), UiCamera));
}

/// 进入游玩时停用主菜单的默认相机。
pub fn configure_ui_camera_for_playing(
    mut ui_cameras: Query<(Entity, &mut Camera), With<UiCamera>>,
    mut commands: Commands,
) {
    if let Ok((entity, mut camera)) = ui_cameras.single_mut() {
        camera.is_active = false;
        commands.entity(entity).remove::<IsDefaultUiCamera>();
    }
}

/// 恢复主菜单的默认相机和清屏色。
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

/// 仅在物理尺寸变化时重建离屏纹理并通知调用方。
pub(crate) fn resize_view(
    images: &mut Assets<Image>,
    view: &Handle<Image>,
    (width, height): (u32, u32),
) -> bool {
    let Some(mut image) = images.get_mut(view) else {
        return false;
    };
    if (image.width(), image.height()) == (width, height) {
        return false;
    }
    image.resize(Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    });
    true
}

/// 游玩视图改变大小时使首帧回执失效。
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
    let size = scaled_view_size(window.resolution.physical_size(), config.render_scale);
    if !resize_view(&mut images, &view.0, size) {
        return;
    }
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
    captures: Query<(), Added<bevy::render::view::screenshot::Screenshot>>,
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
    let render = if let Some(fps) = rate.fps()
        && throttle.rate == Some(rate)
        && (frame.is_ready() || frame.is_failed())
    {
        let interval = 1.0 / fps;
        throttle.elapsed += time.delta_secs_f64();
        let due = throttle.elapsed >= interval;
        if due {
            throttle.elapsed %= interval;
        }
        due
    } else {
        throttle.elapsed = 0.0;
        true
    };
    throttle.rate = Some(rate);
    // 截图会将绘制重定向到临时纹理，跳过该帧会读到空白存档封面。
    let render = render || !captures.is_empty();
    if camera.is_active != render {
        camera.is_active = render;
    }
}
