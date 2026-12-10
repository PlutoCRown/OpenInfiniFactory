use bevy::prelude::*;

use super::components::EditPreview;
use super::spawn::{SpawnBlockOpts, SpawnMode, spawn_block_model};
use crate::game::blocks::BlockData;
use crate::game::world::animation::AnimationTiming;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;

/// 清除所有编辑预览实体
pub fn despawn_edit_previews(commands: &mut Commands, previews: &Query<Entity, With<EditPreview>>) {
    for entity in previews {
        commands.entity(entity).despawn();
    }
}

/// 生成带完整模型的放置预览方块
pub fn spawn_block_preview(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    pos: IVec3,
    data: BlockData,
) {
    spawn_block_model(
        commands,
        meshes,
        assets,
        world,
        pos,
        data,
        SpawnBlockOpts {
            material: assets.block_preview_material(data.kind),
            animation: None,
            pusher_animation: None,
            timing: AnimationTiming::edit(),
            mode: SpawnMode::Preview,
        },
    );
}
