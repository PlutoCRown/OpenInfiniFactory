use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::gizmos::config::{DefaultGizmoConfigGroup, GizmoConfigStore};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, Skybox};
use bevy::pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

use super::BlockRefraction;
use super::components::{AimFaceHighlight, GameplayScene};
use super::depth_bias;
use super::goal_ghost::GoalGhostMaterial;
use super::lighting::{direct_illuminance, transform_for_sun_direction};
use super::portal_material::PortalMaterial;
use super::shadow_proxy_material::ShadowProxyMaterial;
use crate::game::world::render_assets::WorldRenderAssets;
use crate::shared::save::PuzzleLighting;

/// 游玩与菜单橱窗共用的渲染资源和资源包注册表。
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct WorldRenderAssetDeps<'w> {
    pub(crate) meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    shadow_proxy_materials: ResMut<'w, Assets<ShadowProxyMaterial>>,
    ghost_materials: ResMut<'w, Assets<GoalGhostMaterial>>,
    refractions: ResMut<'w, Assets<BlockRefraction>>,
    portal_materials: ResMut<'w, Assets<PortalMaterial>>,
    pub(crate) images: ResMut<'w, Assets<Image>>,
    scene_registry: Res<'w, crate::game::scene_blocks::SceneBlockRegistry>,
    material_registry: Res<'w, crate::game::material_blocks::MaterialBlockRegistry>,
    stamp_registry: Res<'w, crate::game::material_blocks::StampMaterialRegistry>,
    paint_registry: Res<'w, crate::game::material_blocks::PaintMaterialRegistry>,
}

impl WorldRenderAssetDeps<'_> {
    /// 为当前资源包生成世界外观并安装专用的验收器和传送门材质。
    pub(crate) fn create(&mut self) -> WorldRenderAssets {
        let mut assets = WorldRenderAssets::new(
            &mut self.meshes,
            &mut self.materials,
            &mut self.shadow_proxy_materials,
            &mut self.images,
            &self.scene_registry,
            &self.material_registry,
            &self.stamp_registry,
            &self.paint_registry,
        );
        assets.install_goal_ghost_materials(
            &self.materials,
            &mut self.ghost_materials,
            &mut self.images,
        );
        assets.install_portal_material(&mut self.portal_materials);
        assets
    }
}

/// 初始化游玩场景灯光、渲染资源与准星和预览实体。
pub(crate) fn setup_scene(
    mut commands: Commands,
    mut assets: WorldRenderAssetDeps,
    mut gizmo_config: ResMut<GizmoConfigStore>,
    config: Res<crate::shared::config::GameConfig>,
    lighting: Res<PuzzleLighting>,
) {
    gizmo_config
        .config_mut::<DefaultGizmoConfigGroup>()
        .0
        .depth_bias = depth_bias::GIZMO_OVERLAY;
    commands.spawn((
        DirectionalLight {
            illuminance: direct_illuminance(&lighting),
            color: lighting.color,
            shadow_maps_enabled: config.shadows_enabled,
            ..default()
        },
        transform_for_sun_direction(lighting.direction),
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.15,
            maximum_distance: 48.0,
            first_cascade_far_bound: 8.0,
            overlap_proportion: 0.16,
        }
        .build(),
        GameplayScene,
    ));

    // 世界主相机读取折射背景，菜单橱窗无需此材质。
    let mut world_assets = assets.create();
    world_assets.block_refraction = Some(assets.refractions.add(BlockRefraction {}));
    commands.insert_resource(world_assets);
    // 安卓使用不透明高亮并通过几何偏移避开共面，其他平台使用透明叠层。
    let (base_color, alpha_mode, depth_bias) = if cfg!(target_os = "android") {
        (Color::srgb(0.22, 0.58, 0.88), AlphaMode::Opaque, 0.0)
    } else {
        (
            Color::srgba(0.72, 0.92, 1.0, 0.10),
            AlphaMode::Blend,
            depth_bias::OVERLAY,
        )
    };
    let face_material = assets.materials.add(StandardMaterial {
        base_color,
        emissive: LinearRgba::from(Color::srgb(0.35, 0.72, 1.0)),
        alpha_mode,
        depth_bias,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(assets.meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(0.5)))),
        MeshMaterial3d(face_material),
        Visibility::Hidden,
        NotShadowCaster,
        AimFaceHighlight,
        GameplayScene,
    ));
}

/// 退出游玩时卸掉渲染相关资源
pub fn teardown_playing_scene(commands: &mut Commands) {
    commands.remove_resource::<WorldRenderAssets>();
    commands.remove_resource::<super::components::BlockIconAssets>();
}

/// 按当前几何和配置启停 SSAO 与泛光；须在本帧可见性继承完成后执行。
pub fn sync_ssao_settings(
    mut commands: Commands,
    config: Res<crate::shared::config::GameConfig>,
    world: Res<crate::game::world::grid::WorldBlocks>,
    launch: Option<Res<crate::shared::launch::LaunchOptions>>,
    meshes: Query<(&InheritedVisibility, Option<&RenderLayers>), With<Mesh3d>>,
    cameras: Query<
        (
            Entity,
            Option<&ScreenSpaceAmbientOcclusion>,
            Has<NormalPrepass>,
            Has<Bloom>,
            Option<&Skybox>,
            Has<DepthPrepass>,
            Has<bevy::pbr::ScreenSpaceReflections>,
        ),
        With<crate::game::cameras::GameplayCamera>,
    >,
) {
    if cameras.is_empty() {
        return;
    }
    // 世界非空直接保持原效果；只有空世界才检查残留特效和放置预览等可见网格。
    let has_geometry = !world.blocks().is_empty()
        || !world.system_blocks().is_empty()
        || meshes.iter().any(|(visibility, layers)| {
            visibility.get()
                && layers
                    .unwrap_or_default()
                    .intersects(&RenderLayers::default())
        });
    let benchmark = launch.as_deref().filter(|options| options.benchmark_render);
    let disable_taa = benchmark.is_some_and(|options| options.benchmark_no_taa);
    let disable_bloom = benchmark.is_some_and(|options| options.benchmark_no_bloom);
    for (entity, existing, has_normals, has_bloom, skybox, has_depth, has_reflections) in &cameras {
        let ssao = has_geometry
            .then(|| gameplay_ssao(config.ssao_quality))
            .flatten();
        let needs_ssao = ssao.is_some();
        match ssao {
            Some(ssao) if existing != Some(&ssao) || !has_normals || !has_depth => {
                commands
                    .entity(entity)
                    .insert((ssao, DepthPrepass, NormalPrepass));
            }
            Some(_) => {}
            None if existing.is_some() || has_normals => {
                commands
                    .entity(entity)
                    .remove::<(ScreenSpaceAmbientOcclusion, NormalPrepass)>();
            }
            None => {}
        }
        // 诊断模式关闭 TAA 后，空场景也不留下仅供旧 SSAO 使用的深度预通道。
        if disable_taa && !needs_ssao && !has_reflections && has_depth {
            commands.entity(entity).remove::<DepthPrepass>();
        }
        // 程序化天空的亮度低于泛光阈值。贴图天空仍可能有 HDR 高光。
        let needs_bloom =
            !disable_bloom && (has_geometry || skybox.is_some_and(|skybox| skybox.image.is_some()));
        if needs_bloom && !has_bloom {
            commands
                .entity(entity)
                .insert(crate::game::cameras::gameplay_bloom());
        } else if !needs_bloom && has_bloom {
            commands.entity(entity).remove::<Bloom>();
        }
    }
}

/// 按配置档位生成游玩相机用的 SSAO 组件；Off 返回 None
pub fn gameplay_ssao(
    quality: crate::shared::config::ConfigSsaoQuality,
) -> Option<ScreenSpaceAmbientOcclusion> {
    use crate::shared::config::ConfigSsaoQuality;

    let quality_level = match quality {
        ConfigSsaoQuality::Off => return None,
        ConfigSsaoQuality::Low => ScreenSpaceAmbientOcclusionQualityLevel::Low,
        ConfigSsaoQuality::Medium => ScreenSpaceAmbientOcclusionQualityLevel::Medium,
        ConfigSsaoQuality::High => ScreenSpaceAmbientOcclusionQualityLevel::High,
        ConfigSsaoQuality::Ultra => ScreenSpaceAmbientOcclusionQualityLevel::Ultra,
    };
    Some(ScreenSpaceAmbientOcclusion {
        quality_level,
        constant_object_thickness: 0.75,
        ..default()
    })
}

/// 同步主窗口垂直同步，仅桌面端应用窗口模式。
pub(super) fn sync_window_settings(
    config: Res<crate::shared::config::GameConfig>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    use crate::shared::{config::ConfigWindowMode, platform::StoragePlatform};
    use bevy::window::{MonitorSelection, PresentMode, WindowMode};
    if !config.is_changed() {
        return;
    }
    let present = if config.vsync_enabled {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    };
    let mode = match config.window_mode {
        ConfigWindowMode::Windowed => WindowMode::Windowed,
        ConfigWindowMode::Borderless => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
    };
    for mut window in &mut windows {
        if window.present_mode != present {
            window.present_mode = present;
        }
        if StoragePlatform::current() == StoragePlatform::Desktop && window.mode != mode {
            window.mode = mode;
        }
    }
}
