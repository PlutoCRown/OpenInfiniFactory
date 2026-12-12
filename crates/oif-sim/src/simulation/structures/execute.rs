use super::{
    BlockData, BlockId, BlockKind, BlockMotion, BlockMotionKind, Facing, HashMap, HashSet, IVec3,
    MovementExpansionMode, MovementHistory, PusherActor, PusherAnimationKind, PusherMotion,
    StructureFootprint, StructureId, StructureMove, StructureState, SuctionLinks, WorldBlocks,
    can_rotate_structure, expanded_move_structure, movement_expansion_mode, own_extended_heads,
    rotate_facing, rotate_pos_y, rotate_structure, stamp_collisions,
    with_factory_attachment_children,
};
use crate::simulation::{BreakCause, BreakDebris};
use std::borrow::Cow;

/// 在提交位姿前按平移计划收集并一次移除脆弱材料和印花。
pub(in crate::simulation) fn apply_fragile_shatter_before_execute(
    world: &mut WorldBlocks,
    moves: &mut [StructureMove],
    structures: &mut StructureState,
) -> Vec<BreakDebris> {
    let mut shatter = HashMap::new();
    let mut shatter_stamps = HashMap::new();
    for movement in moves.iter() {
        // 旋转时附着面始终包含在旋转体积中，只有平移可能造成脆弱碎裂。
        let StructureMove::Translate {
            structure,
            offset,
            actors,
            ..
        } = movement
        else {
            continue;
        };
        for actor in actors {
            if matches!(actor.animation, PusherAnimationKind::Extend)
                && let Some(block) = world.blocks.get(&actor.pos)
            {
                let head = actor.pos + block.facing.forward_ivec3();
                if world.is_fragile_material_at(head) {
                    shatter.insert(head, block.facing.forward_ivec3());
                }
            }
        }
        if *offset == IVec3::ZERO {
            continue;
        }
        for &pos in structure {
            let target = pos + *offset;
            if structure.contains(&target) {
                continue;
            }
            if world.is_fragile_material_at(target) {
                shatter.entry(target).or_insert(*offset);
            }
            if world.is_fragile_material_at(pos)
                && target.y >= 0
                && !world.can_move_into_yielding_fragile(target)
            {
                // 运动中的脆性材料撞墙时，阻力来自运动前方。
                shatter.entry(pos).or_insert(-*offset);
            }
        }
        let collisions = stamp_collisions(world, structure, *offset, None);
        for collision in collisions {
            if let Some(&stamp) = world.material_stamps.get(&collision.face)
                && crate::blocks::stamp_def(stamp).fragile
            {
                shatter_stamps.insert(
                    collision.face,
                    BreakDebris {
                        pos: collision.target - *offset,
                        block: BlockData::new(BlockKind::Stamp(stamp), Facing::North),
                        cause: BreakCause::Crush {
                            direction: -*offset,
                        },
                    },
                );
            }
        }
    }
    if shatter.is_empty() && shatter_stamps.is_empty() {
        return Vec::new();
    }

    let mut debris = Vec::new();
    let mut affected: HashMap<StructureId, HashSet<IVec3>> = HashMap::new();
    for (pos, &direction) in &shatter {
        if let Some(block) = world.blocks.get(pos).copied() {
            if block.kind.is_material() {
                debris.push(BreakDebris {
                    pos: *pos,
                    block,
                    cause: BreakCause::Crush { direction },
                });
            }
        }
        if let Some(id) = structures.id_at(*pos) {
            affected.entry(id).or_default().insert(*pos);
        }
        world.remove(pos);
    }
    let shattered_stamps = !shatter_stamps.is_empty();
    for (face, event) in shatter_stamps {
        world.material_stamps.remove(&face);
        debris.push(event);
    }
    if shattered_stamps {
        world.topology_revision = world.topology_revision.wrapping_add(1);
    }
    for (id, removed) in affected {
        let Some(old) = structures.structure_positions(id).cloned() else {
            continue;
        };
        let new_positions: HashSet<IVec3> = old.difference(&removed).copied().collect();
        structures.replace_structure_positions(world, &old, new_positions);
    }
    for movement in moves.iter_mut() {
        match movement {
            StructureMove::Translate { structure, .. }
            | StructureMove::Rotate { structure, .. } => {
                for pos in shatter.keys() {
                    structure.remove(pos);
                }
            }
        }
    }
    debris
}

/// 已提交运动的起终格、方块动画和推杆身份位置。
#[derive(Default)]
struct AppliedMotion {
    moved: HashSet<IVec3>,
    animations: HashMap<IVec3, BlockMotion>,
    actor_positions: HashMap<BlockId, IVec3>,
}

impl AppliedMotion {
    /// 按本体最新位置解析本次要释放的头格。
    fn retracting_heads(
        &self,
        world: &WorldBlocks,
        actors: &[PusherActor],
    ) -> impl Iterator<Item = IVec3> {
        actors.iter().filter_map(move |actor| {
            if !matches!(actor.animation, PusherAnimationKind::Retract) {
                return None;
            }
            let pos = self
                .actor_positions
                .get(&actor.id)
                .copied()
                .unwrap_or(actor.pos);
            Some(pos + world.blocks.get(&pos)?.facing.forward_ivec3())
        })
    }

    /// 移动前一次遍历同步占位、演员坐标与动画；平移头格仅占位，不单独播放动画。
    fn record(
        &mut self,
        world: &WorldBlocks,
        cells: &HashSet<IVec3>,
        kind: BlockMotionKind,
        target: impl Fn(IVec3) -> IVec3,
    ) {
        for &from_pos in cells {
            let to_pos = target(from_pos);
            self.moved.insert(from_pos);
            self.moved.insert(to_pos);
            let Some(block) = world.blocks.get(&from_pos) else {
                continue;
            };
            if let Some(pos) = self.actor_positions.get_mut(&block.id) {
                *pos = to_pos;
            }
            let to_facing = match kind {
                BlockMotionKind::Rotate { clockwise, .. } => rotate_facing(block.facing, clockwise),
                BlockMotionKind::Move if block.kind == BlockKind::PusherHead => continue,
                _ => block.facing,
            };
            self.animations.insert(
                to_pos,
                BlockMotion {
                    block_id: block.id,
                    from_pos,
                    to_pos,
                    from_facing: block.facing,
                    to_facing,
                    kind,
                },
            );
        }
    }
}

/// 按优先级依次提交可执行的动作，真实位移同时锁定起终格，伸缩动画额外抑制整组重力。
pub(in crate::simulation) fn execute_structure_moves_with_pushers(
    world: &mut WorldBlocks,
    moves: Vec<StructureMove>,
    structures: &mut StructureState,
    history: &mut MovementHistory,
    mut heads: HashSet<IVec3>,
    suction: &SuctionLinks,
) -> (
    HashMap<IVec3, BlockMotion>,
    HashMap<IVec3, PusherMotion>,
    HashMap<BlockId, (IVec3, bool)>,
) {
    let mut applied = AppliedMotion::default();
    let mut gravity_held = HashSet::<IVec3>::new();
    let mut gravity_held_structures = HashSet::new();
    let mut acting_bodies = HashSet::new();
    let mut pusher_animations = HashMap::new();
    let mut extension_commits = HashMap::new();
    applied.actor_positions.extend(
        moves
            .iter()
            .flat_map(StructureMove::actors)
            .map(|a| (a.id, a.pos)),
    );
    // 先逻辑释放所有收回头，允许对向伸缩共用中间格。
    for movement in &moves {
        for head in applied.retracting_heads(world, movement.actors()) {
            heads.remove(&head);
        }
    }
    for movement in moves {
        let source = movement.source();
        let structure_id = movement.structure_id();
        match movement {
            StructureMove::Translate {
                structure: seed,
                offset,
                mut actors,
                mark,
                ..
            } => {
                let mode = movement_expansion_mode(mark, source);
                let is_gravity = mode == MovementExpansionMode::Gravity;
                let held = if is_gravity {
                    &gravity_held
                } else {
                    &acting_bodies
                };
                let occupied = |cells: &HashSet<IVec3>| {
                    !cells.is_disjoint(&applied.moved) || !cells.is_disjoint(held)
                };
                if (is_gravity || offset != IVec3::ZERO) && occupied(&seed) {
                    continue;
                }
                // 零位移只处理伸缩；真实平移还要在当前世界上展开并重新检查占位。
                let (structure, own_heads_before) = if offset == IVec3::ZERO {
                    (seed, HashSet::new())
                } else {
                    let Some(expanded) =
                        expanded_move_structure(world, &seed, offset, structures, mode, suction)
                    else {
                        continue;
                    };
                    if occupied(&expanded) {
                        continue;
                    }
                    let mut checked = Cow::Borrowed(&heads);
                    for head in applied.retracting_heads(world, &actors) {
                        if checked.contains(&head) {
                            checked.to_mut().remove(&head);
                        }
                    }
                    let footprint = StructureFootprint::new(world, &expanded, &checked);
                    if !footprint.can_translate(offset)
                        || (offset == IVec3::NEG_Y
                            && StructureFootprint::new(world, &seed, &checked).blocked_below())
                    {
                        continue;
                    }
                    // 只有临时忽略过收回头时，提交所需的实体头集合才可能不同。
                    let own = if matches!(&checked, Cow::Owned(_)) {
                        own_extended_heads(world, &expanded, &heads)
                    } else {
                        footprint.own
                    };
                    (expanded, own)
                };
                // 平移前筛推杆：仅伸出时，伸头终点若落在同标签其它成员落点上则丢掉（A/B 同推 {B,C}）。
                // 收回把物体拉进头格是预期，不能用同一规则滤掉收回动画。
                actors.retain(|actor| {
                    let Some(&pos) = applied.actor_positions.get(&actor.id) else {
                        return false;
                    };
                    if matches!(actor.animation, PusherAnimationKind::Retract) {
                        return true;
                    }
                    let Some(block) = world.blocks.get(&pos) else {
                        return false;
                    };
                    let body = if structure.contains(&pos) {
                        pos + offset
                    } else {
                        pos
                    };
                    let head = body + block.facing.forward_ivec3();
                    offset == IVec3::ZERO || !structure.contains(&(head - offset))
                });
                if offset != IVec3::ZERO {
                    applied.record(world, &structure, BlockMotionKind::Move, |pos| pos + offset);
                    // 同回合稍后还会动这块：先把已挂上的推杆动画键挪到新格
                    for pos in &structure {
                        if let Some(motion) = pusher_animations.remove(pos) {
                            pusher_animations.insert(*pos + offset, motion);
                        }
                    }
                    // 推动链已包含真实头，由统一提交入口一并平移。
                    structures.translate(world, &structure, offset);
                    for head in own_heads_before {
                        heads.remove(&head);
                        heads.insert(head + offset);
                    }
                }
                for actor in actors {
                    let Some(actor_pos) = applied.actor_positions.get(&actor.id).copied() else {
                        continue;
                    };
                    let Some(block) = world.blocks.get(&actor_pos).copied() else {
                        continue;
                    };
                    let extended = matches!(actor.animation, PusherAnimationKind::Extend);
                    let motion = if extended {
                        PusherMotion {
                            from_extension: 0.0,
                            to_extension: 1.0,
                        }
                    } else {
                        PusherMotion {
                            from_extension: 1.0,
                            to_extension: 0.0,
                        }
                    };
                    pusher_animations.insert(actor_pos, motion);
                    extension_commits.insert(actor.id, (actor_pos, extended));
                    let head = actor_pos + block.facing.forward_ivec3();
                    if extended {
                        heads.insert(head);
                    } else {
                        heads.remove(&head);
                    }
                    // 动画抑制整个结构下落，但只锁住杆身，保留另一侧独立伸缩的机会。
                    if let Some(id) = structures.id_at(actor_pos)
                        && gravity_held_structures.insert(id)
                        && let Some(members) = structures.structure_positions(id)
                    {
                        gravity_held.extend(members);
                    }
                    acting_bodies.insert(actor_pos);
                }
            }
            StructureMove::Rotate {
                structure,
                pivot,
                clockwise,
                source_pos,
                ..
            } => {
                let structure = with_factory_attachment_children(world, structure);
                if !structure.is_disjoint(&applied.moved)
                    || !can_rotate_structure(world, &structure, pivot, clockwise)
                {
                    continue;
                }
                applied.record(
                    world,
                    &structure,
                    BlockMotionKind::Rotate { pivot, clockwise },
                    |pos| rotate_pos_y(pos, pivot, clockwise),
                );
                rotate_structure(world, structures, &structure, pivot, clockwise);
                if let Some(pos) = source_pos
                    && let Some(block) = world.blocks.get(&(pos + IVec3::Y))
                    && (block.kind.is_material() || block.kind.is_factory())
                {
                    world.mark_rotator_arrival(pos, block.id);
                }
            }
        }
        history.record_executed(structure_id, source);
    }
    (applied.animations, pusher_animations, extension_commits)
}
