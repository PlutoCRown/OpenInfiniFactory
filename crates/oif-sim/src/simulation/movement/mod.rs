//! 活塞状态与设备运动标记（传送带/推杆/抬升/旋转）

use glam::IVec3;
use std::collections::{HashMap, HashSet};

use crate::blocks::{BlockData, BlockId, BlockKind, MovementRule};
use crate::world::grid::WorldBlocks;

use super::motion::PusherMotion;
use super::structure_state::{StructureId, StructureKind, StructureState};
use super::structures::{
    MovementGeometryCache, MovementMark, PusherActor, PusherAnimationKind, StructureMove,
    can_translate_structure, can_translate_structure_cached,
};
use super::suction::SuctionLinks;

/// 活塞/拦截器工作面推/拉失败时是否反推自身（图预拆仍保留，仅跳过反推尝试）
pub const PUSHER_REVERSE_ENABLED: bool = true;

/// 共组同伴的本回合动作就绪度，允许当前杆自身不在同伴集合中。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeformPeerReadiness {
    Ready,
    Except(BlockId),
    Blocked,
}

impl DeformPeerReadiness {
    /// 共组动作集合固定，本回合只需计算一次缺失同伴。
    fn from_actions(
        actions: &[(BlockId, bool)],
        forward: bool,
        actuating: &HashSet<BlockId>,
    ) -> Self {
        let mut missing = actions.iter().filter_map(|(body, direction)| {
            (*direction == forward && !actuating.contains(body)).then_some(*body)
        });
        match (missing.next(), missing.next()) {
            (None, _) => Self::Ready,
            (Some(body), None) => Self::Except(body),
            _ => Self::Blocked,
        }
    }

    /// 当前杆不受自身缺失限制，其他未动作同伴仍会阻止共推。
    fn allows(self, actor: BlockId) -> bool {
        matches!(self, Self::Ready) || self == Self::Except(actor)
    }
}

/// 推杆 deform 标记阶段的共享可变上下文
pub(super) struct SimMovementMarkCtx<'a> {
    pub world: &'a mut WorldBlocks,
    pub structures: &'a mut StructureState,
    pub suction: &'a SuctionLinks,
    pub claimed_heads: &'a mut HashSet<IVec3>,
    pub motion_held: &'a mut HashSet<IVec3>,
    pub succeeded_deform: &'a mut HashSet<(StructureId, u32)>,
    pub blocked_deform: &'a mut HashSet<(StructureId, u32)>,
    pub deform_readiness: &'a mut HashMap<(StructureId, u32, bool), DeformPeerReadiness>,
    pub geometry_cache: &'a mut MovementGeometryCache,
    pub actuating_extend: &'a HashSet<BlockId>,
    pub actuating_retract: &'a HashSet<BlockId>,
}

mod pusher_state;
/// 活塞/拦截器伸出状态，按方块运行时 ID 索引（随实体移动，不跟格子走）
#[derive(bevy_ecs::prelude::Resource, Default, Clone)]
pub struct PusherState {
    entries: HashMap<BlockId, PusherStateEntry>,
}

#[derive(Clone, Copy)]
struct PusherStateEntry {
    extended: bool,
    /// 开局快照时头前是否已有工厂方块；运行时掉到面前的不粘
    bound_front: bool,
}

mod mark;
pub(super) use mark::mark_structure_movement_phase;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
