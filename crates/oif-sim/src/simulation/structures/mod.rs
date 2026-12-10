use glam::IVec3;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::blocks::{BlockData, BlockId, BlockKind, MovementRule};
use crate::world::direction::Facing;
use crate::world::grid::{MaterialFace, WorldBlocks};

use super::motion::{BlockMotion, BlockMotionKind, PusherMotion};
use super::structure_state::{StructureId, StructureKind, StructureState};
use super::suction::SuctionLinks;

pub(super) enum StructureMove {
    Translate {
        structure_id: StructureId,
        structure: HashSet<IVec3>,
        offset: IVec3,
        /// 同结构同位移可合并多个推杆，同回合同步伸出/收回
        actors: Vec<PusherActor>,
        mark: MovementMark,
        source: Option<BlockId>,
        source_pos: Option<IVec3>,
    },
    Rotate {
        structure_id: StructureId,
        structure: HashSet<IVec3>,
        pivot: IVec3,
        clockwise: bool,
        source: Option<BlockId>,
        source_pos: Option<IVec3>,
    },
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum MovementMark {
    Conveyor,
    Push,
    Vertical,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PusherActor {
    pub(super) id: BlockId,
    pub(super) pos: IVec3,
    pub(super) animation: PusherAnimationKind,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum PusherAnimationKind {
    Extend,
    Retract,
}

/// 模拟裁决历史：累计已执行的推动来源，清空会改变后续运动优先级
#[derive(bevy_ecs::prelude::Resource, Default, Clone)]
pub struct MovementHistory {
    /// 按结构 ID + 推动源方块 ID 累计；结构 ID 稳定时跨回合保留，优先未作用过的源
    counts: HashMap<StructureId, HashMap<BlockId, u32>>,
}

impl MovementHistory {
    pub fn clear(&mut self) {
        self.counts.clear();
    }

    fn count(&self, movement: &StructureMove) -> u32 {
        let Some(source) = movement.source() else {
            return 0;
        };
        self.counts
            .get(&movement.structure_id())
            .and_then(|sources| sources.get(&source).copied())
            .unwrap_or(0)
    }

    /// 只丢掉已不存在的结构/源，不因本回合未作用而清零
    fn prune_missing(&mut self, structures: &StructureState, world: &WorldBlocks) {
        if self.counts.is_empty() {
            return;
        }
        let living: HashSet<_> = world.blocks.values().map(|block| block.id).collect();
        self.counts.retain(|id, sources| {
            if structures.get(*id).is_none() {
                return false;
            }
            sources.retain(|source, _| living.contains(source));
            !sources.is_empty()
        });
    }

    /// 计划已排序，按实际成功的运动累加来源，不再缓存整批历史事件。
    fn record_executed(&mut self, structure: StructureId, source: Option<BlockId>) {
        if let Some(source) = source {
            *self
                .counts
                .entry(structure)
                .or_default()
                .entry(source)
                .or_default() += 1;
        }
    }
}

impl StructureMove {
    /// 旋转不附带推杆伸缩动作。
    fn actors(&self) -> &[PusherActor] {
        match self {
            Self::Translate { actors, .. } => actors,
            Self::Rotate { .. } => &[],
        }
    }

    pub(super) fn translate_marked(
        structure_id: StructureId,
        structure: HashSet<IVec3>,
        offset: IVec3,
        mark: MovementMark,
    ) -> Self {
        Self::Translate {
            structure_id,
            structure,
            offset,
            actors: Vec::new(),
            mark,
            source: None,
            source_pos: None,
        }
    }

    pub(super) fn translate_by_pusher_actor(
        structure_id: StructureId,
        structure: HashSet<IVec3>,
        offset: IVec3,
        actor: PusherActor,
        mark: MovementMark,
    ) -> Self {
        Self::Translate {
            structure_id,
            structure,
            offset,
            actors: vec![actor],
            mark,
            source: None,
            source_pos: None,
        }
    }

    pub(super) fn rotate(
        structure_id: StructureId,
        structure: HashSet<IVec3>,
        pivot: IVec3,
        clockwise: bool,
    ) -> Self {
        Self::Rotate {
            structure_id,
            structure,
            pivot,
            clockwise,
            source: None,
            source_pos: None,
        }
    }

    pub(super) fn with_source(mut self, source: BlockId, source_pos: IVec3) -> Self {
        match &mut self {
            Self::Translate {
                source: slot,
                source_pos: pos_slot,
                ..
            }
            | Self::Rotate {
                source: slot,
                source_pos: pos_slot,
                ..
            } => {
                *slot = Some(source);
                *pos_slot = Some(source_pos);
            }
        }
        self
    }

    fn source(&self) -> Option<BlockId> {
        match self {
            Self::Translate { source, .. } | Self::Rotate { source, .. } => *source,
        }
    }

    /// 查询本次运动的结构身份。
    pub(super) fn structure_id(&self) -> StructureId {
        match self {
            Self::Translate { structure_id, .. } | Self::Rotate { structure_id, .. } => {
                *structure_id
            }
        }
    }
}

mod gravity;
pub(super) use gravity::gravity_moves;
mod plan;
pub(super) use plan::merge_structure_movement_plan;
mod execute;
pub(super) use execute::apply_fragile_shatter_before_execute;
pub(super) use execute::execute_structure_moves_with_pushers;
mod collision;
pub(super) use collision::can_rotate_structure;
pub(super) use collision::can_translate_structure;
use collision::expanded_move_structure;
pub(super) use collision::expanded_move_structure_with_occupancy;
pub(super) use collision::movement_expansion_mode;
use collision::own_extended_heads;
use collision::rotate_facing;
pub(super) use collision::rotate_pos_y;
pub(super) use collision::rotate_structure;
pub(super) use collision::stamp_collisions;
use collision::structure_id_gravity_grounded;
use collision::structure_supported_by_lifter;
use collision::with_factory_attachment_children;
use collision::{MovementExpansionMode, StructureFootprint};
pub(super) use collision::{MovementGeometryCache, can_translate_structure_cached};
mod occupancy;
pub(super) use occupancy::MovingOccupancy;
pub(super) use occupancy::arbitrate_movement_plan;
