//! 取块、旋转、放置与删除的共用规则。
use crate::game::blocks::{BlockData, BlockKind, BlockPresent, Facing, SignalBehavior};
use crate::game::edit_history::{EditKind, EditTx};
use crate::game::player::controller::player_intersects_block;
use crate::game::state::{BuilderMode, PlacementState, SelectionBounds, WorldEntryMode};
use crate::game::ui::{InventoryItem, InventoryItems};
use crate::game::world::animation::{BlockAnimation, BlockAnimationKind};
use crate::game::world::grid::{MaterialFace, TargetHit, WorldBlocks};
use crate::game::world::rendering::block_data_at;
use bevy::prelude::*;

/// 找出准星实际命中的电线表面。
pub(super) fn wire_panel_target(
    world: &WorldBlocks,
    target: Option<TargetHit>,
) -> Option<(IVec3, MaterialFace)> {
    let hit = target.filter(|hit| hit.normal != IVec3::ZERO)?;
    let block = world.blocks().get(&hit.pos)?;
    (block.kind.signal_behavior(block.facing) == Some(SignalBehavior::Wire))
        .then(|| (hit.pos, MaterialFace::new(block.id, hit.normal)))
}

/// 从准星目标拾取方块到快捷栏。
pub(super) fn pick_target_block(
    pos: IVec3,
    world: &WorldBlocks,
    placement: &mut PlacementState,
    inventory: &mut InventoryItems,
) {
    let Some(block) = block_data_at(world, pos).filter(|b| inventory.can_take_block(b.kind)) else {
        return;
    };
    if let Some(index) = inventory.hotbar_index_of_block(block.kind) {
        placement.select_slot(index);
    } else {
        inventory.set_hotbar_block(placement.selected, block.kind);
    }
    if can_manual_rotate(block.kind) {
        placement.preview_facing = block.facing;
    }
}

/// 移动、复制与旋转共用起点、终点和朝向插值。
pub(super) fn edit_motion(
    from_pos: IVec3,
    to_pos: IVec3,
    from_facing: Facing,
    block: BlockData,
) -> BlockAnimation {
    BlockAnimation {
        block_id: block.id,
        from_pos,
        to_pos,
        from_facing,
        to_facing: block.facing,
        kind: BlockAnimationKind::Move,
        duration: None,
        progress: None,
    }
}

/// 变体只作用于工厂层，旋转也能更新系统方块。
pub(super) fn change_block(
    tx: &mut EditTx,
    pos: IVec3,
    alternate: bool,
    reverse: bool,
) -> Option<Facing> {
    // 即便新目标不支持旋转，切换目标也要结束上一组旋转。
    tx.history
        .finish_rotation_unless((!alternate).then_some(pos));
    let world = &tx.edit.world;
    let mut block = block_data_at(world, pos)?;
    let from = block.facing;
    let kind = if alternate {
        let original = world.blocks().get(&pos)?.kind;
        block.kind = original.alternate()?;
        if original.alternate_flip_facing() {
            block.facing = from.rotate().rotate();
        }
        EditKind::Cells
    } else {
        if !can_manual_rotate(block.kind) {
            return None;
        }
        block.facing = rotate_facing(from, reverse);
        EditKind::Rotation(pos)
    };
    tx.apply([pos], kind, |world, animations| {
        world.insert(pos, block);
        if !alternate {
            animations.insert(pos, edit_motion(pos, pos, from, block));
        }
    });
    Some(block.facing)
}

/// 按正向或反向旋转朝向。
pub(super) fn rotate_facing(facing: Facing, reverse: bool) -> Facing {
    if reverse {
        facing.rotate_counter()
    } else {
        facing.rotate()
    }
}

/// 预览和放置共用每格的碰撞、贴面和玩家占位校验。
pub(super) fn can_place_block_at(
    pos: IVec3,
    block: BlockData,
    world: &WorldBlocks,
    player_pos: Option<Vec3>,
    normal: IVec3,
) -> bool {
    pos.y >= 0
        && world.can_place_block_kind_at(pos, block.kind)
        && (!block.kind.attaches_to_factory_face()
            || world.can_place_sign_on_face(pos - normal, normal))
        && player_pos.is_none_or(|eye| !player_intersects_block(eye, pos))
}

/// 根据当前世界与建造模式确定可编辑层，框选、删除和面板使用相同权限。
#[derive(Clone, Copy)]
pub(super) struct EditRules {
    pub mode: BuilderMode,
    pub entry: WorldEntryMode,
    pub force: bool,
}

impl EditRules {
    /// 自由世界可编辑所有层，普通游玩只允许修改工厂。
    pub fn unrestricted(self) -> bool {
        self.entry == WorldEntryMode::Free || self.mode == BuilderMode::Edit
    }

    /// 选择快捷栏方块与提交拖动手势时都按当前模式过滤。
    pub fn allows(self, kind: BlockKind) -> bool {
        match (self.entry, self.mode) {
            (WorldEntryMode::Free, _) => {
                kind.is_editable() || kind.is_factory() || kind.is_material()
            }
            (_, BuilderMode::Edit) => kind.is_editable(),
            (_, BuilderMode::Play) => kind.is_factory(),
        }
    }

    /// 获取当前可放置的选中方块。
    pub fn selected(self, item: Option<InventoryItem>, facing: Facing) -> Option<BlockData> {
        let kind = item?.block()?;
        self.allows(kind).then(|| BlockData::new(kind, facing))
    }

    /// 框选与删除共用实体层权限，系统层只允许单独删除。
    pub fn editable(self, block: &BlockData) -> bool {
        self.unrestricted() || block.kind.is_factory()
    }

    /// 删除框与最终提交共用同一批合法格。
    pub fn delete_cells(
        self,
        world: &WorldBlocks,
        bounds: SelectionBounds,
    ) -> impl Iterator<Item = IVec3> {
        bounds.positions().filter(move |pos| {
            world.blocks().get(pos).is_some_and(|b| self.editable(b))
                || (self.unrestricted() && world.system_blocks().contains_key(pos))
        })
    }
}

/// 玩家能否用 R 手动改朝向（有向附着物朝向由贴面决定，不可手转）
pub(super) fn can_manual_rotate(kind: BlockKind) -> bool {
    kind.is_directional() && !kind.attaches_to_factory_face()
}
