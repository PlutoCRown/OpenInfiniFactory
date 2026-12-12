//! 冰面折射先改写背景，外壳和传送门螺旋仍由原有材质着色。

use bevy::pbr::ScreenSpaceTransmission;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

/// 系统块共用折射材质，不为每个方块分配纹理。
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub(crate) struct BlockRefraction {}

/// 仅在场景存在折射层时启用相机传输，所有可见外壳共享一次背景复制。
pub(super) fn sync_transmission(
    mut commands: Commands,
    shells: Query<(), With<MeshMaterial3d<BlockRefraction>>>,
    cameras: Query<
        (Entity, Has<ScreenSpaceTransmission>),
        With<crate::game::cameras::GameplayCamera>,
    >,
) {
    let enabled = !shells.is_empty();
    for (camera, active) in &cameras {
        if enabled && !active {
            commands
                .entity(camera)
                .insert(ScreenSpaceTransmission::default());
        } else if !enabled && active {
            commands.entity(camera).remove::<ScreenSpaceTransmission>();
        }
    }
}

impl Material for BlockRefraction {
    /// 从当前相机的不透明画面采样冰面背后的颜色。
    fn fragment_shader() -> ShaderRef {
        "shaders/block_refraction.wesl".into()
    }

    /// 将折射安排在场景和透明外壳之间。
    fn reads_view_transmission_texture(&self) -> bool {
        true
    }

    /// 保留原深度，避免折射面遮住同格的透明内容。
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    /// 不让辅助面写入背景深度或法线。
    fn enable_prepass() -> bool {
        false
    }

    /// 投影继续沿用外壳的原始设置。
    fn enable_shadows() -> bool {
        false
    }
}
