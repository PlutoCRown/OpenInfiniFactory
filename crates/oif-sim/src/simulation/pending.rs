use glam::IVec3;
use std::collections::{HashMap, HashSet};

use super::GeneratedMaterial;
use crate::blocks::{BlockData, BlockId, BlockKind, PaintMaterialId, StampMaterialId};
use crate::world::grid::MaterialFace;

/// 跨回合挂起：生成、延后销毁、延后漆/印花（等移动动画播完再落地）
#[derive(bevy_ecs::prelude::Resource, Default, Clone)]
pub struct PendingTurnEffects {
    pending: HashMap<IVec3, Deferred<BlockData>>,
    /// 钻头/验收销毁：本回合只标记，下一回合开始再移除
    pending_destroyed: HashMap<IVec3, Deferred<(BlockKind, PendingDestroyReason)>>,
    /// 滚刷漆：本回合只标记，下一回合开始再写入
    pending_paints: HashMap<MaterialFace, Deferred<PaintMaterialId>>,
    /// 印花：按印花机格挂起，下一回合开始再生成附着
    pending_stamps: HashMap<IVec3, Deferred<PendingStamp>>,
}

/// 延后销毁原因（立即销毁如激光/脆弱不走挂起表）
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PendingDestroyReason {
    Drill,
    Accept,
}

impl PendingTurnEffects {
    pub fn clear(&mut self) {
        self.pending.clear();
        self.pending_destroyed.clear();
        self.pending_paints.clear();
        self.pending_stamps.clear();
    }

    /// 回合提交下一次生成操作；编辑预览不得写入这份队列
    pub fn schedule_generation(
        &mut self,
        world: &crate::world::grid::WorldBlocks,
        ready_turn: u64,
        accepted_acceptors: &HashSet<crate::blocks::AcceptorId>,
    ) {
        self.queue_generated(
            ready_turn,
            super::planned_generation(world, ready_turn, accepted_acceptors),
        );
    }

    /// 整批替换预定生成项，保留各入口共用的到期回合和覆盖规则。
    pub(super) fn queue_generated(&mut self, ready_turn: u64, generated: Vec<GeneratedMaterial>) {
        self.pending = generated
            .into_iter()
            .map(|GeneratedMaterial { pos, block }| {
                (
                    pos,
                    Deferred {
                        value: block,
                        ready_turn,
                    },
                )
            })
            .collect();
    }

    pub(crate) fn mark_destroyed(
        &mut self,
        pos: IVec3,
        kind: BlockKind,
        ready_turn: u64,
        reason: PendingDestroyReason,
    ) {
        self.pending_destroyed.entry(pos).or_insert(Deferred {
            value: (kind, reason),
            ready_turn,
        });
    }

    pub(crate) fn mark_paint(
        &mut self,
        face: MaterialFace,
        paint: PaintMaterialId,
        ready_turn: u64,
    ) {
        self.pending_paints.entry(face).or_insert(Deferred {
            value: paint,
            ready_turn,
        });
    }

    pub(crate) fn mark_stamp(
        &mut self,
        stamper_pos: IVec3,
        host: BlockId,
        face_normal: IVec3,
        stamp: StampMaterialId,
        ready_turn: u64,
    ) {
        self.pending_stamps.entry(stamper_pos).or_insert(Deferred {
            value: PendingStamp {
                host,
                face_normal,
                stamp,
            },
            ready_turn,
        });
    }

    /// 取出本回合应落地的延后销毁（并从挂起表移除）
    pub(crate) fn take_ready_destroyed(
        &mut self,
        turn: u64,
    ) -> impl Iterator<Item = (IVec3, BlockKind, PendingDestroyReason)> {
        take_ready(&mut self.pending_destroyed, turn)
            .map(|(pos, (kind, reason))| (pos, kind, reason))
    }

    /// 取出到期的漆面写入事件。
    pub(crate) fn take_ready_paints(
        &mut self,
        turn: u64,
    ) -> impl Iterator<Item = (MaterialFace, PaintMaterialId)> {
        take_ready(&mut self.pending_paints, turn)
    }

    /// 取出到期的印花事件。
    pub(crate) fn take_ready_stamps(
        &mut self,
        turn: u64,
    ) -> impl Iterator<Item = (IVec3, PendingStamp)> {
        take_ready(&mut self.pending_stamps, turn)
    }

    /// 取出到期的生成事件，无论落点可用与否都只消费一次。
    pub(crate) fn take_ready_blocks(
        &mut self,
        turn: u64,
    ) -> impl Iterator<Item = (IVec3, BlockData)> {
        take_ready(&mut self.pending, turn)
    }

    /// 查看预定生成的材料、位置和回合。
    pub fn pending_entries(&self) -> impl Iterator<Item = (IVec3, BlockData, u64)> + '_ {
        self.pending
            .iter()
            .map(|(pos, pending)| (*pos, pending.value, pending.ready_turn))
    }
}

/// 统一保存待提交的数据和最早生效回合。
#[derive(Clone)]
struct Deferred<T> {
    value: T,
    ready_turn: u64,
}

/// 按挂起表原顺序消费已到期事件。
fn take_ready<K, V>(
    pending: &mut HashMap<K, Deferred<V>>,
    turn: u64,
) -> impl Iterator<Item = (K, V)> {
    pending
        .extract_if(move |_, item| item.ready_turn <= turn)
        .map(|(key, item)| (key, item.value))
}

/// 延后印花：挂在宿主材料面，落地时写入面附着
#[derive(Clone)]
pub(crate) struct PendingStamp {
    pub host: BlockId,
    pub face_normal: IVec3,
    pub stamp: StampMaterialId,
}
