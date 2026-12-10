use super::{
    HashMap, IVec3, MovementMark, StructureMove, StructureState, SuctionLinks, WorldBlocks,
    expanded_move_structure_with_occupancy, movement_expansion_mode,
};

/// 回合内格子速度声明：同格同速度兼容，异速冲突
#[derive(Default, Clone, Debug)]
pub(in crate::simulation) struct MovingOccupancy {
    /// 格子对应已接受运动的位移
    claims: HashMap<IVec3, IVec3>,
}

impl MovingOccupancy {
    /// 查询格子已经登记的运动位移
    pub(super) fn velocity_at(&self, cell: IVec3) -> Option<IVec3> {
        self.claims.get(&cell).copied()
    }

    /// 整个候选通过检查后才提交起点和终点，失败时不留下部分声明。
    fn claim(&mut self, cells: impl Iterator<Item = IVec3> + Clone, velocity: IVec3) -> bool {
        if cells
            .clone()
            .any(|p| self.velocity_at(p).is_some_and(|v| v != velocity))
        {
            return false;
        }
        self.claims.extend(cells.map(|p| (p, velocity)));
        true
    }

    /// 推杆留到执行期处理，旋转原地占格，平移则检查展开后的全部成员。
    fn accept(
        &mut self,
        movement: &StructureMove,
        world: &WorldBlocks,
        structures: &StructureState,
        suction: &SuctionLinks,
    ) -> bool {
        match movement {
            StructureMove::Rotate { structure, .. } => {
                self.claim(structure.iter().copied(), IVec3::ZERO)
            }
            StructureMove::Translate {
                structure,
                offset,
                mark,
                source,
                ..
            } => {
                if *mark == MovementMark::Push || *offset == IVec3::ZERO {
                    return true;
                }
                let Some(expanded) = expanded_move_structure_with_occupancy(
                    world,
                    structure,
                    *offset,
                    structures,
                    movement_expansion_mode(*mark, *source),
                    suction,
                    Some(self),
                ) else {
                    return false;
                };
                self.claim(expanded.iter().flat_map(|&p| [p, p + *offset]), *offset)
            }
        }
    }
}

/// 按原顺序反复仲裁普通运动直到无进展，推杆保留给执行阶段裁决
pub(in crate::simulation) fn arbitrate_movement_plan(
    world: &WorldBlocks,
    structures: &StructureState,
    suction: &SuctionLinks,
    mut candidates: Vec<StructureMove>,
) -> Vec<StructureMove> {
    let mut occupancy = MovingOccupancy::default();
    let mut pending: Vec<_> = (0..candidates.len()).collect();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|&i| !occupancy.accept(&candidates[i], world, structures, suction));
        if pending.len() == before {
            break;
        }
    }
    // retain 保留索引排序，无需再次分配拒绝集合。
    let mut rejected = pending.into_iter().peekable();
    let mut index = 0;
    candidates.retain(|_| {
        let keep = rejected.next_if_eq(&index).is_none();
        index += 1;
        keep
    });
    candidates
}
