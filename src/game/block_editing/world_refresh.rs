use std::collections::HashSet;

use bevy::prelude::{DetectChangesMut, IVec3};

use crate::game::edit_history::{
    EditHistory, apply_block_settings_with_history, apply_teleport_pair_with_history,
};
use crate::game::session::EditableWorldParams;
use crate::game::world::grid::WorldBlocks;

/// 清除旧运动状态并重建实际发生变化的格子。
pub fn refresh_world_after_edit_many(world: &mut EditableWorldParams, changed: HashSet<IVec3>) {
    world.movement_history.clear();
    world.pusher_state.clear();
    world.refresh_edit_changes(&changed);
}

/// 写入方块配置、记入历史，并重建受影响格的渲染（生成器/验收器材料预览等）
pub fn apply_block_settings_edit(
    history: &mut EditHistory,
    world: &mut EditableWorldParams,
    pos: IVec3,
    apply: impl FnOnce(&mut WorldBlocks),
) -> bool {
    let changed = apply_block_settings_with_history(
        history,
        world.world.bypass_change_detection(),
        pos,
        apply,
    );
    if changed {
        world.world.set_changed();
        refresh_world_after_edit_many(world, HashSet::from([pos]));
    }
    changed
}

/// 写入传送门配对、记入历史，并刷新相关格渲染
pub fn apply_teleport_pair_edit(
    history: &mut EditHistory,
    world: &mut EditableWorldParams,
    pos: IVec3,
    partner: Option<IVec3>,
    name: Option<String>,
) -> bool {
    let changed = apply_teleport_pair_with_history(
        history,
        world.world.bypass_change_detection(),
        pos,
        partner,
        name,
    );
    if changed.is_empty() {
        return false;
    }
    world.world.set_changed();
    refresh_world_after_edit_many(world, changed);
    true
}
