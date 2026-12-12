use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet, hash_map::Entry};

use crate::game::audio::{PlaySound, SoundId};
use crate::game::blocks::BlockData;
use crate::game::simulation::movement::PusherState;
use crate::game::simulation::pending::PendingTurnEffects;
use crate::game::simulation::signals::SignalNetworkCache;
use crate::game::simulation::stats::SimulationStepStats;
use crate::game::simulation::structure_state::StructureState;
use crate::game::simulation::structures::MovementHistory;
use crate::game::simulation::{BreakCause, core::PresentationPhase};
use crate::game::state::{BuilderMode, SimulationState};
use crate::game::world::animation::{
    AnimationTiming, BlockAnimation, BlockAnimationKind, Fracture, SIMULATION_TURN_SECONDS,
};
use crate::game::world::grid::{WorldBlocks, grid_to_world};
use crate::game::world::rendering::{BlockEntityIndex, SceneRenderMut, apply_turn_output};
use crate::game::world::rendering::{
    PendingGeneratedPreview, PendingTeleportSnap, PortalFlashQueue, SceneChunkMeshes,
    WorldRenderAssets, spawn_pending_generated_block,
};
use crate::sim_bridge::TurnOutput;
use oif_sim::simulation::core::TurnRunner;

/// 表现层提交状态：已提交世界与上次通电电线集
#[derive(Resource, Default)]
pub struct SimulationPresentationState {
    pub last_powered_wires: HashSet<IVec3>,
    pub last_powered_devices: HashSet<IVec3>,
    /// 滚刷机的独立往返端点与排队动画。
    pub roller_animations: crate::game::world::roller_animation::RollerAnimations,
}

/// 已提交的模拟回合：只携带表现所需的前态、输出与播放时长
#[derive(Message)]
pub struct TurnCommitted {
    epoch: oif_sim::session::SessionEpoch,
    before: WorldBlocks,
    output: TurnOutput,
    animation_duration: f32,
}

/// 回合表现所需的场景依赖集合
#[derive(SystemParam)]
pub struct SimulationPresentationDeps<'w, 's> {
    pending_teleports: Query<'w, 's, (Entity, &'static PendingTeleportSnap)>,
    pub(crate) world: Res<'w, WorldBlocks>,
    pub(crate) presentation: ResMut<'w, SimulationPresentationState>,
    pub(crate) block_index: ResMut<'w, BlockEntityIndex>,
    pub(crate) scene_chunks: ResMut<'w, SceneChunkMeshes>,
    pub(crate) meshes: ResMut<'w, Assets<Mesh>>,
    pub(crate) render_assets: Option<Res<'w, WorldRenderAssets>>,
    pub(crate) portal_flash_queue: ResMut<'w, PortalFlashQueue>,
}

/// 每帧最多消费一个回合，保留余量，只有真正推进时才拷贝表现所需的前态。
pub(crate) fn take_due_turn(
    simulation: &mut SimulationState,
    world: &WorldBlocks,
    elapsed: f32,
    interval: f32,
) -> Option<WorldBlocks> {
    if simulation.step_requested {
        simulation.step_requested = false;
        simulation.accumulator = 0.0;
    } else {
        simulation.accumulator += elapsed;
        if simulation.accumulator < interval {
            return None;
        }
        simulation.accumulator -= interval;
    }
    Some(world.clone())
}

/// 原地推进权威模拟状态并发布已提交回合
pub fn advance_simulation(
    mut runner: ResMut<TurnRunner>,
    time: Res<Time>,
    builder_mode: Res<BuilderMode>,
    mut simulation: ResMut<SimulationState>,
    mut world: ResMut<WorldBlocks>,
    mut pending_effects: ResMut<PendingTurnEffects>,
    mut signal_cache: ResMut<SignalNetworkCache>,
    mut structure_state: ResMut<StructureState>,
    mut movement_history: ResMut<MovementHistory>,
    mut pusher_state: ResMut<PusherState>,
    mut committed_turns: MessageWriter<TurnCommitted>,
) {
    if *builder_mode != BuilderMode::Play || (!simulation.running && !simulation.step_requested) {
        return;
    }

    // 游玩预览直接使用回合进度，橱窗调试面板使用秒，两者保留原有累积精度。
    let elapsed = time.delta_secs() * simulation.speed / SIMULATION_TURN_SECONDS;
    let Some(before) = take_due_turn(&mut simulation, &world, elapsed, 1.0) else {
        return;
    };
    let next_turn = simulation.turn + 1;
    let output = runner.run(
        &mut world,
        &mut pending_effects,
        &mut signal_cache,
        next_turn,
        &mut structure_state,
        &mut movement_history,
        &mut pusher_state,
        None,
        None,
    );
    simulation.turn = next_turn;
    committed_turns.write(TurnCommitted {
        epoch: simulation.epoch().clone(),
        before,
        output,
        animation_duration: if simulation.running {
            SIMULATION_TURN_SECONDS / simulation.speed.max(0.001)
        } else {
            SIMULATION_TURN_SECONDS
        },
    });
}

/// 游玩和橱窗共用的回合呈现流程，各自维护上回合的通电集合。
pub(crate) fn present_turn(
    before: &WorldBlocks,
    after: &WorldBlocks,
    output: &TurnOutput,
    wires: &mut HashSet<IVec3>,
    duration: f32,
    scene: &mut SceneRenderMut,
    portals: &mut PortalFlashQueue,
) -> (SimulationStepStats, Vec<Fracture>) {
    let mut stats = output.stats.clone();
    let fractures = apply_turn_output(
        before, after, output, wires, duration, scene, &mut stats, portals,
    );
    wires.clone_from(&output.powered_wires);
    (stats, fractures)
}

/// 消费已提交回合并更新场景、动画、音效和表现统计
pub fn present_simulation_turns(
    simulation: Res<SimulationState>,
    mut committed_turns: MessageReader<TurnCommitted>,
    mut commands: Commands,
    mut sounds: MessageWriter<PlaySound>,
    mut deps: SimulationPresentationDeps,
) {
    let Some(render_assets) = deps.render_assets.as_ref() else {
        committed_turns.clear();
        return;
    };
    for committed in committed_turns.read() {
        if !simulation.epoch().matches(&committed.epoch) || simulation.turn != committed.output.turn
        {
            continue;
        }
        // 帧间隔波动、加速或连续单步可能让新回合早于旧传送结束。
        // 先按回合前的世界完成出口绑定，避免旧瞬移覆盖新位移并移除新动画。
        for (entity, snap) in &deps.pending_teleports {
            snap.path.apply(
                &mut commands,
                &mut deps.block_index,
                &committed.before,
                entity,
                &mut deps.portal_flash_queue,
            );
        }
        let output = &committed.output;
        let mut scene = SceneRenderMut {
            commands: &mut commands,
            meshes: &mut deps.meshes,
            render_assets,
            block_index: &mut deps.block_index,
            scene_chunks: &mut deps.scene_chunks,
        };
        let (presentation_stats, fractures) = present_turn(
            &committed.before,
            &deps.world,
            output,
            &mut deps.presentation.last_powered_wires,
            committed.animation_duration,
            &mut scene,
            &mut deps.portal_flash_queue,
        );
        commands.insert_resource(presentation_stats);
        let duration = committed.animation_duration;
        let turn_start = output.presentation_delay(PresentationPhase::TurnStart, duration);
        let after_motion = output.presentation_delay(PresentationPhase::AfterMotion, duration);
        for &block_id in &output.roller_strokes {
            deps.presentation
                .roller_animations
                .enqueue(block_id, duration, after_motion);
        }
        let mut play = |sound, position, gain, delay, speed| {
            sounds.write(PlaySound {
                sound,
                position: Some(position),
                gain,
                delay,
                speed,
            });
        };
        use SoundId::*;
        let midpoint = |from, to| grid_to_world(from).lerp(grid_to_world(to), 0.5);
        for &(from, to) in &output.weld_sparks {
            play(Weld, midpoint(from, to), 1.0, after_motion, 1.0);
        }
        for fracture in fractures {
            let (progress, speed) = match fracture.event.cause {
                BreakCause::Drill { .. } => (0.0, 1.0),
                BreakCause::Laser { .. } => (0.0, 1.45),
                BreakCause::Crush { .. } => (0.75, 0.8),
            };
            play(
                DrillBreak,
                fracture.contact(progress),
                1.0,
                fracture.time_at(progress) * duration,
                speed,
            );
        }
        for effect in &output.acceptance_sparks {
            play(Acceptance, grid_to_world(effect.pos), 1.0, turn_start, 1.0);
        }
        for &(from, to, _) in &output.teleport_flashes {
            play(SciFi, midpoint(from, to), 1.0, turn_start, 1.0);
        }
        for &pos in &output.behavior_sparks {
            play(MachineWork, grid_to_world(pos), 0.7, turn_start, 1.0);
        }
        let speed = SIMULATION_TURN_SECONDS / duration.max(f32::EPSILON);
        for (&pos, motion) in &output.pusher_animations {
            if motion.from_extension == motion.to_extension {
                continue;
            }
            let sound = if motion.to_extension > motion.from_extension {
                PusherExtend
            } else {
                PusherRetract
            };
            play(sound, grid_to_world(pos), 1.0, turn_start, speed);
        }
        for &pos in &output.powered_devices {
            use oif_sim::blocks::BlockKind::{CounterRotator, Lifter, Rotator};
            if matches!(
                deps.world.blocks().get(&pos).map(|b| b.kind),
                Some(Rotator | CounterRotator | Lifter)
            ) {
                play(MachineWork, grid_to_world(pos), 0.75, turn_start, 1.0);
            }
        }
        deps.presentation
            .last_powered_devices
            .clone_from(&output.powered_devices);
    }
}

/// 将编辑预测或已提交操作投影到预览实体；只有模拟队列会影响材料落地
pub fn refresh_pending_generated_previews(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pending_previews: Query<(Entity, &PendingGeneratedPreview, &mut Transform)>,
    render_assets: Option<Res<WorldRenderAssets>>,
    world: Res<WorldBlocks>,
    pending_effects: Res<PendingTurnEffects>,
    simulation: Res<SimulationState>,
    mut committed_source: Local<Option<bool>>,
    mut remaining: Local<HashMap<IVec3, (BlockData, u64)>>,
) {
    let Some(render_assets) = render_assets else {
        return;
    };
    let committed = simulation.turn > 0;
    let source_changed = if committed {
        pending_effects.is_changed()
    } else {
        world.is_changed()
    };
    let reconcile = committed_source.replace(committed) != Some(committed)
        || render_assets.is_changed()
        || source_changed;
    if !reconcile && !simulation.is_changed() {
        return;
    }
    // 延用上次分配的暂存表，消费后 drain 清空，只有来源变化才重新填充。
    if reconcile {
        if committed {
            remaining.extend(
                pending_effects
                    .pending_entries()
                    .map(|(pos, block, turn)| (pos, (block, turn))),
            );
        } else {
            remaining.extend(
                oif_sim::simulation::planned_generation(&world, 1, &HashSet::new())
                    .into_iter()
                    .map(|item| (item.pos, (item.block, 1))),
            );
        }
    }
    let progress = |ready_turn: u64| match ready_turn.saturating_sub(simulation.turn) {
        0 => 1.0,
        1 => simulation.accumulator.clamp(0.0, 1.0),
        _ => 0.0,
    };
    for (entity, preview, mut transform) in &mut pending_previews {
        if reconcile {
            match remaining.entry(preview.pos) {
                Entry::Occupied(slot) if *slot.get() == (preview.block, preview.ready_turn) => {
                    slot.remove();
                }
                _ => {
                    commands.entity(entity).despawn();
                    continue;
                }
            }
        }
        let scale = Vec3::splat(progress(preview.ready_turn));
        if transform.scale != scale {
            transform.scale = scale;
        }
    }
    for (pos, (block, ready_turn)) in remaining.drain() {
        spawn_pending_generated_block(
            &mut commands,
            &mut meshes,
            &render_assets,
            &world,
            pos,
            block,
            ready_turn,
            Some(BlockAnimation {
                block_id: block.id,
                from_pos: pos,
                to_pos: pos,
                from_facing: block.facing,
                to_facing: block.facing,
                kind: BlockAnimationKind::SpawnScale,
                duration: Some(SIMULATION_TURN_SECONDS),
                progress: Some(progress(ready_turn)),
            }),
            AnimationTiming::simulation(SIMULATION_TURN_SECONDS),
        );
    }
}
