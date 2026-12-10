use crate::simulation::core::{TurnOutput, TurnRunner};
use crate::simulation::movement::PusherState;
use crate::simulation::pending::PendingTurnEffects;
use crate::simulation::signals::SignalNetworkCache;
use crate::simulation::stats::SimulationStepStats;
use crate::simulation::structure_state::StructureState;
use crate::simulation::structures::MovementHistory;
use crate::world::grid::WorldBlocks;

use super::SimulationDebugLog;
use super::control::SimulationControl;

/// 自有模拟会话：世界与回合状态，无 Bevy App
pub struct SimSession {
    runner: TurnRunner,
    pub world: WorldBlocks,
    pub pending_effects: PendingTurnEffects,
    pub signal_cache: SignalNetworkCache,
    pub structure_state: StructureState,
    pub movement_history: MovementHistory,
    pub pusher_state: PusherState,
    pub control: SimulationControl,
    pub log: SimulationDebugLog,
    pub stats: SimulationStepStats,
}

impl SimSession {
    /// 新建空会话
    pub fn new() -> Self {
        Self {
            runner: TurnRunner::default(),
            world: WorldBlocks::default(),
            pending_effects: PendingTurnEffects::default(),
            signal_cache: SignalNetworkCache::default(),
            structure_state: StructureState::default(),
            movement_history: MovementHistory::default(),
            pusher_state: PusherState::default(),
            control: SimulationControl::default(),
            log: SimulationDebugLog::default(),
            stats: SimulationStepStats::default(),
        }
    }

    /// 是否处于模拟中（运行或已推进过回合）
    pub fn is_active(&self) -> bool {
        self.control.is_active()
    }

    /// 只读控制面
    pub fn control(&self) -> &SimulationControl {
        &self.control
    }

    /// 开局：快照世界与结构，重建推杆状态
    pub fn begin_simulation(&mut self) {
        self.control.begin(
            &self.world,
            &mut self.structure_state,
            &mut self.pusher_state,
        );
    }

    /// 请求连续跑回合
    pub fn request_continuous_run(&mut self) {
        self.control.run(
            &self.world,
            &mut self.structure_state,
            &mut self.pusher_state,
        );
    }

    /// 回滚到开局检查点
    pub fn rollback(&mut self) {
        self.control.rollback(
            &mut self.world,
            &mut self.pending_effects,
            &mut self.structure_state,
            &mut self.movement_history,
            &mut self.pusher_state,
        );
    }

    /// 清空会话到默认空世界
    pub fn reset(&mut self) {
        self.rollback();
        self.world = WorldBlocks::default();
        self.pending_effects.clear();
        self.signal_cache = SignalNetworkCache::default();
        self.structure_state.clear();
        self.movement_history.clear();
        self.pusher_state.clear();
        self.control.reset();
    }

    /// 推进下一回合并更新控制面回合计数
    pub fn simulate_next_turn(&mut self) -> TurnOutput {
        self.simulate_next_turn_with_logging(true)
    }

    /// 推进下一回合；批量性能测试可关闭逐块日志，避免观测本身污染耗时
    pub fn simulate_next_turn_with_logging(&mut self, logging: bool) -> TurnOutput {
        let next_turn = self.control.turn + 1;
        let output = self.runner.run(
            &mut self.world,
            &mut self.pending_effects,
            &mut self.signal_cache,
            next_turn,
            &mut self.structure_state,
            &mut self.movement_history,
            &mut self.pusher_state,
            logging.then_some(&mut self.log),
            Some(&mut self.stats),
        );
        self.control.turn = next_turn;
        output
    }
}

impl Default for SimSession {
    fn default() -> Self {
        Self::new()
    }
}
