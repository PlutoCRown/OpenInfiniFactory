use super::{
    BlockData, BlockId, BlockKind, Facing, HashMap, HashSet, IVec3, MaterialFace, MovementMark,
    MovementRule, MovingOccupancy, StructureId, StructureKind, StructureState, SuctionLinks,
    VecDeque, WorldBlocks,
};

/// 抬到 range 上一格（range=5 时为第 6 格）后悬停：已出抬升标记范围，靠此抑制重力，避免边缘上下弹跳
pub(super) fn structure_supported_by_lifter(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
) -> bool {
    // Lifter range 固定 5：只查正下方第 6 格，避免全图 / 多段扫描
    structure.iter().any(|pos| {
        let candidate = *pos - IVec3::Y * 6;
        world
            .blocks
            .get(&candidate)
            .is_some_and(|block| block.kind == BlockKind::Lifter)
    })
}

/// 结构是否直接搁在场景或锚定结构上，找到一处即可
fn structure_id_rests_on_stable_support(
    world: &WorldBlocks,
    structures: &StructureState,
    id: StructureId,
) -> bool {
    let Some(structure) = structures.get(id) else {
        return false;
    };
    structure.positions.iter().any(|pos| {
        let below = *pos + IVec3::NEG_Y;
        if below.y < 0 || structure.positions.contains(&below) {
            return false;
        }
        world.is_scene_at(below)
            || structures.id_at(below).is_some_and(|below_id| {
                structures
                    .get(below_id)
                    .is_some_and(|s| s.kind == StructureKind::Factory && s.is_anchored())
            })
    })
}

/// 检查下方支撑链是否最终接到场景或锚定结构，用缓存避免重复扫描
pub(super) fn structure_id_gravity_grounded(
    world: &WorldBlocks,
    structures: &StructureState,
    id: StructureId,
    hard_pusher_head_occupancy: &HashSet<IVec3>,
    memo: &mut HashMap<StructureId, bool>,
) -> bool {
    if let Some(&cached) = memo.get(&id) {
        return cached;
    }
    // 先占位：交错支撑（A 压 B、B 又压到 A）时避免递归环把 worker 打爆
    memo.insert(id, false);
    let Some(structure) = structures.get(id) else {
        memo.insert(id, true);
        return true;
    };
    let mut grounded = false;
    for pos in &structure.positions {
        let below = *pos + IVec3::NEG_Y;
        if below.y < 0 {
            grounded = true;
            break;
        }
        if structure.positions.contains(&below) {
            continue;
        }
        if world.can_move_into_yielding_fragile(below)
            && !hard_pusher_head_occupancy.contains(&below)
        {
            continue;
        }
        if world.is_scene_at(below) {
            grounded = true;
            break;
        }
        if let Some(below_id) = structures.id_at(below) {
            if below_id == id {
                continue;
            }
            if structures
                .get(below_id)
                .is_some_and(|s| s.kind == StructureKind::Factory && s.is_anchored())
            {
                grounded = true;
                break;
            }
            if structure_id_gravity_grounded(
                world,
                structures,
                below_id,
                hard_pusher_head_occupancy,
                memo,
            ) {
                grounded = true;
                break;
            }
        } else {
            // 非结构实体（如活塞头）挡住
            grounded = true;
            break;
        }
    }
    memo.insert(id, grounded);
    grounded
}

/// 检查种子结构自带活塞头的下方是否被阻挡
pub(super) fn hard_pusher_head_blocked_below(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    hard_pusher_head_occupancy: &HashSet<IVec3>,
    own: &HashSet<IVec3>,
) -> bool {
    structure.iter().any(|pos| {
        let Some(block) = world.blocks.get(pos) else {
            return false;
        };
        if !matches!(
            block.kind.movement_rule(block.facing),
            Some(crate::blocks::MovementRule::PoweredTranslate { .. })
        ) {
            return false;
        }
        let head = *pos + block.facing.forward_ivec3();
        if !hard_pusher_head_occupancy.contains(&head) {
            return false;
        }
        let target = head + IVec3::NEG_Y;
        // 活塞头是实体：下方有方块或其它活塞头都算挡住
        target.y < 0
            || (!structure.contains(&target)
                && !own.contains(&target)
                && (!world.can_move_into_yielding_fragile(target)
                    || hard_pusher_head_occupancy.contains(&target)))
    })
}

/// 结构内已伸出推杆的头格（随结构一起平移）
pub(super) fn own_extended_heads(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    hard_pusher_head_occupancy: &HashSet<IVec3>,
) -> HashSet<IVec3> {
    if hard_pusher_head_occupancy.len() < structure.len() {
        return hard_pusher_head_occupancy
            .iter()
            .filter_map(|head| {
                let head_block = world.blocks.get(head)?;
                if head_block.kind != BlockKind::PusherHead {
                    return None;
                }
                let body = *head - head_block.facing.forward_ivec3();
                let block = world.blocks.get(&body)?;
                (structure.contains(&body)
                    && matches!(
                        block.kind.movement_rule(block.facing),
                        Some(MovementRule::PoweredTranslate { .. })
                    )
                    && body + block.facing.forward_ivec3() == *head)
                    .then_some(*head)
            })
            .collect();
    }
    structure
        .iter()
        .filter_map(|pos| {
            let block = world.blocks.get(pos)?;
            if !matches!(
                block.kind.movement_rule(block.facing),
                Some(crate::blocks::MovementRule::PoweredTranslate { .. })
            ) {
                return None;
            }
            let head = *pos + block.facing.forward_ivec3();
            if !hard_pusher_head_occupancy.contains(&head) {
                return None;
            }
            // 必须是本杆的头：面对面时对方头也可能落在同一前格方向上
            let head_block = world.blocks.get(&head)?;
            (head_block.kind == BlockKind::PusherHead
                && head - head_block.facing.forward_ivec3() == *pos)
                .then_some(head)
        })
        .collect()
}

/// 复用自带头集合，统一检查移动体积与活塞头的目标占位
pub(super) fn can_move_pusher_heads(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    offset: IVec3,
    hard_pusher_head_occupancy: &HashSet<IVec3>,
    own: &HashSet<IVec3>,
) -> bool {
    // 取移动体积和头占格中较小的一边，避免大量独立小杆反而扫描全场头集合。
    let volume_clear = if hard_pusher_head_occupancy.len() < structure.len() + own.len() {
        hard_pusher_head_occupancy.iter().all(|head| {
            let from = *head - offset;
            (!structure.contains(&from) && !own.contains(&from))
                || structure.contains(head)
                || own.contains(head)
        })
    } else {
        structure.iter().chain(own.iter()).all(|pos| {
            let target = *pos + offset;
            structure.contains(&target)
                || own.contains(&target)
                || !hard_pusher_head_occupancy.contains(&target)
        })
    };
    volume_clear
        && own.iter().all(|head| {
            let target = *head + offset;
            structure.contains(&target)
                || own.contains(&target)
                || (target.y >= 0
                    && world.can_move_into_yielding_fragile(target)
                    && !hard_pusher_head_occupancy.contains(&target))
        })
}

/// 把结构内推杆的真实伸出头并入移动集合
pub(super) fn with_pusher_heads(world: &WorldBlocks, structure: &HashSet<IVec3>) -> HashSet<IVec3> {
    let mut expanded = structure.clone();
    for &pos in structure {
        let Some(block) = world.blocks.get(&pos) else {
            continue;
        };
        if !matches!(
            block.kind.movement_rule(block.facing),
            Some(MovementRule::PoweredTranslate { .. })
        ) {
            continue;
        }
        let head = pos + block.facing.forward_ivec3();
        // 仅并入「属于该本体」的头；面对面时前格可能是对面杆的头
        if world.blocks.get(&head).is_some_and(|head_block| {
            head_block.kind == BlockKind::PusherHead
                && head - head_block.facing.forward_ivec3() == pos
        }) {
            expanded.insert(head);
        }
    }
    expanded
}

/// 格上是否为真实伸出头（结构平移规划时当空格，碰撞仍走 has_collision）
fn is_pusher_head_at(world: &WorldBlocks, pos: IVec3) -> bool {
    world
        .blocks
        .get(&pos)
        .is_some_and(|block| block.kind == BlockKind::PusherHead)
}

pub(super) fn expanded_move_structure(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    offset: IVec3,
    structures: &StructureState,
    mode: MovementExpansionMode,
    suction: &SuctionLinks,
) -> Option<HashSet<IVec3>> {
    expanded_move_structure_with_occupancy(
        world, structure, offset, structures, mode, suction, None,
    )
}

/// 移动后印花凸出的一格是否撞上外部方块；印花本身不进入世界占用表
#[derive(Clone, Copy)]
pub(in crate::simulation) struct StampCollision {
    pub face: MaterialFace,
    pub target: IVec3,
}

/// 收集结构平移后会撞上的印花面
pub(in crate::simulation) fn stamp_collisions(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    offset: IVec3,
    occupancy: Option<&MovingOccupancy>,
) -> Vec<StampCollision> {
    if offset == IVec3::ZERO || world.material_stamps.is_empty() {
        return Vec::new();
    }
    let parent_ids: HashSet<BlockId> = structure
        .iter()
        .filter_map(|pos| world.blocks.get(pos).map(|block| block.id))
        .filter(|id| !id.is_none())
        .collect();
    let stamp_positions: HashSet<IVec3> = world
        .material_stamps
        .keys()
        .filter(|face| parent_ids.contains(&face.block))
        .filter_map(|face| {
            let parent_pos = structure.iter().find(|pos| {
                world
                    .blocks
                    .get(pos)
                    .is_some_and(|block| block.id == face.block)
            })?;
            Some(*parent_pos + face.normal)
        })
        .collect();
    let moving_volume: HashSet<IVec3> = structure
        .iter()
        .copied()
        .chain(stamp_positions.iter().copied())
        .collect();

    world
        .material_stamps
        .iter()
        .filter(|(face, _)| parent_ids.contains(&face.block))
        .filter_map(|(face, _stamp)| {
            let parent_pos = structure.iter().find(|pos| {
                world
                    .blocks
                    .get(pos)
                    .is_some_and(|block| block.id == face.block)
            })?;
            let stamp_pos = *parent_pos + face.normal;
            let target = stamp_pos + offset;
            if moving_volume.contains(&target)
                || occupancy
                    .and_then(|claims| claims.velocity_at(target))
                    .is_some_and(|velocity| velocity == offset)
                || world.can_move_into(target)
            {
                return None;
            }
            Some(StampCollision {
                face: *face,
                target,
            })
        })
        .collect()
}

/// 展开推动链；`occupancy` 下同向离开的格视为空（不并入），异速占用则失败
pub(in crate::simulation) fn expanded_move_structure_with_occupancy(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    offset: IVec3,
    structures: &StructureState,
    mode: MovementExpansionMode,
    suction: &SuctionLinks,
    occupancy: Option<&MovingOccupancy>,
) -> Option<HashSet<IVec3>> {
    // 零位移只提交活塞伸缩，固定的体格不需要通过运动锚定检查
    if offset == IVec3::ZERO {
        return Some(structure.clone());
    }
    let structure = structures.expand_unanchored_subset(suction, structure)?;
    let structure = with_factory_attachment_children(world, &structure);
    let structure = with_pusher_heads(world, &structure);

    let stamp_collisions = stamp_collisions(world, &structure, offset, occupancy);
    if stamp_collisions
        .iter()
        .any(|collision| !crate::blocks::stamp_def(world.material_stamps[&collision.face]).fragile)
    {
        return None;
    }

    if offset.abs().element_sum() != 1 {
        return can_move_structure_without_push_occupancy(world, &structure, offset, occupancy)
            .then_some(structure);
    }

    let mut queue: VecDeque<IVec3> = structure.iter().copied().collect();
    let mut expanded = structure;
    while let Some(pos) = queue.pop_front() {
        let target = pos + offset;
        if target.y < 0 || expanded.contains(&target) {
            continue;
        }
        if world.can_move_into_yielding_fragile(target) {
            continue;
        }
        if is_pusher_head_at(world, target) {
            continue;
        }
        if let Some(occ) = occupancy {
            if let Some(v) = occ.velocity_at(target) {
                if v == offset {
                    // 独立结构同向离开：不并入，视为可进入
                    continue;
                }
                return None;
            }
        }

        if mode == MovementExpansionMode::Gravity {
            if let Some(sid) = structures.id_at(target) {
                // 下方结构已接地则整条重力链失败；先查 id 再克隆
                if structure_id_rests_on_stable_support(world, structures, sid)
                    || structures
                        .get(sid)
                        .is_some_and(|s| structure_supported_by_lifter(world, &s.positions))
                {
                    return None;
                }
            }
        }
        let block = world.blocks.get(&target)?;
        if !block.kind.is_material() && !block.kind.is_factory() {
            return None;
        }
        let pushed = structures.linked_unanchored_positions_at(suction, target)?;
        let pushed = with_factory_attachment_children(world, &pushed);
        let pushed = with_pusher_heads(world, &pushed);
        for pushed_pos in pushed {
            if expanded.insert(pushed_pos) {
                queue.push_back(pushed_pos);
            }
        }
    }

    can_move_structure_without_push_occupancy(world, &expanded, offset, occupancy)
        .then_some(expanded)
}

fn can_move_structure_without_push_occupancy(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    offset: IVec3,
    occupancy: Option<&MovingOccupancy>,
) -> bool {
    structure.iter().all(|pos| {
        let target = *pos + offset;
        if target.y < 0 {
            return false;
        }
        if structure.contains(&target)
            || world.can_move_into_yielding_fragile(target)
            || is_pusher_head_at(world, target)
        {
            return true;
        }
        if let Some(occ) = occupancy {
            if let Some(v) = occ.velocity_at(target) {
                return v == offset;
            }
        }
        world.is_fragile_material_at(*pos)
    })
}

/// 把工厂附着子格（告示等）并入待移动集合
pub(super) fn with_factory_attachment_children(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
) -> HashSet<IVec3> {
    if world.factory_attachments.is_empty() {
        return structure.clone();
    }
    let mut expanded = structure.clone();
    for &parent_pos in structure {
        let Some(parent) = world
            .blocks
            .get(&parent_pos)
            .filter(|block| !block.id.is_none())
        else {
            continue;
        };
        // 合法占格附着必在宿主相邻面，只检查六格，不因别处告示扫描整张世界。
        for normal in crate::simulation::signal_offsets() {
            let child_pos = parent_pos + normal;
            let Some(child) = world.blocks.get(&child_pos) else {
                continue;
            };
            if world
                .factory_attachments
                .get(&child.id)
                .is_some_and(|attachment| {
                    attachment.parent == parent.id && attachment.parent_face_normal == normal
                })
            {
                expanded.insert(child_pos);
            }
        }
    }
    expanded
}

/// 验证待平移成员的锚定、吸盘关联、推动链和活塞头碰撞
pub(in crate::simulation) fn can_translate_structure(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    offset: IVec3,
    structures: &StructureState,
    suction: &SuctionLinks,
    hard_pusher_head_occupancy: &HashSet<IVec3>,
) -> bool {
    let Some(expanded) = expanded_move_structure(
        world,
        structure,
        offset,
        structures,
        MovementExpansionMode::Normal,
        suction,
    ) else {
        return false;
    };
    let own = own_extended_heads(world, &expanded, hard_pusher_head_occupancy);
    can_move_pusher_heads(world, &expanded, offset, hard_pusher_head_occupancy, &own)
}

/// 仅活在一次设备标记中的固定几何缓存，不跨回合或世界提交复用。
#[derive(Default)]
pub(in crate::simulation) struct MovementGeometryCache {
    full_structure_moves: HashMap<(StructureId, IVec3), Option<HashSet<IVec3>>>,
    #[cfg(test)]
    pub(crate) disabled: bool,
}

/// 子集必然推入本结构其余成员时，复用整结构展开，动态头占用仍逐演员检查。
pub(in crate::simulation) fn can_translate_structure_cached(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    offset: IVec3,
    structures: &StructureState,
    suction: &SuctionLinks,
    hard_pusher_head_occupancy: &HashSet<IVec3>,
    cache: &mut MovementGeometryCache,
) -> bool {
    #[cfg(test)]
    if cache.disabled {
        return can_translate_structure(
            world,
            structure,
            offset,
            structures,
            suction,
            hard_pusher_head_occupancy,
        );
    }
    // 印花依赖原始种子，附着子件会先加入种子；两者都不能凭原始邻格推定整结构必被并入。
    let forced_structure = if offset.abs().element_sum() == 1
        && world.material_stamps.is_empty()
        && world.factory_attachments.is_empty()
    {
        structure
            .iter()
            .next()
            .and_then(|pos| structures.id_at(*pos))
            .filter(|id| {
                structure
                    .iter()
                    .all(|pos| structures.id_at(*pos) == Some(*id))
                    && structure.iter().any(|pos| {
                        let target = *pos + offset;
                        target.y >= 0
                            && !structure.contains(&target)
                            && !world.can_move_into_yielding_fragile(target)
                            && !is_pusher_head_at(world, target)
                            && structures.id_at(target) == Some(*id)
                    })
            })
    } else {
        None
    };
    let Some(id) = forced_structure else {
        return can_translate_structure(
            world,
            structure,
            offset,
            structures,
            suction,
            hard_pusher_head_occupancy,
        );
    };
    let expanded = cache
        .full_structure_moves
        .entry((id, offset))
        .or_insert_with(|| {
            let full_structure = structures.structure_positions(id)?;
            expanded_move_structure(
                world,
                full_structure,
                offset,
                structures,
                MovementExpansionMode::Normal,
                suction,
            )
        });
    let Some(expanded) = expanded else {
        return false;
    };
    let own = own_extended_heads(world, expanded, hard_pusher_head_occupancy);
    can_move_pusher_heads(world, expanded, offset, hard_pusher_head_occupancy, &own)
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(in crate::simulation) enum MovementExpansionMode {
    Normal,
    Gravity,
}

pub(in crate::simulation) fn movement_expansion_mode(
    mark: MovementMark,
    source: Option<BlockId>,
) -> MovementExpansionMode {
    if mark == MovementMark::Vertical && source.is_none() {
        MovementExpansionMode::Gravity
    } else {
        MovementExpansionMode::Normal
    }
}

pub(in crate::simulation) fn can_rotate_structure(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    pivot: IVec3,
    clockwise: bool,
) -> bool {
    if stamp_collisions_for_rotation(world, structure, pivot, clockwise)
        .iter()
        .any(|collision| !crate::blocks::stamp_def(world.material_stamps[&collision.face]).fragile)
    {
        return false;
    }
    structure.iter().all(|pos| {
        let target = rotate_pos_y(*pos, pivot, clockwise);
        target.y >= 0 && (structure.contains(&target) || world.can_place_platform_at(target))
    })
}

/// 收集结构旋转后会撞上的印花面
pub(in crate::simulation) fn stamp_collisions_for_rotation(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    pivot: IVec3,
    clockwise: bool,
) -> Vec<StampCollision> {
    if world.material_stamps.is_empty() {
        return Vec::new();
    }
    let parent_ids: HashSet<BlockId> = structure
        .iter()
        .filter_map(|pos| world.blocks.get(pos).map(|block| block.id))
        .filter(|id| !id.is_none())
        .collect();
    let moving_volume: HashSet<IVec3> = structure
        .iter()
        .map(|pos| rotate_pos_y(*pos, pivot, clockwise))
        .chain(world.material_stamps.keys().filter_map(|face| {
            if !parent_ids.contains(&face.block) {
                return None;
            }
            let parent_pos = structure.iter().find(|pos| {
                world
                    .blocks
                    .get(pos)
                    .is_some_and(|block| block.id == face.block)
            })?;
            Some(
                rotate_pos_y(*parent_pos, pivot, clockwise)
                    + rotate_offset_y(face.normal, clockwise),
            )
        }))
        .collect();

    world
        .material_stamps
        .iter()
        .filter(|(face, _)| parent_ids.contains(&face.block))
        .filter_map(|(face, _)| {
            let parent_pos = structure.iter().find(|pos| {
                world
                    .blocks
                    .get(pos)
                    .is_some_and(|block| block.id == face.block)
            })?;
            let target = rotate_pos_y(*parent_pos, pivot, clockwise)
                + rotate_offset_y(face.normal, clockwise);
            if moving_volume.contains(&target) || world.can_move_into(target) {
                return None;
            }
            Some(StampCollision {
                face: *face,
                target,
            })
        })
        .collect()
}

/// 同步提交旋转后的世界占格、面附着与结构索引
pub(in crate::simulation) fn rotate_structure(
    world: &mut WorldBlocks,
    structures: &mut StructureState,
    structure: &HashSet<IVec3>,
    pivot: IVec3,
    clockwise: bool,
) {
    let was_synced = structures
        .material_topology
        .as_ref()
        .is_some_and(|revision| std::sync::Arc::ptr_eq(revision, &world.material_topology));
    let structure_ids: HashSet<BlockId> = structure
        .iter()
        .filter_map(|pos| world.blocks.get(pos).map(|block| block.id))
        .collect();
    let moves: Vec<(IVec3, IVec3, BlockData)> = structure
        .iter()
        .filter_map(|pos| {
            world.blocks.get(pos).copied().map(|mut block| {
                block.facing = rotate_facing(block.facing, clockwise);
                (*pos, rotate_pos_y(*pos, pivot, clockwise), block)
            })
        })
        .collect();
    world.relocate_blocks(moves);

    // 焊接按 BlockId 无需改写；旋转只更新面附着法线
    let updated_paints: HashMap<_, _> = world
        .material_paints
        .iter()
        .map(|(face, color)| {
            if structure_ids.contains(&face.block) {
                (
                    MaterialFace {
                        block: face.block,
                        normal: rotate_offset_y(face.normal, clockwise),
                    },
                    *color,
                )
            } else {
                (*face, *color)
            }
        })
        .collect();
    world.material_paints = updated_paints;

    // 印花面法线随宿主结构绕 Y 旋转
    let updated_stamps: HashMap<_, _> = world
        .material_stamps
        .iter()
        .map(|(face, stamp)| {
            if structure_ids.contains(&face.block) {
                (
                    MaterialFace {
                        block: face.block,
                        normal: rotate_offset_y(face.normal, clockwise),
                    },
                    *stamp,
                )
            } else {
                (*face, *stamp)
            }
        })
        .collect();
    world.material_stamps = updated_stamps;
    for att in world.factory_attachments.values_mut() {
        if structure_ids.contains(&att.parent) {
            att.parent_face_normal = rotate_offset_y(att.parent_face_normal, clockwise);
        }
    }

    let updated_panels: HashSet<_> = world
        .wire_face_panels
        .iter()
        .map(|face| {
            if structure_ids.contains(&face.block) {
                MaterialFace {
                    block: face.block,
                    normal: rotate_offset_y(face.normal, clockwise),
                }
            } else {
                *face
            }
        })
        .collect();
    if updated_panels != world.wire_face_panels {
        world.wire_face_panels = updated_panels;
        world.topology_revision = world.topology_revision.wrapping_add(1);
        world.invalidate_signal_topology();
    }
    let changed_ids =
        structures.remap_structure_members(structure, |pos| rotate_pos_y(pos, pivot, clockwise));
    for id in changed_ids {
        structures.clear_gravity_support(id);
        structures.rebuild_deform_for(world, id);
    }
    if was_synced {
        structures.material_topology = Some(world.material_topology.clone());
    }
}

pub(in crate::simulation) fn rotate_pos_y(pos: IVec3, pivot: IVec3, clockwise: bool) -> IVec3 {
    let rel = pos - pivot;
    pivot + rotate_offset_y(rel, clockwise)
}

fn rotate_offset_y(offset: IVec3, clockwise: bool) -> IVec3 {
    if clockwise {
        IVec3::new(-offset.z, offset.y, offset.x)
    } else {
        IVec3::new(offset.z, offset.y, -offset.x)
    }
}

pub(super) fn rotate_facing(facing: Facing, clockwise: bool) -> Facing {
    if clockwise {
        facing.rotate()
    } else {
        facing.rotate_counter()
    }
}

/// 缓存与集合反查应与未缓存、逐移动成员检查保持一致。
#[cfg(test)]
mod geometry_cache_tests {
    use super::*;

    /// 附着告示先随局部种子移动，不能因同结构别处锚定而错误拒绝这次局部平移。
    #[test]
    fn attached_child_in_seed_direction_does_not_force_full_structure() {
        let mut world = WorldBlocks::default();
        let a = IVec3::new(0, 2, 0);
        let b = a + IVec3::X;
        let c = a + IVec3::Z;
        for pos in [a, c] {
            world.insert(pos, BlockData::new(BlockKind::Platform, Facing::North));
        }
        world.insert(b, BlockData::new(BlockKind::Sign, Facing::North));
        world.insert(
            c + IVec3::NEG_Y,
            BlockData::new(
                BlockKind::Scene(crate::blocks::fallback_scene_id()),
                Facing::North,
            ),
        );
        world.attach_factory_child(world.blocks[&b].id, world.blocks[&a].id, IVec3::X);
        let mut structures = StructureState::default();
        structures.rebuild_for_simulation(&world);
        let id = structures.id_at(a).unwrap();
        let old_positions = structures.structure_positions(id).unwrap().clone();
        structures.replace_structure_positions(&world, &old_positions, HashSet::from([a, b, c]));
        assert!(structures.get(id).unwrap().anchored_members.contains(&c));
        assert_eq!(structures.id_at(a), structures.id_at(b));
        let seed = HashSet::from([a]);
        let links = SuctionLinks::default();
        let heads = HashSet::new();
        assert!(can_translate_structure(
            &world,
            &seed,
            IVec3::X,
            &structures,
            &links,
            &heads
        ));
        let mut cache = MovementGeometryCache::default();
        assert!(can_translate_structure_cached(
            &world,
            &seed,
            IVec3::X,
            &structures,
            &links,
            &heads,
            &mut cache
        ));
        assert!(cache.full_structure_moves.is_empty());
    }

    /// 从头反查宿主须与从宿主逐一找头等价，不能误认面对面或虚拟占位。
    #[test]
    fn adaptive_own_heads_match_body_reference() {
        let mut world = WorldBlocks::default();
        for (x, kind, facing) in [
            (0, BlockKind::Pusher, Facing::East),
            (1, BlockKind::PusherHead, Facing::East),
            (2, BlockKind::Pusher, Facing::West),
            (4, BlockKind::Blocker, Facing::East),
            (5, BlockKind::PusherHead, Facing::East),
            (7, BlockKind::Platform, Facing::East),
        ] {
            world.insert(IVec3::new(x, 2, 0), BlockData::new(kind, facing));
        }
        let bodies = [
            IVec3::new(0, 2, 0),
            IVec3::new(2, 2, 0),
            IVec3::new(4, 2, 0),
            IVec3::new(7, 2, 0),
        ];
        for bits in 0..16 {
            let structure: HashSet<_> = bodies
                .iter()
                .enumerate()
                .filter_map(|(index, pos)| ((bits & (1 << index)) != 0).then_some(*pos))
                .collect();
            for heads in [
                HashSet::new(),
                HashSet::from([IVec3::new(1, 2, 0)]),
                HashSet::from([
                    IVec3::new(1, 2, 0),
                    IVec3::new(5, 2, 0),
                    IVec3::new(8, 2, 0),
                ]),
            ] {
                let reference: HashSet<_> = structure
                    .iter()
                    .filter_map(|pos| {
                        let block = world.blocks.get(pos)?;
                        if !matches!(
                            block.kind.movement_rule(block.facing),
                            Some(MovementRule::PoweredTranslate { .. })
                        ) {
                            return None;
                        }
                        let head = *pos + block.facing.forward_ivec3();
                        let head_block = world.blocks.get(&head)?;
                        (heads.contains(&head)
                            && head_block.kind == BlockKind::PusherHead
                            && head - head_block.facing.forward_ivec3() == *pos)
                            .then_some(head)
                    })
                    .collect();
                assert_eq!(own_extended_heads(&world, &structure, &heads), reference);
            }
        }
    }

    /// 已缓存固定几何后，演员增删临时头占格仍应立刻改变碰撞结果。
    #[test]
    fn cached_geometry_rechecks_dynamic_heads() {
        let mut world = WorldBlocks::default();
        for x in 0..3 {
            world.insert(
                IVec3::new(x, 2, 0),
                BlockData::new(BlockKind::Platform, Facing::North),
            );
        }
        let mut structures = StructureState::default();
        structures.rebuild_for_simulation(&world);
        let seed = HashSet::from([IVec3::new(0, 2, 0)]);
        let links = SuctionLinks::default();
        let mut cache = MovementGeometryCache::default();
        for (heads, expected) in [
            (HashSet::new(), true),
            (HashSet::from([IVec3::new(3, 2, 0)]), false),
            (HashSet::from([IVec3::new(2, 2, 0)]), true),
            (HashSet::new(), true),
        ] {
            assert_eq!(
                can_translate_structure(&world, &seed, IVec3::X, &structures, &links, &heads),
                expected
            );
            assert_eq!(
                can_translate_structure_cached(
                    &world,
                    &seed,
                    IVec3::X,
                    &structures,
                    &links,
                    &heads,
                    &mut cache
                ),
                expected
            );
        }
        assert_eq!(cache.full_structure_moves.len(), 1);
    }

    /// 各种局部种子、外部材料链和活塞头的几何展开与参考实现逐项一致。
    #[test]
    fn cached_geometry_matches_all_small_subsets() {
        for variant in 0..4 {
            let mut world = WorldBlocks::default();
            for x in 0..4 {
                let kind = if variant == 1 {
                    BlockKind::Blocker
                } else {
                    BlockKind::Platform
                };
                world.insert(IVec3::new(x, 2, 0), BlockData::new(kind, Facing::East));
            }
            world.insert(
                IVec3::new(2, 2, 1),
                BlockData::new(BlockKind::Platform, Facing::North),
            );
            world.insert(
                IVec3::new(3, 2, 1),
                BlockData::new(BlockKind::Platform, Facing::North),
            );
            if variant == 2 {
                world.insert(
                    IVec3::new(4, 2, 0),
                    BlockData::new(
                        BlockKind::Material(crate::blocks::MaterialBlockId(0)),
                        Facing::North,
                    ),
                );
            }
            if variant == 3 {
                world.insert(
                    IVec3::new(3, 2, 0),
                    BlockData::new(BlockKind::Pusher, Facing::East),
                );
                world.insert(
                    IVec3::new(4, 2, 0),
                    BlockData::new(BlockKind::PusherHead, Facing::East),
                );
            }
            let mut structures = StructureState::default();
            structures.rebuild_for_simulation(&world);
            let links = SuctionLinks::default();
            let candidates = [
                IVec3::new(0, 2, 0),
                IVec3::new(1, 2, 0),
                IVec3::new(2, 2, 0),
                IVec3::new(3, 2, 0),
                IVec3::new(2, 2, 1),
                IVec3::new(3, 2, 1),
            ];
            let mut cache = MovementGeometryCache::default();
            for bits in 1..(1 << candidates.len()) {
                let subset = candidates
                    .iter()
                    .enumerate()
                    .filter_map(|(index, pos)| ((bits & (1 << index)) != 0).then_some(*pos))
                    .collect();
                for offset in [
                    IVec3::X,
                    IVec3::NEG_X,
                    IVec3::Z,
                    IVec3::NEG_Z,
                    IVec3::Y,
                    IVec3::NEG_Y,
                ] {
                    for heads in [
                        HashSet::new(),
                        HashSet::from([IVec3::new(4, 2, 0)]),
                        HashSet::from([
                            IVec3::new(-1, 2, 0),
                            IVec3::new(1, 2, 1),
                            IVec3::new(3, 2, 2),
                        ]),
                    ] {
                        assert_eq!(
                            can_translate_structure_cached(
                                &world,
                                &subset,
                                offset,
                                &structures,
                                &links,
                                &heads,
                                &mut cache
                            ),
                            can_translate_structure(
                                &world,
                                &subset,
                                offset,
                                &structures,
                                &links,
                                &heads
                            ),
                            "variant={variant} bits={bits} offset={offset:?} heads={heads:?}"
                        );
                    }
                }
            }
        }
    }

    /// 头数量多或少时的集合反查，与旧逐移动成员参考在正负和零位移上相同。
    #[test]
    fn adaptive_head_collision_matches_volume_reference() {
        let world = WorldBlocks::default();
        let candidates = [
            IVec3::new(0, 2, 0),
            IVec3::new(1, 2, 0),
            IVec3::new(2, 2, 0),
            IVec3::new(0, 2, 1),
            IVec3::new(1, 2, 1),
        ];
        for volume_bits in 0..32 {
            let structure: HashSet<_> = candidates
                .iter()
                .enumerate()
                .filter_map(|(index, pos)| ((volume_bits & (1 << index)) != 0).then_some(*pos))
                .collect();
            for head_bits in 0..32 {
                let heads: HashSet<_> = candidates
                    .iter()
                    .enumerate()
                    .filter_map(|(index, pos)| ((head_bits & (1 << index)) != 0).then_some(*pos))
                    .collect();
                for own in [HashSet::new(), HashSet::from([IVec3::new(2, 2, 1)])] {
                    for offset in [IVec3::ZERO, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Y] {
                        let reference = structure.iter().chain(own.iter()).all(|pos| {
                            let target = *pos + offset;
                            structure.contains(&target)
                                || own.contains(&target)
                                || !heads.contains(&target)
                        }) && own.iter().all(|head| {
                            let target = *head + offset;
                            structure.contains(&target)
                                || own.contains(&target)
                                || (target.y >= 0
                                    && world.can_move_into_yielding_fragile(target)
                                    && !heads.contains(&target))
                        });
                        assert_eq!(
                            can_move_pusher_heads(&world, &structure, offset, &heads, &own),
                            reference
                        );
                    }
                }
            }
        }
    }
}

/// 附着展开须保持合法的多子件、移动后关系和相邻独立方块的隔离。
#[cfg(test)]
mod attachment_tests {
    use super::*;

    /// 只带走本宿主的两个附着告示，不能误带相邻的其它宿主告示或普通方块。
    #[test]
    fn attachment_expansion_includes_all_children_but_not_unrelated_neighbors() {
        let mut world = WorldBlocks::default();
        let parent = IVec3::new(0, 2, 0);
        let east_child = parent + IVec3::X;
        let north_child = parent + IVec3::NEG_Z;
        let other_parent = parent + IVec3::NEG_X * 2;
        let unrelated_child = parent + IVec3::NEG_X;
        for pos in [parent, other_parent, parent + IVec3::Y] {
            world.insert(pos, BlockData::new(BlockKind::Platform, Facing::North));
        }
        for pos in [east_child, north_child, unrelated_child] {
            world.insert(pos, BlockData::new(BlockKind::Sign, Facing::North));
        }
        let parent_id = world.blocks[&parent].id;
        world.attach_factory_child(world.blocks[&east_child].id, parent_id, IVec3::X);
        world.attach_factory_child(world.blocks[&north_child].id, parent_id, IVec3::NEG_Z);
        world.attach_factory_child(
            world.blocks[&unrelated_child].id,
            world.blocks[&other_parent].id,
            IVec3::X,
        );
        assert_eq!(
            with_factory_attachment_children(&world, &HashSet::from([parent])),
            HashSet::from([parent, east_child, north_child])
        );
        assert_eq!(
            with_factory_attachment_children(&world, &HashSet::from([other_parent])),
            HashSet::from([other_parent, unrelated_child])
        );
    }

    /// 平移和旋转保持 BlockId 与面法线后，展开仍只跟随移动后的宿主。
    #[test]
    fn attachment_expansion_follows_translation_and_rotated_faces() {
        let mut world = WorldBlocks::default();
        let parent = IVec3::new(0, 2, 0);
        let child = parent + IVec3::X;
        world.insert(parent, BlockData::new(BlockKind::Platform, Facing::North));
        world.insert(child, BlockData::new(BlockKind::Sign, Facing::North));
        world.attach_factory_child(world.blocks[&child].id, world.blocks[&parent].id, IVec3::X);
        let translated = IVec3::new(0, 0, 4);
        let moves = [parent, child]
            .into_iter()
            .map(|pos| (pos, pos + translated, world.blocks[&pos]))
            .collect();
        world.relocate_blocks(moves);
        let moving =
            with_factory_attachment_children(&world, &HashSet::from([parent + translated]));
        assert_eq!(
            moving,
            HashSet::from([parent + translated, child + translated])
        );
        let mut structures = StructureState::default();
        structures.rebuild_for_runtime(&world);
        rotate_structure(&mut world, &mut structures, &moving, IVec3::ZERO, true);
        let rotated_parent = IVec3::new(-4, 2, 0);
        assert_eq!(
            with_factory_attachment_children(&world, &HashSet::from([rotated_parent])),
            HashSet::from([rotated_parent, rotated_parent + IVec3::Z])
        );
    }
}
