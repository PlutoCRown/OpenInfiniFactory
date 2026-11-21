use glam::IVec3;

use crate::blocks::{BlockData, BlockKind, MarkerBehavior};
use crate::world::direction::Facing;
use crate::world::grid::WorldBlocks;

/// 清除并重建全部静态生成的虚拟 marker（焊点 / 钻头等）
pub fn refresh_static_generated_markers(world: &mut WorldBlocks) {
    if world.marker_source_count == 0 && world.generated_marker_count == 0 {
        return;
    }
    world.clear_generated_markers();

    let markers: Vec<(IVec3, MarkerBehavior)> = world
        .blocks
        .iter()
        .filter_map(|(pos, block)| {
            block
                .kind
                .marker_behavior(block.facing)
                .map(|marker| (*pos, marker))
        })
        .chain(world.system_blocks.iter().filter_map(|(pos, block)| {
            block
                .kind
                .marker_behavior(block.facing)
                .map(|marker| (*pos, marker))
        }))
        .collect();

    for (pos, marker) in markers {
        place_generated_marker(world, pos, marker);
    }
}

pub(super) fn run_static_marker_phase(world: &mut WorldBlocks) {
    refresh_static_generated_markers(world);
}

/// 编辑只会改变目标格和相邻来源的输出，保留其余虚方块的身份。
pub fn refresh_edited_markers(world: &mut WorldBlocks, changed: impl IntoIterator<Item = IVec3>) {
    if world.marker_source_count == 0 && world.generated_marker_count == 0 {
        return;
    }
    let offsets = super::signal_offsets();
    let mut targets = std::collections::HashSet::new();
    for pos in changed {
        targets.insert(pos);
        targets.extend(offsets.map(|offset| pos + offset));
    }
    for target in targets {
        let previous = world.system_blocks.get(&target).copied();
        if previous.is_some_and(|block| !block.kind.is_generated_marker()) {
            continue;
        }
        let wanted = marker_for_target(world, target);
        if previous.map(|block| (block.kind, block.facing)) == wanted {
            continue;
        }
        if previous.is_some() {
            world.remove_generated_marker_at(target);
        }
        if let Some((kind, facing)) = wanted {
            world.insert(target, BlockData::new(kind, facing));
        }
    }
}

/// 多个设备输出同格时按邻接方向顺序选取，局部与全量刷新共用。
fn marker_for_target(world: &WorldBlocks, target: IVec3) -> Option<(BlockKind, Facing)> {
    super::signal_offsets().into_iter().find_map(|offset| {
        let origin = target - offset;
        world
            .blocks
            .get(&origin)
            .into_iter()
            .chain(world.system_blocks.get(&origin))
            .filter_map(|block| block.kind.marker_behavior(block.facing))
            .map(marker_placement)
            .find_map(|(direction, kind, facing)| (direction == offset).then_some((kind, facing)))
    })
}

/// 取得标记相对来源的偏移、种类和朝向。
fn marker_placement(marker: MarkerBehavior) -> (IVec3, BlockKind, Facing) {
    match marker {
        MarkerBehavior::WeldPoint { offset, facing } => (offset, BlockKind::WeldPoint, facing),
        MarkerBehavior::DrillHead { offset, facing } => (offset, BlockKind::DrillHead, facing),
    }
}

/// 在空闲的系统层位置放置来源指定的标记。
fn place_generated_marker(world: &mut WorldBlocks, origin: IVec3, marker: MarkerBehavior) {
    let (offset, kind, facing) = marker_placement(marker);
    let pos = origin + offset;
    if world.can_place_virtual_block_at(pos) {
        world.insert(pos, BlockData::new(kind, facing));
    } else if let Some(previous) = world.system_blocks.get(&pos)
        && previous.kind.is_generated_marker()
        && let Some((kind, facing)) = marker_for_target(world, pos)
        && (previous.kind, previous.facing) != (kind, facing)
    {
        world.insert(pos, BlockData::new(kind, facing));
    }
}

#[cfg(test)]
mod tests {
    use super::refresh_static_generated_markers;
    use crate::blocks::{BlockData, BlockKind};
    use crate::world::direction::Facing;
    use crate::world::grid::WorldBlocks;
    use glam::IVec3;

    /// 旋转设备只移动相邻标记，远处设备的标记保持相同身份。
    #[test]
    fn rotating_source_preserves_unrelated_markers() {
        let mut world = WorldBlocks::default();
        let far = IVec3::X * 20;
        for pos in [IVec3::ZERO, far] {
            world.insert(pos, BlockData::new(BlockKind::Welder, Facing::East));
        }
        refresh_static_generated_markers(&mut world);
        let remote = world.system_blocks[&(far + IVec3::X)];
        world.insert(IVec3::ZERO, BlockData::new(BlockKind::Welder, Facing::West));
        super::refresh_edited_markers(&mut world, [IVec3::ZERO]);
        assert!(!world.system_blocks.contains_key(&IVec3::X));
        assert_eq!(
            world.system_blocks[&IVec3::NEG_X].kind,
            BlockKind::WeldPoint
        );
        assert_eq!(world.system_blocks[&(far + IVec3::X)], remote);
        assert_eq!(world.generated_marker_count, 2);
    }

    /// 验证最后一个 marker 来源删除后，遗留生成块仍会被清理
    #[test]
    fn removing_last_marker_source_clears_generated_marker() {
        let mut world = WorldBlocks::default();
        let origin = IVec3::ZERO;
        let marker_pos = IVec3::X;
        world.insert(origin, BlockData::new(BlockKind::Welder, Facing::East));

        refresh_static_generated_markers(&mut world);
        assert_eq!(world.marker_source_count, 1);
        assert_eq!(world.generated_marker_count, 1);
        assert_eq!(
            world.system_blocks.get(&marker_pos).map(|block| block.kind),
            Some(BlockKind::WeldPoint)
        );

        world.remove(&origin);
        refresh_static_generated_markers(&mut world);
        assert_eq!(world.marker_source_count, 0);
        assert_eq!(world.generated_marker_count, 0);
        assert!(!world.system_blocks.contains_key(&marker_pos));
    }
}
