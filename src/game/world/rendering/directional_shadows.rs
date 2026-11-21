//! 按相机类型和渲染层过滤方向光的阴影视锥。

use bevy::camera::visibility::RenderLayers;
use bevy::light::{Cascades, DirectionalLight, SimulationLightSystems};
use bevy::prelude::*;

/// 将玩家选择的精度应用到所有方向光的级联贴图。
pub(super) fn sync_shadow_resolution(
    config: Res<crate::shared::config::GameConfig>,
    mut map: ResMut<bevy::light::DirectionalLightShadowMap>,
) {
    let size = config.shadow_resolution.pixels();
    if map.size != size {
        map.size = size;
    }
}

/// 在建立阴影视锥之前筛掉不使用这盏灯的相机。
pub(super) fn install_3d_shadow_view_filter(app: &mut App) {
    app.add_systems(
        PostUpdate,
        retain_3d_shadow_cascades
            .after(SimulationLightSystems::UpdateDirectionalLightCascades)
            .before(SimulationLightSystems::UpdateLightFrusta),
    );
}

/// 仅为与灯光同层的 3D 相机保留级联，避免给 UI 和独立预览扫描世界网格。
fn retain_3d_shadow_cascades(
    cameras: Query<Option<&RenderLayers>, With<Camera3d>>,
    mut lights: Query<(&mut Cascades, Option<&RenderLayers>), With<DirectionalLight>>,
) {
    for (mut cascades, light_layers) in &mut lights {
        cascades.cascades.retain(|camera, _| {
            cameras.get(*camera).is_ok_and(|camera_layers| {
                light_layers
                    .unwrap_or_default()
                    .intersects(camera_layers.unwrap_or_default())
            })
        });
    }
}

/// 用引擎真实级联与视锥系统验证调度，不需要 GPU 或窗口。
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{primitives::CascadesFrusta, visibility::ViewVisibility};
    use bevy::light::cascade::build_directional_light_cascades;
    use bevy::light::{DirectionalLightShadowMap, update_directional_light_frusta};

    /// 验证世界、离屏预览和 UI 相机只为各自可见的方向光剔除网格。
    #[test]
    fn shadow_frusta_only_include_3d_cameras_on_the_light_layer() {
        let mut app = App::new();
        app.init_resource::<DirectionalLightShadowMap>();
        install_3d_shadow_view_filter(&mut app);
        // 反向注册生产者与消费者，确保依赖真正由阶段约束建立。
        app.add_systems(
            PostUpdate,
            (
                update_directional_light_frusta.in_set(SimulationLightSystems::UpdateLightFrusta),
                build_directional_light_cascades
                    .in_set(SimulationLightSystems::UpdateDirectionalLightCascades),
            ),
        );
        let game_camera = app
            .world_mut()
            .spawn((Camera3d::default(), GlobalTransform::default()))
            .id();
        let showcase_camera = app
            .world_mut()
            .spawn((Camera3d::default(), GlobalTransform::default()))
            .id();
        let preview_camera = app
            .world_mut()
            .spawn((Camera3d::default(), RenderLayers::layer(7)))
            .id();
        let ui_camera = app
            .world_mut()
            .spawn((Camera2d, GlobalTransform::default()))
            .id();
        let visible = ViewVisibility::VISIBLE;
        let light = app
            .world_mut()
            .spawn((
                DirectionalLight {
                    shadow_maps_enabled: true,
                    ..default()
                },
                GlobalTransform::default(),
                visible,
            ))
            .id();
        app.update();
        let world = app.world();
        let cascades = world.get::<Cascades>(light).unwrap();
        let frusta = world.get::<CascadesFrusta>(light).unwrap();
        assert_eq!(cascades.cascades.len(), 2);
        for camera in [game_camera, showcase_camera] {
            let view_cascades = cascades.cascades.get(&camera).unwrap();
            assert!(!view_cascades.is_empty());
            assert_eq!(frusta.frusta[&camera].len(), view_cascades.len());
        }
        assert!(!cascades.cascades.contains_key(&ui_camera));
        assert!(!frusta.frusta.contains_key(&ui_camera));
        assert!(!cascades.cascades.contains_key(&preview_camera));
        assert!(!frusta.frusta.contains_key(&preview_camera));

        // 切到预览层的灯仍可服务同层相机。
        app.world_mut()
            .entity_mut(light)
            .insert(RenderLayers::layer(7));
        app.update();
        let frusta = app.world().get::<CascadesFrusta>(light).unwrap();
        assert_eq!(frusta.frusta.len(), 1);
        assert!(frusta.frusta.contains_key(&preview_camera));
    }
}
