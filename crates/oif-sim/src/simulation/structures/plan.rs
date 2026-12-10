use super::{
    HashMap, HashSet, IVec3, MovementHistory, MovementMark, StructureId, StructureMove,
    StructureState, WorldBlocks,
};

/// 合并重力与设备运动标签：抬升覆盖重力；其余重叠保留，按优先级排序，执行时再 fallback
pub(in crate::simulation) fn merge_structure_movement_plan(
    mut planned_moves: Vec<StructureMove>,
    device_moves: Vec<StructureMove>,
    history: &mut MovementHistory,
    structures: &StructureState,
    world: &WorldBlocks,
) -> Vec<StructureMove> {
    history.prune_missing(structures, world);
    planned_moves.extend(device_moves);
    // 一次遍历收集抬升范围和活塞自身所属结构，再去掉被抬升压制的重力。
    let mut lifted = HashSet::new();
    let mut active = HashSet::new();
    for movement in &planned_moves {
        if let StructureMove::Translate {
            mark,
            actors,
            structure,
            source,
            ..
        } = movement
        {
            match mark {
                MovementMark::Vertical if source.is_some() => {
                    lifted.extend(structure.iter().copied())
                }
                MovementMark::Push => {
                    active.extend(actors.iter().filter_map(|a| structures.id_at(a.pos)))
                }
                _ => {}
            }
        }
    }
    planned_moves.retain(|m| match m {
        StructureMove::Translate {
            mark: MovementMark::Vertical,
            structure,
            source: None,
            ..
        } => structure.is_disjoint(&lifted),
        _ => true,
    });
    planned_moves.sort_by_key(|m| priority(m, history, &active));

    // 相同结构和方向的推杆动作只合并成员和演员，保留第一条的来源。
    let mut out = Vec::new();
    let mut pushes = HashMap::new();
    for mut movement in planned_moves {
        if let StructureMove::Translate {
            structure_id,
            offset,
            mark: MovementMark::Push,
            structure,
            actors,
            ..
        } = &mut movement
        {
            let index = *pushes.entry((*structure_id, *offset)).or_insert(out.len());
            if let Some(StructureMove::Translate {
                structure: previous,
                actors: group,
                ..
            }) = out.get_mut(index)
            {
                previous.extend(structure.drain());
                group.append(actors);
                continue;
            }
        }
        out.push(movement);
    }
    out
}

/// 保持原先重力、伸缩、抬升、旋转和传送带的稳定裁决顺序。
fn priority(
    movement: &StructureMove,
    history: &MovementHistory,
    active: &HashSet<StructureId>,
) -> (u8, u32, [i32; 6]) {
    let mut tie = [0; 6];
    let rank = match movement {
        StructureMove::Rotate { .. } => 4,
        StructureMove::Translate {
            mark,
            source,
            structure_id,
            source_pos,
            ..
        } => match mark {
            MovementMark::Vertical if source.is_some() => 2,
            MovementMark::Vertical if active.contains(structure_id) => 3,
            MovementMark::Vertical => 0,
            MovementMark::Push => 1,
            MovementMark::Conveyor => {
                let IVec3 { x, y, z } = source_pos.unwrap_or_default();
                tie = [-x, x, -y, y, -z, z];
                5
            }
        },
    };
    (rank, history.count(movement), tie)
}
