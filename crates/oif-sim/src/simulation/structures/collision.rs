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
    let grounded = structures.get(id).is_none_or(|structure| {
        structure.positions.iter().any(|&pos| {
            let below = pos + IVec3::NEG_Y;
            if below.y < 0 {
                return true;
            }
            if structure.positions.contains(&below)
                || (world.can_move_into_yielding_fragile(below)
                    && !hard_pusher_head_occupancy.contains(&below))
            {
                return false;
            }
            if world.is_scene_at(below) {
                return true;
            }
            // 非结构实体（如活塞头）可直接支撑；循环中的已访问分支由 memo 截断。
            let Some(other) = structures.id_at(below) else {
                return true;
            };
            other != id
                && (structures
                    .get(other)
                    .is_some_and(|s| s.kind == StructureKind::Factory && s.is_anchored())
                    || structure_id_gravity_grounded(
                        world,
                        structures,
                        other,
                        hard_pusher_head_occupancy,
                        memo,
                    ))
        })
    });
    memo.insert(id, grounded);
    grounded
}

/// 以同一视图查询结构、自带杆头和本回合已预定的头格。
pub(super) struct StructureFootprint<'a> {
    world: &'a WorldBlocks,
    cells: &'a HashSet<IVec3>,
    heads: &'a HashSet<IVec3>,
    pub(super) own: HashSet<IVec3>,
}

/// 在动态杆头占位上判断平移和让位。
impl<'a> StructureFootprint<'a> {
    /// 几何缓存只保存成员，动态占位和真实杆头在每次判定前重新关联。
    pub(super) fn new(
        world: &'a WorldBlocks,
        cells: &'a HashSet<IVec3>,
        heads: &'a HashSet<IVec3>,
    ) -> Self {
        let own = own_extended_heads(world, cells, heads);
        Self {
            world,
            cells,
            heads,
            own,
        }
    }

    /// 下落还要检查前格被对向杆头占用的情况。
    pub(super) fn blocked_below(&self) -> bool {
        !self.heads.is_empty()
            && self
                .cells
                .iter()
                .filter_map(|&pos| head_at(self.world, pos))
                .filter(|head| self.heads.contains(head))
                .any(|head| {
                    let target = head + IVec3::NEG_Y;
                    target.y < 0 || (!self.contains(target) && !self.clear(target))
                })
    }

    /// 自带头和实体成员共享移动体积。
    fn contains(&self, pos: IVec3) -> bool {
        self.cells.contains(&pos) || self.own.contains(&pos)
    }

    /// 已确认边界的外部目标须允许让位且没有其它杆头。
    fn clear(&self, pos: IVec3) -> bool {
        !self.heads.contains(&pos) && self.world.can_move_into_yielding_fragile(pos)
    }

    /// 只遍历较小一侧，正向检测目标格或从头格反查来源。
    pub(super) fn can_translate(&self, offset: IVec3) -> bool {
        let free = if self.heads.len() < self.cells.len() + self.own.len() {
            self.heads
                .iter()
                .all(|&head| !self.contains(head - offset) || self.contains(head))
        } else {
            self.cells.iter().chain(&self.own).all(|&pos| {
                let target = pos + offset;
                self.contains(target) || !self.heads.contains(&target)
            })
        };
        free && self.own.iter().all(|&head| {
            let target = head + offset;
            self.contains(target) || (target.y >= 0 && self.clear(target))
        })
    }
}

/// 由推杆本体找出头格，允许头尚未实际生成。
fn head_at(world: &WorldBlocks, pos: IVec3) -> Option<IVec3> {
    let block = world.blocks.get(&pos)?;
    matches!(
        block.kind.movement_rule(block.facing),
        Some(MovementRule::PoweredTranslate { .. })
    )
    .then(|| pos + block.facing.forward_ivec3())
}

/// 真实头必须指回原杆，防止面对面的推杆误认对方的头。
fn attached_head(world: &WorldBlocks, pos: IVec3) -> Option<IVec3> {
    let head = head_at(world, pos)?;
    let block = world.blocks.get(&head)?;
    (block.kind == BlockKind::PusherHead && head - block.facing.forward_ivec3() == pos)
        .then_some(head)
}

/// 从实体或头格较少的一侧检索本结构的真实伸出头。
pub(super) fn own_extended_heads(
    world: &WorldBlocks,
    cells: &HashSet<IVec3>,
    heads: &HashSet<IVec3>,
) -> HashSet<IVec3> {
    if heads.len() < cells.len() {
        return heads
            .iter()
            .filter_map(|&head| {
                let block = world.blocks.get(&head)?;
                if block.kind != BlockKind::PusherHead {
                    return None;
                }
                let body = head - block.facing.forward_ivec3();
                (cells.contains(&body) && head_at(world, body) == Some(head)).then_some(head)
            })
            .collect();
    }
    cells
        .iter()
        .filter_map(|&pos| attached_head(world, pos))
        .filter(|head| heads.contains(head))
        .collect()
}

/// 一并展开附着子格和真实伸出的杆头。
fn moving_members(world: &WorldBlocks, cells: HashSet<IVec3>) -> HashSet<IVec3> {
    let mut members = with_factory_attachment_children(world, cells);
    let heads: Vec<_> = members
        .iter()
        .filter_map(|&pos| attached_head(world, pos))
        .collect();
    members.extend(heads);
    members
}

/// 格上是否为真实伸出头（结构平移规划时当空格，碰撞仍走 has_collision）
fn is_pusher_head_at(world: &WorldBlocks, pos: IVec3) -> bool {
    world
        .blocks
        .get(&pos)
        .is_some_and(|block| block.kind == BlockKind::PusherHead)
}

/// 未进入异速占位仲裁时，在当前世界上展开推动链。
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

/// 按印花原序逐个返回碰撞，试算可在首个刚性碰撞时停止。
pub(in crate::simulation) fn stamp_collisions(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    offset: IVec3,
    occupancy: Option<&MovingOccupancy>,
) -> impl Iterator<Item = StampCollision> {
    let stamps = if offset == IVec3::ZERO || world.material_stamps.is_empty() {
        Vec::new()
    } else {
        moving_stamps(world, structure)
    };
    let occupied: HashSet<_> = stamps.iter().map(|(_, pos)| *pos).collect();
    stamps.into_iter().filter_map(move |(face, pos)| {
        let target = pos + offset;
        (!structure.contains(&target)
            && !occupied.contains(&target)
            && occupancy.and_then(|claims| claims.velocity_at(target)) != Some(offset)
            && !world.can_move_into(target))
        .then_some(StampCollision { face, target })
    })
}

/// 按方块身份定位印花，避免为每个面重复扫描结构。
fn moving_stamps(world: &WorldBlocks, structure: &HashSet<IVec3>) -> Vec<(MaterialFace, IVec3)> {
    let mut parents = HashMap::new();
    for &pos in structure {
        if let Some(block) = world.blocks.get(&pos).filter(|block| !block.id.is_none()) {
            parents.entry(block.id).or_insert(pos);
        }
    }
    world
        .material_stamps
        .keys()
        .filter_map(|&face| Some((face, *parents.get(&face.block)? + face.normal)))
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
    let structure = moving_members(world, structure);

    if stamp_collisions(world, &structure, offset, occupancy)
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
        if target.y < 0 {
            return None;
        }
        if expanded.contains(&target)
            || world.can_move_into_yielding_fragile(target)
            || is_pusher_head_at(world, target)
        {
            continue;
        }
        if let Some(v) = occupancy.and_then(|claims| claims.velocity_at(target)) {
            if v == offset {
                continue;
            }
            return None;
        }
        if mode == MovementExpansionMode::Gravity
            && let Some(sid) = structures.id_at(target)
            && (structure_id_rests_on_stable_support(world, structures, sid)
                || structures
                    .get(sid)
                    .is_some_and(|s| structure_supported_by_lifter(world, &s.positions)))
        {
            return None;
        }
        let block = world.blocks.get(&target)?;
        if !block.kind.is_material() && !block.kind.is_factory() {
            return None;
        }
        let pushed = structures.linked_unanchored_positions_at(suction, target)?;
        let pushed = moving_members(world, pushed);
        for pushed_pos in pushed {
            if expanded.insert(pushed_pos) {
                queue.push_back(pushed_pos);
            }
        }
    }

    can_move_structure_without_push_occupancy(world, &expanded, offset, occupancy)
        .then_some(expanded)
}

/// 推动链展开后，正式仲裁必须检查异速占位，试算才允许脆弱成员自行碎裂。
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
        if structure.contains(&target) {
            return true;
        }
        if let Some(v) = occupancy.and_then(|claims| claims.velocity_at(target)) {
            return v == offset;
        }
        world.can_move_into_yielding_fragile(target)
            || is_pusher_head_at(world, target)
            || (occupancy.is_none() && world.is_fragile_material_at(*pos))
    })
}

/// 把工厂附着子格（告示等）并入待移动集合
pub(super) fn with_factory_attachment_children(
    world: &WorldBlocks,
    structure: HashSet<IVec3>,
) -> HashSet<IVec3> {
    if world.factory_attachments.is_empty() {
        return structure;
    }
    let mut expanded = structure.clone();
    for parent_pos in structure {
        let Some(parent) = world
            .blocks
            .get(&parent_pos)
            .filter(|block| !block.id.is_none())
        else {
            continue;
        };
        // 合法占格附着必在宿主相邻面，只检查六格，不因别处告示扫描整张世界。
        for normal in crate::world::direction::FACE_NORMALS {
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
    StructureFootprint::new(world, &expanded, hard_pusher_head_occupancy).can_translate(offset)
}

/// 仅活在一次设备标记中的固定几何缓存，不跨回合或世界提交复用。
#[derive(Default)]
pub(in crate::simulation) struct MovementGeometryCache {
    full_structure_moves: HashMap<(StructureId, IVec3), Option<HashSet<IVec3>>>,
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
    cache
        .full_structure_moves
        .entry((id, offset))
        .or_insert_with(|| {
            expanded_move_structure(
                world,
                structures.structure_positions(id)?,
                offset,
                structures,
                MovementExpansionMode::Normal,
                suction,
            )
        })
        .as_ref()
        .is_some_and(|expanded| {
            StructureFootprint::new(world, expanded, hard_pusher_head_occupancy)
                .can_translate(offset)
        })
}

/// 重力推动还需判断下层结构是否已有稳定支撑。
#[derive(Clone, Copy, Eq, PartialEq)]
pub(in crate::simulation) enum MovementExpansionMode {
    Normal,
    Gravity,
}

/// 无来源的垂直运动表示重力，有来源则为抬升。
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

/// 确认旋转后的所有外部格都可容纳实体。
pub(in crate::simulation) fn can_rotate_structure(
    world: &WorldBlocks,
    structure: &HashSet<IVec3>,
    pivot: IVec3,
    clockwise: bool,
) -> bool {
    // 旋转时印花及其目标随宿主一同旋转，始终属于同一移动体积，不参与外部格判定。
    structure.iter().all(|pos| {
        let target = rotate_pos_y(*pos, pivot, clockwise);
        target.y >= 0 && (structure.contains(&target) || world.can_place_platform_at(target))
    })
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

    // 焊接按身份保持不变，漆面、印花和接线面板共用相同的法线变换。
    let rotate_face = |mut face: MaterialFace| {
        if structure_ids.contains(&face.block) {
            face.normal = rotate_offset_y(face.normal, clockwise);
        }
        face
    };
    world.material_paints = world
        .material_paints
        .iter()
        .map(|(&face, &color)| (rotate_face(face), color))
        .collect();
    world.material_stamps = world
        .material_stamps
        .iter()
        .map(|(&face, &stamp)| (rotate_face(face), stamp))
        .collect();
    for att in world.factory_attachments.values_mut() {
        if structure_ids.contains(&att.parent) {
            att.parent_face_normal = rotate_offset_y(att.parent_face_normal, clockwise);
        }
    }

    let updated_panels: HashSet<_> = world
        .wire_face_panels
        .iter()
        .copied()
        .map(rotate_face)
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
