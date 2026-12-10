use super::{
    HashMap, HashSet, IVec3, MovementMark, StructureFootprint, StructureId, StructureMove,
    StructureState, SuctionLinks, WorldBlocks, expanded_move_structure,
    structure_id_gravity_grounded, structure_supported_by_lifter,
};

/// 标记未被稳定支撑或抬升器托住的结构下落
pub(in crate::simulation) fn gravity_moves(
    world: &WorldBlocks,
    structures: &mut StructureState,
    hard_pusher_head_occupancy: &HashSet<IVec3>,
    suction: &SuctionLinks,
) -> Vec<StructureMove> {
    let ids = structures.gravity_structure_ids();
    let mut moves = Vec::new();
    let mut handled = HashSet::new();
    let mut grounded_memo: HashMap<StructureId, bool> = HashMap::new();

    for id in ids {
        let Some(positions) = structures.structure_positions(id) else {
            continue;
        };
        let Some(&sample) = positions.iter().next() else {
            continue;
        };
        if handled.contains(&sample) {
            continue;
        }

        // 经吸盘扩展；粘到固定结构则整体不可落（种子为完整结构时并集等价）
        let Some(structure) = structures.expand_unanchored_subset(suction, positions) else {
            handled.extend(positions.iter().copied());
            continue;
        };
        handled.extend(structure.iter().copied());

        let clear_support = |state: &mut StructureState| {
            for pos in &structure {
                if let Some(sid) = state.id_at(*pos) {
                    state.clear_gravity_support(sid);
                }
            }
        };
        if structure_supported_by_lifter(world, &structure) {
            clear_support(structures);
            continue;
        }
        if structures.gravity_support_valid(id, world, hard_pusher_head_occupancy) {
            continue;
        }
        // 场景或锚定结构提供稳定支撑，找到一处即可早退并缓存
        if structures.try_record_stable_gravity_support(id, world, hard_pusher_head_occupancy) {
            continue;
        }
        // 未锚定结构的支撑链若最终接地，则本回合不落，无需展开整个移动集合
        if structure_id_gravity_grounded(
            world,
            structures,
            id,
            hard_pusher_head_occupancy,
            &mut grounded_memo,
        ) {
            continue;
        }
        // 整块结构一起下落；不可拆开，否则焊接材料会被撕开并丢掉焊缝
        if StructureFootprint::new(world, &structure, hard_pusher_head_occupancy).blocked_below() {
            continue;
        }
        let Some(expanded) = expanded_move_structure(
            world,
            &structure,
            IVec3::NEG_Y,
            structures,
            super::collision::MovementExpansionMode::Gravity,
            suction,
        ) else {
            continue;
        };
        if StructureFootprint::new(world, &expanded, hard_pusher_head_occupancy)
            .can_translate(IVec3::NEG_Y)
        {
            clear_support(structures);
            moves.push(StructureMove::translate_marked(
                id,
                structure,
                IVec3::NEG_Y,
                MovementMark::Vertical,
            ));
        }
    }
    moves
}
