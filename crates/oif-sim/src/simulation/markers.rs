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

/// 编辑只会改变目标格和相邻来源的输出，保留其余虚方块的身份。
pub fn refresh_edited_markers(world: &mut WorldBlocks, changed: impl IntoIterator<Item = IVec3>) {
    if world.marker_source_count == 0 && world.generated_marker_count == 0 {
        return;
    }
    let offsets = crate::world::direction::FACE_NORMALS;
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
    crate::world::direction::FACE_NORMALS
        .into_iter()
        .find_map(|offset| {
            let origin = target - offset;
            world
                .blocks
                .get(&origin)
                .into_iter()
                .chain(world.system_blocks.get(&origin))
                .filter_map(|block| block.kind.marker_behavior(block.facing))
                .map(marker_placement)
                .find_map(|(direction, kind, facing)| {
                    (direction == offset).then_some((kind, facing))
                })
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
