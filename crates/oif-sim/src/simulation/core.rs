use std::collections::{HashMap, HashSet};
use web_time::Instant;

use glam::IVec3;

use crate::blocks::{BlockData, BlockId};
use crate::session::SimulationDebugLog;
use crate::world::grid::WorldBlocks;
use bevy_ecs::prelude::Resource;

use super::behaviors::{BreakDebris, LaserBeam, apply_pending_labels, finish_turn, run_destroyers};
use super::markers::refresh_static_generated_markers;
use super::motion::{BlockMotion, PusherMotion};
use super::movement::{MovementDevices, PusherState, mark_structure_movement_phase};
use super::pending::PendingTurnEffects;
use super::signals::SignalNetworkCache;
use super::stats::SimulationStepStats;
use super::structure_state::StructureState;
use super::structures::{
    MovementHistory, StructureMove, apply_fragile_shatter_before_execute, arbitrate_movement_plan,
    execute_structure_moves_with_pushers, gravity_moves, merge_structure_movement_plan,
};
use super::suction::SuctionLinks;

/// 回合表现事件相对运动动画所处的阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationPhase {
    TurnStart,
    AfterMotion,
}

/// 单回合模拟输出：运动 DTO、通电表现与行为火花
#[derive(Clone, Default)]
pub struct TurnOutput {
    pub turn: u64,
    pub animations: HashMap<IVec3, BlockMotion>,
    pub pusher_animations: HashMap<IVec3, PusherMotion>,
    /// 本回合实际刷到有效材料面的滚刷机身份，供表现层播放一次行程。
    pub roller_strokes: Vec<BlockId>,
    pub powered_wires: HashSet<IVec3>,
    /// 本回合通电的用电器格（抬升器顶盘熄灭等）
    pub powered_devices: HashSet<IVec3>,
    /// 成功焊接的焊点对（本回合运动结束后，在两端格心连线中点播扩散粒子）
    pub weld_sparks: Vec<(IVec3, IVec3)>,
    /// 本回合成功落地的传送（源口、目标口、方块 id）；表现层闪烁并瞬时挪实体，不走移动动画
    pub teleport_flashes: Vec<(IVec3, IVec3, BlockId)>,
    /// 激光打镜等非破坏火花
    pub behavior_sparks: Vec<IVec3>,
    /// 移动后切掉的材料保留落点和身份，供本回合播放最后一段运动。
    pub cut_materials: HashMap<IVec3, BlockData>,
    /// 碰撞破碎和切割产生的碎片
    pub break_debris: Vec<BreakDebris>,
    pub laser_beams: Vec<LaserBeam>,
    /// 上一回合挂起、本回合开头落地的验收销毁：带材料种类，表现层采样贴图
    pub acceptance_sparks: Vec<BreakDebris>,
    pub stats: SimulationStepStats,
}

impl TurnOutput {
    /// 切割随本回合运动结束，运动前的脆性碰撞仍立即破碎。
    pub fn break_delay(&self, pos: IVec3, duration: f32) -> f32 {
        if self.cut_materials.contains_key(&pos) {
            duration
        } else {
            0.0
        }
    }

    /// 把语义阶段统一换算成表现延迟，避免粒子与声音各自猜测播放时机。
    pub fn presentation_delay(&self, phase: PresentationPhase, animation_duration: f32) -> f32 {
        match phase {
            PresentationPhase::TurnStart => 0.0,
            PresentationPhase::AfterMotion
                if !self.animations.is_empty()
                    || self
                        .pusher_animations
                        .values()
                        .any(|motion| motion.from_extension != motion.to_extension) =>
            {
                animation_duration
            }
            PresentationPhase::AfterMotion => 0.0,
        }
    }
}

/// 可跨回合复用的供电身份缓冲，图形界面和无头会话共用同一执行顺序。
#[derive(Default, Resource)]
pub struct TurnRunner {
    wire_ids: Vec<BlockId>,
    device_ids: Vec<BlockId>,
}

impl TurnRunner {
    /// 串行执行各阶段，直接借用宿主资源并将事件写入本回合输出。
    pub fn run(
        &mut self,
        world: &mut WorldBlocks,
        pending_effects: &mut PendingTurnEffects,
        signal_cache: &mut SignalNetworkCache,
        turn: u64,
        structure_state: &mut StructureState,
        movement_history: &mut MovementHistory,
        pusher_state: &mut PusherState,
        mut sim_log: Option<&mut SimulationDebugLog>,
        stats: Option<&mut SimulationStepStats>,
    ) -> TurnOutput {
        let start = Instant::now();
        let mut mark = start;
        sim_log = sim_log.filter(|log| log.enabled);
        let mut output = TurnOutput {
            turn,
            ..Default::default()
        };
        if let Some(log) = &mut sim_log {
            log.log(turn, "turn begin");
        }
        refresh_static_generated_markers(world);
        output.stats.prep_ms = mark_elapsed_ms(&mut mark);
        prepare_turn(world, pending_effects, structure_state, &mut output);
        let laser_devices = self.resolve_signals(
            world,
            signal_cache,
            &mut output,
            &mut mark,
            sim_log.as_deref_mut(),
        );
        move_structures(
            world,
            structure_state,
            movement_history,
            pusher_state,
            &mut output,
            &mut mark,
            sim_log.as_deref_mut(),
        );
        // 未发生二次扩展时，移动和激光结算共用同一批设备坐标。
        let laser_devices =
            laser_devices.unwrap_or_else(|| std::mem::take(&mut output.powered_devices));
        finish_turn(
            world,
            pending_effects,
            structure_state,
            &laser_devices,
            &mut output,
        );
        output.stats.behavior_ms = mark_elapsed_ms(&mut mark);
        signal_cache.refresh(world);
        output.stats.signal_refresh_ms = mark_elapsed_ms(&mut mark);
        output.stats.total_ms = start.elapsed().as_secs_f64() * 1000.0;
        output.stats.has_sample = true;
        if let Some(log) = sim_log {
            log.log(turn, format!("turn end: {:.2} ms", output.stats.total_ms));
        }
        if let Some(stats) = stats {
            *stats = output.stats.clone();
        }

        // 供电判定发生在移动前，表现坐标按移动后的身份一次重建。
        output.powered_devices = laser_devices;
        output.powered_devices.clear();
        let positions = signal_cache.positions(world);
        for (ids, cells) in [
            (&self.wire_ids, &mut output.powered_wires),
            (&self.device_ids, &mut output.powered_devices),
        ] {
            cells.extend(ids.iter().filter_map(|id| positions.get(id).copied()));
        }
        output
    }
}

/// 单次调用入口；连续会话应保留 TurnRunner，复用身份缓冲。
pub fn simulate_turn(
    world: &mut WorldBlocks,
    pending_effects: &mut PendingTurnEffects,
    signal_cache: &mut SignalNetworkCache,
    turn: u64,
    structure_state: &mut StructureState,
    movement_history: &mut MovementHistory,
    pusher_state: &mut PusherState,
    sim_log: Option<&mut SimulationDebugLog>,
    stats: Option<&mut SimulationStepStats>,
) -> TurnOutput {
    TurnRunner::default().run(
        world,
        pending_effects,
        signal_cache,
        turn,
        structure_state,
        movement_history,
        pusher_state,
        sim_log,
        stats,
    )
}

/// 回合准备系统：提交上一回合延后效果与本回合初始生成。
fn prepare_turn(
    world: &mut WorldBlocks,
    pending_effects: &mut PendingTurnEffects,
    structure_state: &mut StructureState,
    output: &mut TurnOutput,
) {
    let turn = output.turn;

    // 只有验收延续至下一回合开始，切割已经在命中回合结算。
    let mut structures_dirty = false;
    let destroyed: Vec<_> = pending_effects.take_ready_accepted(turn).collect();
    let removed: Vec<_> = destroyed
        .iter()
        .filter_map(|(pos, _)| {
            world
                .blocks
                .get(pos)
                .filter(|b| b.kind.is_material())
                .map(|b| (*pos, b.id))
        })
        .collect();
    world.detach_materials(removed);
    for (pos, kind) in destroyed {
        if !world.is_material_at(pos) {
            continue;
        }
        world.remove(&pos);
        structures_dirty = true;
        output.acceptance_sparks.push(BreakDebris { pos, kind });
    }
    // 上一回合挂起的滚刷漆 / 印花：停稳后再附着
    structures_dirty |= apply_pending_labels(world, pending_effects, turn);
    // 首回合在模拟内部提交初始生成，GUI 预览和无头会话使用同一判定。
    if turn == 1 {
        pending_effects.schedule_generation(world, turn, &HashSet::new());
    }
    // 上一回合调度的生成：须在重力前落地，否则会多悬一回合才下落
    structures_dirty |= place_ready_generated_materials(world, pending_effects, turn);
    if structures_dirty {
        structure_state.refresh_material_structures(world);
    }
}

/// 供电解析与位移前的身份记录。
impl TurnRunner {
    /// 先探测光束再求供电，保留第一轮的激光设备用于销毁阶段。
    fn resolve_signals(
        &mut self,
        world: &mut WorldBlocks,
        signal_cache: &mut SignalNetworkCache,
        output: &mut TurnOutput,
        mark: &mut Instant,
        sim_log: Option<&mut SimulationDebugLog>,
    ) -> Option<HashSet<IVec3>> {
        let turn = output.turn;
        // —— 阶段 1 信号：光学探测（不销毁）→ 二次供电 ——
        signal_cache.refresh(world);
        let mut powered_components = signal_cache.powered_components(world, &HashSet::new());
        let mut powered_devices = signal_cache.powered_devices(world, &powered_components);
        let laser_hit_detectors = run_destroyers(world, &powered_devices, false, output);
        let laser_devices = signal_cache
            .add_laser_power(world, &laser_hit_detectors, &mut powered_components)
            .then(|| {
                std::mem::replace(
                    &mut powered_devices,
                    signal_cache.powered_devices(world, &powered_components),
                )
            });
        self.wire_ids.clear();
        self.device_ids.clear();
        if !powered_components.is_empty() {
            self.wire_ids
                .extend(signal_cache.powered_wire_ids(&powered_components));
            self.device_ids
                .extend(powered_devices.iter().map(|pos| world.blocks[pos].id));
        }
        output.stats.signal_ms = mark_elapsed_ms(mark);
        if let Some(sim_log) = sim_log {
            sim_log.log(
                turn,
                format!(
                    "signals: {} powered networks, {} powered devices, {} laser-hit detectors",
                    powered_components.len(),
                    powered_devices.len(),
                    laser_hit_detectors.len()
                ),
            );
            for &pos in &powered_devices {
                if let Some(block) = world.blocks.get(&pos) {
                    sim_log.log(
                        turn,
                        format!(
                            "  powered device at ({}, {}, {}) {:?}",
                            pos.x, pos.y, pos.z, block.kind
                        ),
                    );
                }
            }
        }

        output.powered_devices = powered_devices;
        laser_devices
    }
}

/// 统一标记、仲裁并提交重力和设备驱动的位移。
fn move_structures(
    world: &mut WorldBlocks,
    structure_state: &mut StructureState,
    movement_history: &mut MovementHistory,
    pusher_state: &mut PusherState,
    output: &mut TurnOutput,
    mark: &mut Instant,
    mut sim_log: Option<&mut SimulationDebugLog>,
) {
    let turn = output.turn;
    let powered_devices = &output.powered_devices;
    let sample = &mut output.stats;
    let mut devices = MovementDevices::collect(world, powered_devices, pusher_state);
    let mut rebuild = HashSet::new();
    for (pos, head) in devices.actuating() {
        if let Some(log) = sim_log.as_mut() {
            log.log(
                turn,
                format!(
                    "  actuating pusher/blocker at ({}, {}, {})",
                    pos.x, pos.y, pos.z
                ),
            );
        }
        let Some(structure) = structure_state.structure(pos) else {
            continue;
        };
        let id = structure.id;
        if !structure.head_of.is_empty() || rebuild.contains(&id) {
            continue;
        }
        if !structure.is_anchored()
            || devices.hard_heads.contains(&head)
            || (structure_state.id_at(head) == Some(id)
                && !structure.anchored_members.contains(&head))
        {
            rebuild.insert(id);
        }
    }
    for id in rebuild {
        structure_state.rebuild_deform_for(world, id);
    }

    let suction = SuctionLinks::rebuild(world, structure_state, powered_devices);
    sample.deform_prepare_ms = mark_elapsed_ms(mark);

    // —— 阶段 2 运动标记：重力 + 通电设备，再 merge ——
    let mut movement_plan = gravity_moves(world, structure_state, &devices.hard_heads, &suction);
    sample.gravity_ms = mark_elapsed_ms(mark);
    if let Some(sim_log) = sim_log.as_mut() {
        log_movement_plan(turn, sim_log, world, "gravity", &movement_plan);
    }

    sample.marker_before_move_ms = mark_elapsed_ms(mark);

    let (device_movement_plan, conveyor_diag) = mark_structure_movement_phase(
        world,
        powered_devices,
        structure_state,
        pusher_state,
        &suction,
        &mut devices,
    );
    if let Some(sim_log) = sim_log.as_mut() {
        let avg = if conveyor_diag.can_translate_calls == 0 {
            0.0
        } else {
            conveyor_diag.can_translate_ms / f64::from(conveyor_diag.can_translate_calls)
        };
        sim_log.log(
            turn,
            format!(
                "conveyor mark: attempts={} can_translate_calls={} ({:.2}ms, avg {:.3}ms/call) cache_hits={} emitted={} deduped={}",
                conveyor_diag.attempts,
                conveyor_diag.can_translate_calls,
                conveyor_diag.can_translate_ms,
                avg,
                conveyor_diag.cache_hits,
                conveyor_diag.emitted,
                conveyor_diag.deduped,
            ),
        );
        log_movement_plan(turn, sim_log, world, "devices", &device_movement_plan);
    }
    movement_plan = merge_structure_movement_plan(
        movement_plan,
        device_movement_plan,
        movement_history,
        structure_state,
        world,
    );
    movement_plan = arbitrate_movement_plan(world, structure_state, &suction, movement_plan);
    if let Some(sim_log) = sim_log.as_mut() {
        log_movement_plan(turn, sim_log, world, "merged", &movement_plan);
    }
    sample.movement_mark_ms = mark_elapsed_ms(mark);

    // —— 阶段 3a 脆弱碎裂：按运动计划移除冲突脆弱材料，再执行位姿 ——
    let fragile_debris =
        apply_fragile_shatter_before_execute(world, &mut movement_plan, structure_state);

    // —— 阶段 3b 执行运动：位姿/推杆，再重生静态 marker ——
    let (animations, mut pusher_animations, extension_commits) =
        execute_structure_moves_with_pushers(
            world,
            movement_plan,
            structure_state,
            movement_history,
            devices.hard_heads,
            &suction,
        );
    // 粘头/空头推动只有执行成功才提交伸出/收回（按 BlockId，避免互推后坐标过期）
    for (id, (pos, extended)) in extension_commits {
        pusher_state.set_extended(world, id, pos, extended);
    }
    pusher_state.fill_sustained_animations(world, &mut pusher_animations);
    sample.movement_execute_ms = mark_elapsed_ms(mark);

    refresh_static_generated_markers(world);
    sample.marker_after_move_ms = mark_elapsed_ms(mark);

    output.animations = animations;
    output.pusher_animations = pusher_animations;
    output.break_debris.extend(
        fragile_debris
            .into_iter()
            .map(|(pos, kind)| BreakDebris { pos, kind }),
    );
}

/// 落地 ready_turn 已到的生成材料，并焊接同参共生成块；有落地则返回 true
fn place_ready_generated_materials(
    world: &mut WorldBlocks,
    pending_effects: &mut PendingTurnEffects,
    turn: u64,
) -> bool {
    let mut placed = Vec::new();
    for (pos, block) in pending_effects.take_ready_blocks(turn) {
        if world.can_place_platform_at(pos) {
            world.insert(pos, block);
            // 不播 SpawnScale：上一回合 pending 预览已播完生长，落地保持最终尺寸
            placed.push(pos);
        }
    }
    // 同参相连生成器本回合同时生成的材料焊接为同一结构
    weld_co_generated_materials(world, &placed);
    !placed.is_empty()
}

/// 同回合共生成且相邻的材料焊成一体
fn weld_co_generated_materials(world: &mut WorldBlocks, placed: &[IVec3]) {
    if placed.len() < 2 {
        return;
    }
    let mut pairs = Vec::new();
    let placed_set: HashSet<IVec3> = placed.iter().copied().collect();
    for &pos in placed {
        let key = world.generator_settings(pos).trigger_key();
        // 正轴刚好对应字典序较大的相邻格，避免同一焊缝处理两次。
        for offset in [IVec3::X, IVec3::Y, IVec3::Z] {
            let neighbor = pos + offset;
            if !placed_set.contains(&neighbor) || !world.is_material_at(neighbor) {
                continue;
            }
            if world.generator_settings(neighbor).trigger_key() == key {
                pairs.push((pos, neighbor));
            }
        }
    }
    world.weld_pairs(pairs);
}

/// 从上一阶段时间戳开始计时，并将计时起点推进到当前时刻。
fn mark_elapsed_ms(mark: &mut Instant) -> f64 {
    let now = Instant::now();
    let elapsed = now.saturating_duration_since(*mark).as_secs_f64() * 1000.0;
    *mark = now;
    elapsed
}

/// 输出阶段运动摘要与前八个平移成员，便于复核仲裁顺序。
fn log_movement_plan(
    turn: u64,
    sim_log: &mut crate::session::SimulationDebugLog,
    world: &WorldBlocks,
    label: &str,
    moves: &[StructureMove],
) {
    if moves.is_empty() {
        return;
    }
    sim_log.log(turn, format!("{label}: {} movement(s)", moves.len()));
    for movement in moves {
        match movement {
            StructureMove::Translate {
                structure,
                offset,
                actors,
                mark,
                source,
                ..
            } => {
                sim_log.log(
                    turn,
                    format!(
                        "  translate {} cell(s) by ({}, {}, {}) mark={mark:?} source={source:?} actors={actors:?}",
                        structure.len(),
                        offset.x,
                        offset.y,
                        offset.z,
                    ),
                );
                for pos in structure.iter().take(8) {
                    let kind = world
                        .blocks
                        .get(pos)
                        .map(|block| format!("{:?}", block.kind))
                        .unwrap_or_else(|| "?".into());
                    sim_log.log(
                        turn,
                        format!("    at ({}, {}, {}) {kind}", pos.x, pos.y, pos.z),
                    );
                }
                if structure.len() > 8 {
                    sim_log.log(turn, format!("    ... {} more", structure.len() - 8));
                }
            }
            StructureMove::Rotate {
                structure,
                pivot,
                clockwise,
                source,
                ..
            } => {
                sim_log.log(
                    turn,
                    format!(
                        "  rotate {} cell(s) pivot=({}, {}, {}) clockwise={clockwise} source={source:?}",
                        structure.len(),
                        pivot.x,
                        pivot.y,
                        pivot.z,
                    ),
                );
            }
        }
    }
}
