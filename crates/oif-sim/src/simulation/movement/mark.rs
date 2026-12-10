use super::{
    BlockId, BlockKind, HashMap, HashSet, IVec3, MovementGeometryCache, MovementMark, MovementRule,
    PUSHER_REVERSE_ENABLED, PusherActor, PusherAnimationKind, PusherState, PusherStateEntry,
    SimMovementMarkCtx, StructureId, StructureKind, StructureMove, StructureState, SuctionLinks,
    WorldBlocks, can_translate_structure, can_translate_structure_cached,
};
use std::collections::hash_map::Entry;

/// 同一份位移前占位供变形、重力与设备标记使用，执行后立即丢弃。
#[derive(Default)]
pub(in crate::simulation) struct MovementDevices {
    pub(in crate::simulation) hard_heads: HashSet<IVec3>,
    movers: Vec<(BlockId, IVec3, MovementRule)>,
}

impl MovementDevices {
    /// 一次遍历识别真实推杆头和本回合动作设备，重力标记只改结构缓存，不改占位。
    pub(in crate::simulation) fn collect(
        world: &WorldBlocks,
        powered: &HashSet<IVec3>,
        pushers: &PusherState,
    ) -> Self {
        let mut devices = Self::default();
        for (&pos, block) in &world.blocks {
            if block.kind == BlockKind::PusherHead {
                devices.hard_heads.insert(pos);
            }
            let Some(rule) = block.kind.movement_rule(block.facing) else {
                continue;
            };
            let active = match rule {
                MovementRule::Translate { source, .. } => world.is_occupied(pos + source),
                MovementRule::PoweredTranslate {
                    extend_when_powered,
                    ..
                } => {
                    let desired = powered.contains(&pos) == extend_when_powered;
                    desired != pushers.extended(block.id)
                }
                _ => true,
            };
            if active {
                devices.movers.push((block.id, pos, rule));
            }
        }
        devices.movers.sort_by_key(|(id, _, _)| *id);
        devices
    }

    /// 只为发生伸缩的设备准备变形图，诊断日志沿用相同的身份顺序。
    pub(in crate::simulation) fn actuating(&self) -> impl Iterator<Item = (IVec3, IVec3)> {
        self.movers.iter().filter_map(|&(_, pos, rule)| match rule {
            MovementRule::PoweredTranslate { source, .. } => Some((pos, pos + source)),
            _ => None,
        })
    }
}

/// 为本次移动标记创建独占几何缓存，提交世界变更前即销毁。
pub(in crate::simulation) fn mark_structure_movement_phase(
    world: &mut WorldBlocks,
    powered_devices: &HashSet<IVec3>,
    structures: &mut StructureState,
    pusher_state: &mut PusherState,
    suction: &SuctionLinks,
    devices: &mut MovementDevices,
) -> (Vec<StructureMove>, ConveyorMarkDiag) {
    let mut geometry_cache = MovementGeometryCache::default();
    world.sync_rotator_arrivals();
    structures.clear_turn_marks();
    let hard_heads = &devices.hard_heads;
    let mut movers = std::mem::take(&mut devices.movers);
    // 同结构同位移只需一个代表传送带尝试
    let mut seen_forward: HashSet<(StructureId, IVec3)> = HashSet::new();
    let mut seen_reverse: HashSet<(StructureId, IVec3)> = HashSet::new();
    movers.retain(|&(_, pos, mover)| {
        let MovementRule::Translate { source, offset } = mover else {
            return true;
        };
        let target = pos + source;
        let Some(id) = structures.id_at(target) else {
            return true;
        };
        // 两侧都要登记，即使正向已命中，后续同源的反推也必须去重。
        let forward =
            !structures.structure_contains(target, pos) && seen_forward.insert((id, offset));
        let reverse = structures
            .id_at(pos)
            .is_some_and(|sid| seen_reverse.insert((sid, -offset)));
        forward || reverse
    });

    let mut moves = Vec::new();
    // 同结构同位移：can_translate 每回合只算一次；同向标记去重
    let mut translate_ok: HashMap<(StructureId, IVec3), bool> = HashMap::new();

    // 抬升：同一结构本回合只打一条标签（避免上千抬升器重复克隆同一坨）
    let mut lifted_structures: HashSet<StructureId> = HashSet::new();
    let mut conveyor_diag = ConveyorMarkDiag::default();

    // 运动设备已按身份排序，稳定分组保证先收后伸且同组顺序不变。
    let mut actuating = Vec::new();
    let mut actuating_extend = HashSet::new();
    let mut actuating_retract = HashSet::new();
    for (source_id, pos, mover) in movers {
        match mover {
            MovementRule::Translate { source, offset } => {
                conveyor_diag.attempts += 1;
                if let Some(movement) = mark_conveyor_movement(
                    world,
                    structures,
                    pos,
                    source,
                    offset,
                    suction,
                    hard_heads,
                    &mut translate_ok,
                    &mut conveyor_diag,
                ) {
                    conveyor_diag.emitted += 1;
                    moves.push(movement.with_source(source_id, pos));
                }
            }
            MovementRule::Lift { range } => {
                if powered_devices.contains(&pos) {
                    continue;
                }
                mark_lift_structures(
                    world,
                    structures,
                    pos,
                    range,
                    suction,
                    &mut lifted_structures,
                    |movement| moves.push(movement.with_source(source_id, pos)),
                );
            }
            MovementRule::Rotate { clockwise } => {
                if let Some(movement) = mark_rotate_structure(
                    world,
                    powered_devices,
                    structures,
                    pos,
                    clockwise,
                    suction,
                ) {
                    moves.push(movement.with_source(source_id, pos));
                }
            }
            MovementRule::PoweredTranslate {
                source,
                offset,
                extend_when_powered,
            } => {
                let extend = powered_devices.contains(&pos) == extend_when_powered;
                actuating.push((pos, source, offset, extend));
                if extend {
                    actuating_extend.insert(source_id);
                } else {
                    actuating_retract.insert(source_id);
                }
            }
        }
    }
    if actuating.is_empty() {
        return (moves, conveyor_diag);
    }
    // 只有实际伸缩的候选才需要独立修改头格，执行期继续使用原始快照。
    let mut claimed_heads = hard_heads.clone();
    actuating.sort_by_key(|action| action.3);
    let mut ctx = SimMovementMarkCtx {
        world,
        structures,
        suction,
        claimed_heads: &mut claimed_heads,
        motion_held: &mut HashSet::new(),
        succeeded_deform: &mut HashSet::new(),
        blocked_deform: &mut HashSet::new(),
        deform_readiness: &mut HashMap::new(),
        geometry_cache: &mut geometry_cache,
        actuating_extend: &actuating_extend,
        actuating_retract: &actuating_retract,
    };
    for (pos, source, offset, desired_extended) in actuating {
        if let Some(movement) = mark_pusher_movement(
            &mut ctx,
            pusher_state,
            pos,
            source,
            offset,
            desired_extended,
        ) {
            // 零位移伸缩并入最近一次带走本体的平移。
            if let StructureMove::Translate {
                offset: IVec3::ZERO,
                actors,
                ..
            } = &movement
                && let [actor] = actors.as_slice()
                && let Some(prior) = moves.iter_mut().rev().find_map(|prior| match prior {
                    StructureMove::Translate {
                        structure,
                        offset,
                        actors,
                        ..
                    } if *offset != IVec3::ZERO && structure.contains(&actor.pos) => Some(actors),
                    _ => None,
                })
            {
                prior.push(*actor);
            } else {
                moves.push(movement);
            }
        }
    }
    (moves, conveyor_diag)
}

/// 传送带标记诊断：回答「单次 can_translate 有多贵」
#[derive(Default, Clone, Debug)]
pub(in crate::simulation) struct ConveyorMarkDiag {
    pub attempts: u32,
    pub cache_hits: u32,
    pub can_translate_calls: u32,
    pub can_translate_ms: f64,
    pub emitted: u32,
    pub deduped: u32,
}

/// 设备接触真实头格时，回溯到所属杆身作为运动种子。
fn movement_seed(world: &WorldBlocks, structures: &StructureState, pos: IVec3) -> Option<IVec3> {
    structures
        .id_at(pos)
        .map(|_| pos)
        .or_else(|| PusherState::body_at_extended_head(world, pos))
}

/// 正推货物和反推传送带共享位移缓存，先排除已发出或被阻挡的候选。
fn mark_conveyor_movement(
    world: &WorldBlocks,
    structures: &StructureState,
    pos: IVec3,
    source: IVec3,
    offset: IVec3,
    suction: &SuctionLinks,
    hard_pusher_heads: &HashSet<IVec3>,
    translate_ok: &mut HashMap<(StructureId, IVec3), bool>,
    diag: &mut ConveyorMarkDiag,
) -> Option<StructureMove> {
    let target = pos + source;
    let seed = movement_seed(world, structures, target);
    if seed.is_none() && !world.is_occupied(target) {
        return None;
    }
    let forward = seed.filter(|&p| !structures.structure_contains(p, pos));
    for (candidate, delta) in [(forward, offset), (Some(pos), -offset)] {
        let Some(seed) = candidate else { continue };
        let Some(id) = structures.id_at(seed) else {
            continue;
        };
        let slot = match translate_ok.entry((id, delta)) {
            Entry::Occupied(entry) => {
                if *entry.get() {
                    diag.deduped += 1;
                } else {
                    diag.cache_hits += 1;
                }
                continue;
            }
            Entry::Vacant(slot) => slot,
        };
        let Some(cells) = structures.linked_unanchored_positions_at(suction, seed) else {
            continue;
        };
        let started = web_time::Instant::now();
        let allowed =
            can_translate_structure(world, &cells, delta, structures, suction, hard_pusher_heads);
        diag.can_translate_calls += 1;
        diag.can_translate_ms += started.elapsed().as_secs_f64() * 1000.0;
        slot.insert(allowed);
        if allowed {
            return Some(StructureMove::translate_marked(
                id,
                cells,
                delta,
                MovementMark::Conveyor,
            ));
        }
    }
    None
}

/// 标记推杆伸缩，优先变形，再尝试外推和反推。
fn mark_pusher_movement(
    ctx: &mut SimMovementMarkCtx<'_>,
    pusher_state: &mut PusherState,
    pos: IVec3,
    source: IVec3,
    offset: IVec3,
    desired_extended: bool,
) -> Option<StructureMove> {
    let id = ctx.world.blocks.get(&pos)?.id;
    let bound_front = pusher_state
        .entries
        .entry(id)
        .or_insert(PusherStateEntry {
            extended: false,
            bound_front: false,
        })
        .bound_front;
    let animation = if desired_extended {
        PusherAnimationKind::Extend
    } else {
        PusherAnimationKind::Retract
    };

    let actor = PusherActor { id, pos, animation };
    let head = pos + source;
    let structure_id = ctx.structures.id_at(pos)?;
    let lazy_anchored = ctx
        .structures
        .get(structure_id)
        .is_some_and(|structure| structure.is_anchored() && structure.head_of.is_empty());

    // 已锁定的本体只允许跟随成功的共轴动作，正向始终先于反向。
    if ctx.structures.held_blocks.contains(&id) || ctx.motion_held.contains(&pos) {
        if !desired_extended {
            return None;
        }
        for side in [DeformSide::Front, DeformSide::Rear] {
            let forward = matches!(side, DeformSide::Front);
            if let Some((_, indices)) = ctx.structures.deform_action_groups(ctx.world, pos, forward)
                && indices
                    .iter()
                    .any(|idx| ctx.succeeded_deform.contains(&(structure_id, *idx)))
            {
                return try_deform_action(ctx, actor, structure_id, side, offset);
            }
        }
        return None;
    }
    if !desired_extended {
        ctx.claimed_heads.remove(&head);
        if bound_front
            && let Some(movement) =
                try_deform_action(ctx, actor, structure_id, DeformSide::Front, offset)
        {
            return Some(movement);
        }
        return Some(stationary_pusher(structure_id, actor));
    }
    if lazy_anchored && ctx.world.can_move_into_yielding_fragile(head) {
        return ctx
            .claimed_heads
            .insert(head)
            .then(|| stationary_pusher(structure_id, actor));
    }
    try_deform_action(ctx, actor, structure_id, DeformSide::Front, offset)
        .or_else(|| push_external(ctx, actor, structure_id, head, offset, lazy_anchored))
        .or_else(|| {
            if lazy_anchored || !PUSHER_REVERSE_ENABLED {
                return None;
            }
            // 正推失败后反推自身，到位后仍进入伸出态。
            try_deform_action(ctx, actor, structure_id, DeformSide::Rear, offset)
        })
}

/// 本体不动时只登记伸缩动画。
fn stationary_pusher(id: StructureId, actor: PusherActor) -> StructureMove {
    StructureMove::translate_by_pusher_actor(
        id,
        HashSet::from([actor.pos]),
        IVec3::ZERO,
        actor,
        MovementMark::Push,
    )
    .with_source(actor.id, actor.pos)
}

/// 前方无实体节点时，允许推动其它完整结构。
fn push_external(
    ctx: &mut SimMovementMarkCtx<'_>,
    actor: PusherActor,
    id: StructureId,
    head: IVec3,
    offset: IVec3,
    anchored: bool,
) -> Option<StructureMove> {
    let world = &*ctx.world;
    let front = world.blocks.get(&head)?;
    if world.is_fragile_material_at(head) || ctx.structures.held_blocks.contains(&front.id) {
        return None;
    }
    if !anchored
        && !ctx
            .structures
            .deform_action(world, actor.pos, true)
            .is_some_and(|(seed, _, nodes)| {
                !ctx.structures.nodes_have_positions(world, seed, nodes)
            })
    {
        return None;
    }
    let cargo = PusherState::body_at_extended_head(world, head).unwrap_or(head);
    let target = ctx.structures.id_at(cargo)?;
    if target == id
        || !(world.is_material_at(cargo)
            || ctx.structures.kind_at(cargo) == Some(StructureKind::Factory))
    {
        return None;
    }
    let cells = ctx
        .structures
        .linked_unanchored_positions_at(ctx.suction, cargo)?;
    if !ctx.can_move(&cells, offset, Some(head)) {
        return None;
    }
    ctx.claimed_heads.insert(head);
    ctx.hold_cells(&cells);
    if let Some((_, _, nodes)) = ctx.structures.deform_action(ctx.world, actor.pos, true) {
        ctx.structures.hold_nodes(nodes.to_vec());
    }
    Some(
        StructureMove::translate_by_pusher_actor(target, cells, offset, actor, MovementMark::Push)
            .with_source(actor.id, actor.pos),
    )
}

/// 推杆标记时共用的头格过滤、碰撞检查与成员锁定。
impl SimMovementMarkCtx<'_> {
    /// 试算期间只释放当前杆头，成功或失败都先还原，再由调用方决定是否占格。
    fn can_move(&mut self, cells: &HashSet<IVec3>, offset: IVec3, ignore: Option<IVec3>) -> bool {
        let released = ignore.filter(|head| self.claimed_heads.remove(head));
        let allowed = can_translate_structure_cached(
            self.world,
            cells,
            offset,
            self.structures,
            self.suction,
            self.claimed_heads,
            self.geometry_cache,
        );
        if let Some(head) = released {
            self.claimed_heads.insert(head);
        }
        allowed
    }

    /// 同步登记坐标和方块身份，避免同回合重复推动。
    fn hold_cells(&mut self, cells: &HashSet<IVec3>) {
        self.motion_held.extend(cells);
        self.structures.held_blocks.extend(
            cells
                .iter()
                .filter_map(|p| self.world.blocks.get(p).map(|b| b.id)),
        );
    }

    /// 对向杆收回会释放当前头格，共轴动画还允许本组已移动的成员。
    fn reserve_head(&mut self, head: IVec3, coaxial: bool) -> Option<bool> {
        let vacating = PusherState::body_at_extended_head(self.world, head)
            .and_then(|body| self.world.blocks.get(&body))
            .is_some_and(|block| self.actuating_retract.contains(&block.id));
        if !vacating
            && !self.world.can_move_into_yielding_fragile(head)
            && !(coaxial && self.motion_held.contains(&head))
        {
            return Some(false);
        }
        (self.claimed_heads.insert(head) || vacating).then_some(true)
    }
}

/// 推杆变形时参与平移的结构侧。
enum DeformSide {
    Front,
    Rear,
}

/// 一次 deform：按节点数升序试候选；共轴已成功则只挂动画；节点撞 held 则试下一条
fn try_deform_action(
    ctx: &mut SimMovementMarkCtx<'_>,
    actor: PusherActor,
    structure_id: StructureId,
    side: DeformSide,
    offset: IVec3,
) -> Option<StructureMove> {
    let PusherActor { pos, id, .. } = actor;
    let forward = matches!(side, DeformSide::Front);
    let claim_head = forward && matches!(actor.animation, PusherAnimationKind::Extend);
    let move_offset = if claim_head { offset } else { -offset };
    let group_indices: Vec<u32> = {
        let (_, indices) = ctx
            .structures
            .deform_action_groups(ctx.world, pos, forward)?;
        indices.to_vec()
    };

    let head_pos = pos + ctx.world.blocks.get(&pos)?.facing.forward_ivec3();
    for group_idx in group_indices {
        if ctx.succeeded_deform.contains(&(structure_id, group_idx)) {
            if claim_head && !ctx.reserve_head(head_pos, true)? {
                continue;
            }
            return Some(stationary_pusher(structure_id, actor));
        }

        // 节点和运动占用在本标记阶段只增不减，已占用组不会因换演员而恢复。
        if ctx.blocked_deform.contains(&(structure_id, group_idx)) {
            continue;
        }
        let nodes = {
            let structure = ctx.structures.get(structure_id)?;
            let group = structure.deform_groups.get(group_idx as usize)?;
            // 共轴组：actions 里列出的同伴本回合必须同样在伸/缩（与是否在 nodes 无关）。
            // 同组已成功后的其余 actor 走上方快速路径，不再重复扫描整组同伴。
            let readiness = ctx
                .deform_readiness
                .entry((structure_id, group_idx, forward))
                .or_insert_with(|| {
                    super::DeformPeerReadiness::from_actions(
                        &group.actions,
                        forward,
                        if forward {
                            ctx.actuating_extend
                        } else {
                            ctx.actuating_retract
                        },
                    )
                });
            if !readiness.allows(id) {
                continue;
            }
            if group
                .nodes
                .iter()
                .any(|node| ctx.structures.node_is_held(*node))
            {
                ctx.blocked_deform.insert((structure_id, group_idx));
                continue;
            }
            group.nodes.clone()
        };

        let subset = {
            let structure = ctx.structures.get(structure_id)?;
            ctx.structures
                .nodes_to_positions(ctx.world, structure, &nodes)
        };
        if subset.iter().any(|p| ctx.motion_held.contains(p)) {
            ctx.blocked_deform.insert((structure_id, group_idx));
            continue;
        }

        let head = head_pos;
        if subset.is_empty() {
            if move_offset != IVec3::ZERO && !claim_head {
                continue;
            }
            if claim_head && !ctx.reserve_head(head, false)? {
                continue;
            }
            ctx.structures.hold_nodes(nodes.iter().copied());
            ctx.succeeded_deform.insert((structure_id, group_idx));
            return Some(stationary_pusher(structure_id, actor));
        }

        let Some(expanded) = ctx
            .structures
            .expand_unanchored_subset(ctx.suction, &subset)
        else {
            continue;
        };
        let moving_head = PusherState::body_at_extended_head(ctx.world, head)
            .is_some_and(|body| expanded.contains(&body));
        let ignore = !claim_head || expanded.contains(&head) || moving_head;
        if !ctx.can_move(&expanded, move_offset, ignore.then_some(head)) {
            continue;
        }
        if claim_head {
            if moving_head {
                ctx.claimed_heads.remove(&head);
            }
            if !ctx.claimed_heads.insert(head) {
                return None;
            }
        }

        ctx.hold_cells(&expanded);
        ctx.structures.hold_nodes(nodes.iter().copied());
        ctx.succeeded_deform.insert((structure_id, group_idx));
        ctx.structures.moving_structures.insert(structure_id);

        return Some(
            StructureMove::translate_by_pusher_actor(
                structure_id,
                expanded,
                move_offset,
                actor,
                MovementMark::Push,
            )
            .with_source(id, pos),
        );
    }
    None
}

/// 抬升器 range 内每个活动结构各打一条抬升标签（跨抬升器去重，避免同结构被打成百上千遍）
fn mark_lift_structures(
    world: &WorldBlocks,
    structures: &StructureState,
    pos: IVec3,
    range: i32,
    suction: &SuctionLinks,
    lifted_structures: &mut HashSet<StructureId>,
    mut emit: impl FnMut(StructureMove),
) {
    for height in 1..=range {
        let candidate = pos + IVec3::Y * height;
        let Some(seed) = movement_seed(world, structures, candidate) else {
            continue;
        };
        let Some(id) = structures.id_at(seed) else {
            continue;
        };
        if lifted_structures.contains(&id) {
            continue;
        }
        let component = suction.component_ids(structures, [id]);
        if !component.is_disjoint(lifted_structures) {
            continue;
        }
        let Some(structure) = structures.unanchored_members(&component) else {
            continue;
        };
        if structure.contains(&pos) {
            continue;
        }
        // 不在标记期用 can_translate 过滤：抬不动也要打标签，merge 才能压住重力，
        // 否则被挡住时下落→再抬→上下弹（65ff7b1）。执行阶段推不动则原地不动。
        lifted_structures.extend(component);
        emit(StructureMove::translate_marked(
            id,
            structure,
            IVec3::Y,
            MovementMark::Vertical,
        ));
    }
}

/// 仅在转盘到达锁和吸盘关联都允许时标记旋转。
fn mark_rotate_structure(
    world: &mut WorldBlocks,
    powered_devices: &HashSet<IVec3>,
    structures: &StructureState,
    pos: IVec3,
    clockwise: bool,
    suction: &SuctionLinks,
) -> Option<StructureMove> {
    // 通电清锁，同拍可再转工作面上同一块
    if powered_devices.contains(&pos) {
        world.rotator_arrivals.remove(&pos);
    }
    let source = pos + IVec3::Y;
    let block = world.blocks.get(&source)?;
    if !(block.kind.is_material() || block.kind.is_factory()) {
        return None;
    }
    if world.is_rotator_arrival(pos, block.id) {
        return None;
    }
    let structure_id = structures.id_at(source)?;
    // 材料被吸盘粘到工厂时不转；纯工厂结构可以转
    if structures.kind_at(source) == Some(StructureKind::Material)
        && structures.linked_contains_factory(suction, source)
    {
        return None;
    }
    let structure = structures.linked_unanchored_positions_at(suction, source)?;
    Some(StructureMove::rotate(
        structure_id,
        structure,
        pos,
        clockwise,
    ))
}
