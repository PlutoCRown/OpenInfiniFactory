//! 取块/切换变体/旋转

use bevy::prelude::*;

use crate::game::edit_history::build_cell_patch;
use crate::game::state::PlacementState;
use crate::game::ui::InventoryItems;
use crate::game::world::animation::BlockAnimation;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::WorldEditScene;
use crate::game::world::rendering::{refresh_animated_edit, refresh_edit_changes};

use super::rules::can_manual_rotate;
use crate::game::simulation::markers::refresh_edited_markers;

/// 找出准星实际命中的电线表面。
pub(super) fn wire_panel_target(
    world: &WorldBlocks,
    target: Option<crate::game::world::grid::TargetHit>,
) -> Option<(IVec3, crate::game::world::grid::MaterialFace)> {
    let hit = target.filter(|hit| hit.normal != IVec3::ZERO)?;
    let block = world.blocks().get(&hit.pos)?;
    (block.kind.signal_behavior(block.facing) == Some(crate::game::blocks::SignalBehavior::Wire))
        .then(|| {
            (
                hit.pos,
                crate::game::world::grid::MaterialFace::new(block.id, hit.normal),
            )
        })
}

/// 增删一个灯面，统一记录撤销历史和刷新连线外观。
pub(super) fn set_wire_panel(
    edit: &mut WorldEditScene,
    pos: IVec3,
    face: crate::game::world::grid::MaterialFace,
    installed: bool,
) {
    use crate::game::edit_history::{FacePanelDelta, WorldPatch};
    edit.edit_history.flush_pending_rotation();
    let patch = WorldPatch {
        face_panels: vec![FacePanelDelta {
            pos,
            face,
            before: !installed,
            after: installed,
        }],
        ..default()
    };
    patch.apply_forward(edit.world);
    edit.edit_history.record(patch);
    let changed = std::collections::HashSet::from([pos]);
    edit.structure_state
        .apply_factory_edit(edit.world, &changed);
    refresh_edit_changes(&mut edit.scene, edit.world, &changed);
}

/// 从准星目标拾取方块到快捷栏
pub(super) fn pick_target_block(
    pos: IVec3,
    world: &WorldBlocks,
    placement: &mut PlacementState,
    inventory: &mut InventoryItems,
) {
    let Some(block) = world
        .blocks()
        .get(&pos)
        .or_else(|| world.system_blocks().get(&pos))
    else {
        return;
    };
    let kind = block.kind;
    if !inventory.can_take_block(kind) {
        return;
    }

    if let Some(index) = inventory.hotbar_index_of_block(kind) {
        placement.selected = index;
    } else {
        inventory.set_hotbar_block(placement.selected, kind);
    }
    // 中键取有向块时，放置朝向跟它对齐（有向附着物朝向由贴面决定，不写入）
    if can_manual_rotate(kind) {
        placement.preview_facing = block.facing;
    }
    placement.selection.clear();
    placement.edit_gesture = None;
}

/// 切换目标方块的变体并刷新相邻格
pub(super) fn alternate_block_at(edit: &mut WorldEditScene, pos: IVec3) -> bool {
    let patch = build_cell_patch(edit.world, &[pos], |world| {
        let Some(mut block) = world.blocks().get(&pos).copied() else {
            return;
        };
        let Some(kind) = block.kind.alternate() else {
            return;
        };

        if block.kind.alternate_flip_facing() {
            block.facing = block.facing.rotate().rotate();
        }
        block.kind = kind;
        world.insert(pos, block);
    });
    if patch.is_empty() {
        return false;
    }
    edit.edit_history.record(patch);
    let changed = std::collections::HashSet::from([pos]);
    refresh_edited_markers(edit.world, [pos]);
    edit.structure_state
        .apply_factory_edit(edit.world, &changed);
    refresh_edit_changes(&mut edit.scene, edit.world, &changed);
    true
}

/// 旋转目标方块朝向并刷新相邻格
pub(super) fn rotate_block_at(edit: &mut WorldEditScene, pos: IVec3, reverse: bool) -> bool {
    let in_system = !edit.world.blocks().contains_key(&pos);
    let Some(mut block) = (if in_system {
        edit.world.system_blocks().get(&pos)
    } else {
        edit.world.blocks().get(&pos)
    })
    .copied() else {
        return false;
    };
    if !can_manual_rotate(block.kind) {
        return false;
    }

    let from_facing = block.facing;
    block.facing = rotate_facing(block.facing, reverse);
    let updated = block;
    edit.world.insert(pos, updated);

    let changed = std::collections::HashSet::from([pos]);
    refresh_edited_markers(edit.world, [pos]);
    let animation = BlockAnimation {
        block_id: updated.id,
        from_pos: pos,
        to_pos: pos,
        from_facing,
        to_facing: updated.facing,
        kind: crate::game::world::animation::BlockAnimationKind::Move,
        duration: None,
        progress: None,
    };

    edit.structure_state
        .apply_factory_edit(edit.world, &changed);
    refresh_animated_edit(
        &mut edit.scene,
        edit.world,
        &changed,
        &std::collections::HashMap::from([(pos, animation)]),
    );
    true
}

/// 按正/反方向旋转朝向
pub(super) fn rotate_facing(
    facing: crate::game::blocks::Facing,
    reverse: bool,
) -> crate::game::blocks::Facing {
    if reverse {
        facing.rotate_counter()
    } else {
        facing.rotate()
    }
}

pub(super) fn shift_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight)
}
