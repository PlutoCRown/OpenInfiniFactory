//! Bevy 0.20 兼容：纯 UI 相机不需要方向光阴影级联和世界网格剔除。

use bevy::light::{Cascades, DirectionalLight, SimulationLightSystems};
use bevy::prelude::*;

/// 在引擎建立级联后排除非 3D 相机，保留真实 3D 阴影的范围与分辨率。
pub(super) fn install_3d_shadow_view_filter(app: &mut App) {
    app.add_systems(
        PostUpdate,
        retain_3d_shadow_cascades
            .after(SimulationLightSystems::UpdateDirectionalLightCascades)
            .before(SimulationLightSystems::UpdateLightFrusta),
    );
}

/// 清除永远不会进入 PBR 阴影绘制的相机视角，避免为 UI 重复扫描全部网格。
fn retain_3d_shadow_cascades(
    cameras: Query<(), With<Camera3d>>,
    mut lights: Query<&mut Cascades, With<DirectionalLight>>,
) {
    for mut cascades in &mut lights {
        cascades
            .cascades
            .retain(|camera, _| cameras.contains(*camera));
    }
}

/// 用引擎真实级联与视锥系统验证调度，不需要 GPU 或窗口。
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{primitives::CascadesFrusta, visibility::ViewVisibility};
    use bevy::light::cascade::build_directional_light_cascades;
    use bevy::light::{DirectionalLightShadowMap, update_directional_light_frusta};

    /// 两个真实 3D 相机保留各自级联，UI 相机不会进入后续阴影视锥剔除。
    #[test]
    fn ui_cameras_do_not_create_shadow_culling_views() {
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
    }
}
