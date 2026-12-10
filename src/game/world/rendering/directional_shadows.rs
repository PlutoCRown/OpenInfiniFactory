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
