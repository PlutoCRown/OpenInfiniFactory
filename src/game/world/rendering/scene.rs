use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::gizmos::config::{DefaultGizmoConfigGroup, GizmoConfigStore};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, Skybox};
use bevy::pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

use super::components::{AimFaceHighlight, GameplayScene, HoverMarker, PlacementPreview};
use super::depth_bias;
use super::goal_ghost::GoalGhostMaterial;
use super::lighting::transform_for_sun_direction;
use super::portal_material::PortalMaterial;
use super::previews::spawn_bounds_overlays;
use super::shadow_proxy_material::ShadowProxyMaterial;
use crate::game::world::render_assets::WorldRenderAssets;
use crate::shared::save::PuzzleLighting;

/// 按当前资源包构建世界渲染句柄，供游玩场景和菜单橱窗共用。
pub fn create_world_render_assets(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    shadow_proxy_materials: &mut Assets<ShadowProxyMaterial>,
    ghost_materials: &mut Assets<GoalGhostMaterial>,
    portal_materials: &mut Assets<PortalMaterial>,
    images: &mut Assets<Image>,
    scene_registry: &crate::game::scene_blocks::SceneBlockRegistry,
    material_registry: &crate::game::material_blocks::MaterialBlockRegistry,
    stamp_registry: &crate::game::material_blocks::StampMaterialRegistry,
    paint_registry: &crate::game::material_blocks::PaintMaterialRegistry,
) -> WorldRenderAssets {
    let mut render_assets = WorldRenderAssets::new(
        meshes,
        materials,
        shadow_proxy_materials,
        images,
        scene_registry,
        material_registry,
        stamp_registry,
        paint_registry,
    );
    render_assets.install_goal_ghost_materials(materials, ghost_materials, images);
    render_assets.install_portal_material(portal_materials);
    render_assets
}

/// 初始化游玩场景灯光、渲染资源与准星/预览实体
pub fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shadow_proxy_materials: ResMut<Assets<ShadowProxyMaterial>>,
    mut ghost_materials: ResMut<Assets<GoalGhostMaterial>>,
    mut portal_materials: ResMut<Assets<PortalMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut gizmo_config: ResMut<GizmoConfigStore>,
    scene_registry: Res<crate::game::scene_blocks::SceneBlockRegistry>,
    material_registry: Res<crate::game::material_blocks::MaterialBlockRegistry>,
    stamp_registry: Res<crate::game::material_blocks::StampMaterialRegistry>,
    paint_registry: Res<crate::game::material_blocks::PaintMaterialRegistry>,
    config: Res<crate::shared::config::GameConfig>,
    lighting: Res<PuzzleLighting>,
) {
    gizmo_config
        .config_mut::<DefaultGizmoConfigGroup>()
        .0
        .depth_bias = depth_bias::GIZMO_OVERLAY;
    commands.spawn((
        PointLight {
            intensity: 1100.0,
            // 点光阴影是立方体贴图，主线程 Vis/Lights 成本很高；场景以平行光阴影为主
            shadow_maps_enabled: false,
            range: 18.0,
            radius: 3.5,
            ..default()
        },
        Transform::from_xyz(3.5, 5.5, 4.5),
        GameplayScene,
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: lighting.illuminance,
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

    let render_assets = create_world_render_assets(
        &mut meshes,
        &mut materials,
        &mut shadow_proxy_materials,
        &mut ghost_materials,
        &mut portal_materials,
        &mut images,
        &scene_registry,
        &material_registry,
        &stamp_registry,
        &paint_registry,
    );
    spawn_bounds_overlays(&mut commands, &render_assets);
    commands.insert_resource(render_assets);

    let marker_mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let marker_material = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.16),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        depth_bias: depth_bias::OVERLAY,
        ..default()
    });

    commands.spawn((
        Mesh3d(marker_mesh),
        MeshMaterial3d(marker_material),
        Visibility::Hidden,
        HoverMarker,
        GameplayScene,
    ));

    let face_mesh = meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(0.5)));
    #[cfg(target_os = "android")]
    let face_color = Color::srgb(0.22, 0.58, 0.88);
    #[cfg(not(target_os = "android"))]
    let face_color = Color::srgba(0.72, 0.92, 1.0, 0.10);
    let mut face_material = StandardMaterial {
        base_color: face_color,
        emissive: LinearRgba::from(Color::srgb(0.35, 0.72, 1.0)),
        alpha_mode: if cfg!(target_os = "android") {
            AlphaMode::Opaque
        } else {
            AlphaMode::Blend
        },
        unlit: true,
        cull_mode: None,
        ..default()
    };
    #[cfg(not(target_os = "android"))]
    {
        face_material.depth_bias = depth_bias::OVERLAY;
    }
    let face_material = materials.add(face_material);

    commands.spawn((
        Mesh3d(face_mesh),
        MeshMaterial3d(face_material),
        Visibility::Hidden,
        NotShadowCaster,
        AimFaceHighlight,
        GameplayScene,
    ));

    let preview_mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let preview_material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.7, 0.95, 1.0, 0.34),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.92,
        reflectance: 0.0,
        ..default()
    });

    commands.spawn((
        Mesh3d(preview_mesh),
        MeshMaterial3d(preview_material),
        Visibility::Hidden,
        PlacementPreview,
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
    let disable_taa = launch
        .as_ref()
        .is_some_and(|launch| launch.benchmark_render && launch.benchmark_no_taa);
    let disable_bloom = launch
        .as_ref()
        .is_some_and(|launch| launch.benchmark_render && launch.benchmark_no_bloom);
    for (entity, existing, has_normals, has_bloom, skybox, has_depth) in &cameras {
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
        if disable_taa && !needs_ssao && has_depth {
            commands.entity(entity).remove::<DepthPrepass>();
        }
        // 程序化天空已限幅至 0～1，低于原泛光阈值；贴图天空亮度可更高，必须保留。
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

/// 把配置里的垂直同步开关同步到主窗口
pub fn sync_vsync_settings(
    config: Res<crate::shared::config::GameConfig>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    if !config.is_changed() {
        return;
    }
    let mode = if config.vsync_enabled {
        bevy::window::PresentMode::AutoVsync
    } else {
        bevy::window::PresentMode::AutoNoVsync
    };
    for mut window in &mut windows {
        if window.present_mode != mode {
            window.present_mode = mode;
        }
    }
}

/// 把配置里的窗口模式同步到主窗口（仅桌面）
pub fn sync_window_mode_settings(
    config: Res<crate::shared::config::GameConfig>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    if crate::shared::platform::StoragePlatform::current()
        != crate::shared::platform::StoragePlatform::Desktop
    {
        return;
    }
    if !config.is_changed() {
        return;
    }
    let mode = match config.window_mode {
        crate::shared::config::ConfigWindowMode::Windowed => bevy::window::WindowMode::Windowed,
        crate::shared::config::ConfigWindowMode::Borderless => {
            bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Current)
        }
    };
    for mut window in &mut windows {
        if window.mode != mode {
            window.mode = mode;
        }
    }
}

/// 画质设置切换应释放未使用的法线通道，同时保留时域抗锯齿需要的数据。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::blocks::{BlockData, BlockKind};
    use crate::game::cameras::GameplayCamera;
    use crate::game::world::direction::Facing;
    use crate::game::world::grid::WorldBlocks;
    use crate::shared::config::{ConfigSsaoQuality, GameConfig};
    use bevy::anti_alias::taa::TemporalAntiAliasing;
    use bevy::camera::visibility::{VisibilityPlugin, VisibilitySystems};
    use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass};
    use bevy::mesh::skinning::SkinnedMeshInverseBindposes;

    /// 使用引擎真实可见性继承检查新网格，避免只验证人工设置的可见性值。
    fn post_process_app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            TransformPlugin,
            VisibilityPlugin,
        ))
        .init_asset::<Mesh>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .init_resource::<GameConfig>()
        .init_resource::<WorldBlocks>()
        .add_systems(
            PostUpdate,
            sync_ssao_settings.after(VisibilitySystems::VisibilityPropagate),
        );
        let camera = app
            .world_mut()
            .spawn((
                GameplayCamera,
                TemporalAntiAliasing::default(),
                crate::game::cameras::gameplay_bloom(),
            ))
            .id();
        (app, camera)
    }

    /// 核对空场景效果开关，同时保证默认时域抗锯齿依赖未被拆除。
    fn assert_effects(app: &App, camera: Entity, enabled: bool) {
        let world = app.world();
        assert_eq!(
            world.get::<ScreenSpaceAmbientOcclusion>(camera).is_some(),
            enabled
        );
        assert_eq!(world.get::<NormalPrepass>(camera).is_some(), enabled);
        assert_eq!(world.get::<Bloom>(camera).is_some(), enabled);
        assert!(world.get::<TemporalAntiAliasing>(camera).is_some());
        assert!(world.get::<DepthPrepass>(camera).is_some());
        assert!(world.get::<MotionVectorPrepass>(camera).is_some());
    }

    /// 空世界省掉无效果通道，首块与本帧新建特效立即恢复，隐藏特效后再关闭。
    #[test]
    fn empty_world_post_processing_tracks_first_block_and_visible_effects() {
        let (mut app, camera) = post_process_app();
        // 图标相机层中的网格不应让玩法相机执行全屏后处理。
        app.world_mut().spawn((
            Mesh3d::default(),
            Transform::default(),
            RenderLayers::layer(9),
        ));
        app.update();
        assert_effects(&app, camera, false);
        app.world_mut().resource_mut::<WorldBlocks>().insert(
            IVec3::ZERO,
            BlockData::new(BlockKind::Platform, Facing::North),
        );
        app.update();
        assert_effects(&app, camera, true);
        app.world_mut()
            .resource_mut::<WorldBlocks>()
            .remove(&IVec3::ZERO);
        // 新特效的 InheritedVisibility 尚未传播，必须在本帧结束前恢复全部效果。
        let effect = app
            .world_mut()
            .spawn((Mesh3d::default(), Transform::default()))
            .id();
        assert!(
            !app.world()
                .get::<InheritedVisibility>(effect)
                .unwrap()
                .get()
        );
        app.update();
        assert_effects(&app, camera, true);
        *app.world_mut().get_mut::<Visibility>(effect).unwrap() = Visibility::Hidden;
        app.update();
        assert_effects(&app, camera, false);
        app.world_mut().entity_mut(effect).despawn();
        app.update();
        assert_effects(&app, camera, false);
    }

    /// 继承隐藏的残留网格不触发后处理，父级同帧显示后立即恢复。
    #[test]
    fn empty_world_post_processing_uses_propagated_parent_visibility() {
        let (mut app, camera) = post_process_app();
        let parent = app
            .world_mut()
            .spawn((Visibility::Hidden, Transform::default()))
            .id();
        app.world_mut()
            .spawn((Mesh3d::default(), Transform::default(), ChildOf(parent)));
        app.update();
        assert_effects(&app, camera, false);
        *app.world_mut().get_mut::<Visibility>(parent).unwrap() = Visibility::Inherited;
        app.update();
        assert_effects(&app, camera, true);
    }

    /// 贴图天空可拥有任意高亮，空世界只能关闭 SSAO，不能擅自丢掉天空泛光。
    #[test]
    fn empty_world_preserves_bloom_for_bright_image_skybox() {
        let (mut app, camera) = post_process_app();
        app.world_mut().entity_mut(camera).insert(Skybox {
            image: Some(Handle::default()),
            brightness: 50_000.0,
            ..default()
        });
        app.update();
        assert!(
            app.world()
                .get::<ScreenSpaceAmbientOcclusion>(camera)
                .is_none()
        );
        assert!(app.world().get::<NormalPrepass>(camera).is_none());
        assert!(app.world().get::<Bloom>(camera).is_some());
        app.world_mut().entity_mut(camera).remove::<Skybox>();
        app.update();
        assert_effects(&app, camera, false);
    }

    /// 禁用 TAA 的归因模式只为 SSAO 保留深度，空世界不得留下孤立的预通道。
    #[test]
    fn benchmark_without_taa_only_keeps_prepass_for_existing_ssao() {
        use bevy::render::camera::TemporalJitter;
        let (mut app, camera) = post_process_app();
        app.world_mut()
            .insert_resource(crate::shared::launch::LaunchOptions {
                benchmark_render: true,
                benchmark_no_taa: true,
                ..default()
            });
        app.world_mut().entity_mut(camera).remove::<(
            TemporalAntiAliasing,
            TemporalJitter,
            DepthPrepass,
            MotionVectorPrepass,
        )>();
        app.world_mut().resource_mut::<WorldBlocks>().insert(
            IVec3::ZERO,
            BlockData::new(BlockKind::Platform, Facing::North),
        );
        app.update();
        assert!(
            app.world()
                .get::<ScreenSpaceAmbientOcclusion>(camera)
                .is_some()
        );
        assert!(app.world().get::<DepthPrepass>(camera).is_some());
        assert!(app.world().get::<NormalPrepass>(camera).is_some());
        assert!(app.world().get::<TemporalAntiAliasing>(camera).is_none());
        assert!(app.world().get::<TemporalJitter>(camera).is_none());
        assert!(app.world().get::<MotionVectorPrepass>(camera).is_none());
        app.world_mut()
            .resource_mut::<WorldBlocks>()
            .remove(&IVec3::ZERO);
        app.update();
        assert!(
            app.world()
                .get::<ScreenSpaceAmbientOcclusion>(camera)
                .is_none()
        );
        assert!(app.world().get::<DepthPrepass>(camera).is_none());
        assert!(app.world().get::<NormalPrepass>(camera).is_none());
        assert!(app.world().get::<TemporalJitter>(camera).is_none());
        assert!(app.world().get::<MotionVectorPrepass>(camera).is_none());
    }

    /// 显式禁用泛光的归因模式不会在首块出现时被自动恢复逻辑覆盖。
    #[test]
    fn benchmark_without_bloom_stays_disabled_when_geometry_returns() {
        let (mut app, camera) = post_process_app();
        app.world_mut()
            .insert_resource(crate::shared::launch::LaunchOptions {
                benchmark_render: true,
                benchmark_no_bloom: true,
                ..default()
            });
        app.world_mut().resource_mut::<WorldBlocks>().insert(
            IVec3::ZERO,
            BlockData::new(BlockKind::Platform, Facing::North),
        );
        app.update();
        assert!(
            app.world()
                .get::<ScreenSpaceAmbientOcclusion>(camera)
                .is_some()
        );
        assert!(app.world().get::<Bloom>(camera).is_none());
    }

    /// 开关 SSAO 后法线通道随之装卸，TAA 的深度和运动矢量始终存在。
    #[test]
    fn ssao_toggle_releases_normals_without_breaking_taa() {
        let mut app = App::new();
        app.init_resource::<GameConfig>()
            .init_resource::<WorldBlocks>()
            .add_systems(Update, sync_ssao_settings);
        app.world_mut().resource_mut::<WorldBlocks>().insert(
            IVec3::ZERO,
            BlockData::new(BlockKind::Platform, Facing::North),
        );
        let camera = app
            .world_mut()
            .spawn((GameplayCamera, TemporalAntiAliasing::default()))
            .id();
        for quality in [
            ConfigSsaoQuality::High,
            ConfigSsaoQuality::Off,
            ConfigSsaoQuality::Low,
            ConfigSsaoQuality::Off,
        ] {
            app.world_mut().resource_mut::<GameConfig>().ssao_quality = quality;
            app.update();
            let world = app.world();
            let enabled = quality != ConfigSsaoQuality::Off;
            assert_eq!(
                world.get::<ScreenSpaceAmbientOcclusion>(camera).is_some(),
                enabled
            );
            assert_eq!(world.get::<NormalPrepass>(camera).is_some(), enabled);
            assert!(world.get::<TemporalAntiAliasing>(camera).is_some());
            assert!(world.get::<DepthPrepass>(camera).is_some());
            assert!(world.get::<MotionVectorPrepass>(camera).is_some());
        }
    }
}
