//! 共享调试路由，直接借用无头会话或游戏正在使用的 ECS 资源。
use crate::game::session;
use bevy::prelude::{IVec3, Vec3};
use oif_sim::simulation::structure_state::StructureState;
use oif_sim::{SimSession, SimulationDebugLog, WorldBlocks};
use serde_json::{Value, json};

use super::embedded::Client;
use super::protocol::{
    DebugHttpCommand::{self, *},
    help_json, json_error, json_ok,
};
use super::snapshot::*;
use super::standalone::HeadlessDebugState;
use super::world_ops::{block_kinds_json, parse_facing, place_blocks_box, required_kind};

/// 每条命令独占一次借用，避免复制世界或替换 ECS 资源。
pub(super) enum Target<'a, 'w, 's> {
    Headless(&'a mut HeadlessDebugState),
    Embedded(&'a mut Client<'w, 's>),
}

impl<'a> Target<'a, '_, '_> {
    /// 只读查询不触发游戏资源的变更检测。
    fn view(&self) -> (&WorldBlocks, &StructureState) {
        match self {
            Self::Headless(s) => (&s.session.world, &s.session.structure_state),
            Self::Embedded(c) => (&c.playing.world, &c.playing.structure_state),
        }
    }

    /// 返回当前会话维护的日志。
    fn log(self) -> &'a mut SimulationDebugLog {
        match self {
            Self::Headless(s) => &mut s.session.log,
            Self::Embedded(c) => &mut c.sim_log,
        }
    }

    /// 入口处理全局命令和世界可访问性，其余命令共享同一套分发。
    pub(super) fn route(self, command: DebugHttpCommand) -> String {
        match self.dispatch(command) {
            Ok(body) => body,
            Err(error) => json_error(&error),
        }
    }

    /// 只有会话切换和客户端视图需要宿主自己的资源。
    fn dispatch(mut self, command: DebugHttpCommand) -> Result<String, String> {
        let data = match command {
            Help => return Ok(help_json()),
            BlockKinds => return Ok(block_kinds_json()),
            GetPerf => match self {
                Self::Embedded(c) => c.perf(),
                Self::Headless(s) => headless_perf_json(s.last_load_ms, &s.session.stats),
            },
            GetPlayers => {
                let player = match self {
                    Self::Embedded(c) => c.player_entry(),
                    Self::Headless(_) => None,
                };
                json!({ "players": player.as_slice() })
            }
            GetStatus => match self {
                Self::Embedded(c) => c.status(),
                Self::Headless(s) => {
                    headless_status_json(&s.session.control, s.current_save.as_deref(), s.dirty)
                }
            },
            CaptureScreenshot { target } => match self {
                Self::Embedded(c) => c.screenshot(&target)?,
                Self::Headless(_) => {
                    return Err("screenshot only available in the embedded game client".into());
                }
            },
            LoadSave { name } if name.is_empty() => {
                return Err(match self {
                    Self::Embedded(_) => "session/enter requires ?name=",
                    Self::Headless(_) => "loadSave/session enter requires ?name=",
                }
                .into());
            }
            LoadSave { name } => match self {
                Self::Embedded(c) => c.enter(&name)?,
                Self::Headless(s) => {
                    let load_ms = s.load(name)?;
                    json!({ "save": s.current_save, "load_ms": load_ms, "simulation": session_status_json(&s.session.control) })
                }
            },
            SessionSave | SessionExit => match self {
                Self::Headless(_) if matches!(command, SessionSave) => {
                    return Err("session/save is disabled for ephemeral headless test saves".into());
                }
                Self::Headless(s) => reset(s, true),
                Self::Embedded(c) if !c.in_world() => return Err("not in world".into()),
                Self::Embedded(c) if matches!(command, SessionSave) => {
                    session::save_current_world(&mut c.commands);
                    json!({ "queued": true })
                }
                Self::Embedded(c) => {
                    session::exit_to_main_menu(&mut c.commands, false);
                    json!({ "exited": true })
                }
            },
            _ if matches!(&self, Self::Embedded(c) if !c.in_world()) => {
                return Err("game is not in Playing mode".into());
            }
            TeleportPlayer {
                x,
                y,
                z,
                yaw,
                pitch,
                look_at,
            } => match self {
                Self::Embedded(c) => c.teleport(Vec3::new(x, y, z), yaw, pitch, look_at)?,
                Self::Headless(_) => {
                    return Err("player teleport only available in the embedded game client".into());
                }
            },
            WorldReset => match self {
                Self::Embedded(_) => {
                    return Err("use headless oif-debug-http binary for world/reset".into());
                }
                Self::Headless(s) => reset(s, false),
            },
            GetPosBlock(query) => {
                let (world, structures) = self.view();
                let mut response = json!({});
                if let Self::Embedded(c) = &self {
                    response["cursor"] = c.cursor();
                    if query.coords == [None; 3] && query.id.is_none() {
                        return Ok(json_ok(response));
                    }
                }
                let pos = query.resolve(world)?;
                response["pos"] = pos_json(pos);
                response["block"] = block_json_with_structure(world, Some(structures), pos);
                response
            }
            GetBlocks(query) => {
                let (world, structures) = self.view();
                filtered_blocks(world, structures, query)?
            }
            GetAcceptors => {
                let (world, structures) = self.view();
                json!({ "acceptors": acceptors_json(world, structures) })
            }
            GetStructure(query, structure_id) => {
                let (world, structures): (&WorldBlocks, &mut StructureState) = match self {
                    Self::Headless(s) => (&s.session.world, &mut s.session.structure_state),
                    Self::Embedded(c) => (&c.playing.world, &mut c.playing.structure_state),
                };
                let structure = resolve_structure_query(world, structures, query, structure_id)?;
                json!({ "structure": structure })
            }
            GetPower(query) => {
                let pos = query.resolve(self.view().0)?;
                match self {
                    Self::Headless(s) => {
                        power_query_json(&mut s.session.signal_cache, &s.session.world, pos)
                    }
                    Self::Embedded(c) => {
                        power_query_json(&mut c.playing.signal_cache, &c.playing.world, pos)
                    }
                }
            }
            GetLogs { limit } => return Ok(self.log().recent_json(limit)),
            ClearLogs => {
                self.log().clear();
                json!({})
            }
            PlaceBlock {
                start: a,
                end: b,
                kind,
                facing,
            } => {
                let kind = required_kind(&kind)?;
                let facing =
                    parse_facing(&facing).ok_or_else(|| format!("unknown facing `{facing}`"))?;
                let world = match self {
                    Self::Headless(ref mut s) => &mut s.session.world,
                    Self::Embedded(ref mut c) => &mut *c.playing.world,
                };
                let (placed, skipped) = place_blocks_box(world, a, b, kind, facing);
                if placed.is_empty() {
                    return Err(format!(
                        "cannot place {kind:?} in box ({},{},{})-({},{},{})",
                        a.x, a.y, a.z, b.x, b.y, b.z
                    ));
                }
                match self {
                    Self::Headless(s) => s.dirty = true,
                    Self::Embedded(c) => c.edited(&placed),
                }
                let truncated = placed.len() + skipped.len() > 1000;
                let list = |items: &[IVec3]| (!truncated).then(|| cells(items));
                json!({
                    "from": pos_json(a), "to": pos_json(b),
                    "placed": list(&placed), "skipped": list(&skipped),
                    "first_placed": placed.first().copied().map(pos_json),
                    "last_placed": placed.last().copied().map(pos_json),
                    "placed_count": placed.len(), "skipped_count": skipped.len(),
                    "positions_truncated": truncated,
                })
            }
            Run | RunOneTurn | RunN { .. } | BeginSimulation | SimPause => {
                self.simulate(command)?
            }
        };
        Ok(json_ok(data))
    }

    /// 控制面共享开局检查点，游戏端排队单步，无头端同步完成回合。
    fn simulate(self, command: DebugHttpCommand) -> Result<Value, String> {
        let mut result = json!({});
        let simulation = match self {
            Self::Embedded(c) => {
                if matches!(command, SimPause) {
                    c.simulation.pause();
                } else {
                    c.check_simulation()?;
                    if matches!(command, RunN { .. }) {
                        return Err("use headless oif-debug-http for /sim/run?n=; embedded supports /run and /runOneTurn".into());
                    }
                    let starting = !c.simulation.is_active();
                    let world = &mut c.playing;
                    let start = if matches!(command, Run) {
                        oif_sim::SimulationControl::run
                    } else {
                        oif_sim::SimulationControl::begin
                    };
                    start(
                        &mut c.simulation,
                        &world.world,
                        &mut world.structure_state,
                        &mut world.pusher_state,
                    );
                    if starting {
                        c.started();
                    }
                    let turn = c.simulation.turn;
                    match command {
                        Run => c.sim_log.log(turn, "HTTP /run"),
                        RunOneTurn => {
                            c.simulation.step()?;
                            c.sim_log
                                .log(turn.saturating_add(1), "HTTP /runOneTurn queued");
                        }
                        _ => {
                            result["started"] = starting.into();
                            c.sim_log.log(turn, "HTTP /beginSimulation");
                        }
                    }
                }
                c.simulation_view()
            }
            Self::Headless(s) => {
                let core = &mut s.session;
                if !matches!(command, SimPause) {
                    s.dirty = true;
                }
                match command {
                    SimPause => core.control.running = false,
                    BeginSimulation => core.begin_simulation(),
                    Run => {
                        core.request_continuous_run();
                        core.log
                            .log(core.control.turn, "HTTP /run (headless batch)");
                        for _ in 0..10 {
                            core.simulate_next_turn();
                        }
                        result["note"] = "headless /run executes 10 turns immediately".into();
                    }
                    RunOneTurn => {
                        core.begin_simulation();
                        core.simulate_next_turn();
                        core.log
                            .log(core.control.turn, "HTTP /runOneTurn (headless)");
                    }
                    RunN { n } => return Ok(run_batch(core, n)),
                    _ => unreachable!("only simulation commands are routed here"),
                }
                session_status_json(&core.control)
            }
        };
        result["simulation"] = simulation;
        Ok(result)
    }
}

/// 重置临时会话时同步清空上一次加载的元数据。
fn reset(state: &mut HeadlessDebugState, exited: bool) -> Value {
    state.current_save = None;
    state.last_load_ms = None;
    state.dirty = false;
    state.session.reset();
    let mut result = json!({ "simulation": session_status_json(&state.session.control) });
    if exited {
        result["exited"] = true.into();
    }
    result
}

/// 仅无头模式支持同步多回合采样。
fn run_batch(core: &mut SimSession, n: u64) -> Value {
    let begin_started = std::time::Instant::now();
    core.begin_simulation();
    let begin_ms = begin_started.elapsed().as_secs_f64() * 1000.0;
    let mut stages = StageTimings::default();
    let mut total_ms = Vec::with_capacity(n.min(100_000) as usize);
    for _ in 0..n {
        let stats = core.simulate_next_turn_with_logging(false).stats;
        stages.add(&stats);
        total_ms.push(stats.total_ms);
    }
    core.log
        .log(core.control().turn, format!("HTTP /runN n={n}"));
    total_ms.sort_by(f64::total_cmp);
    let sample_count = total_ms.len();
    let percentile = |fraction: f64| {
        let index = ((sample_count.saturating_sub(1) as f64) * fraction).round() as usize;
        total_ms[index]
    };
    let divisor = sample_count as f64;
    json!({
        "simulation": session_status_json(core.control()),
        "turns": n,
        "perf": {
            "begin_ms": begin_ms,
            "samples": sample_count,
            "total_ms": {
                "mean": total_ms.iter().sum::<f64>() / divisor,
                "min": total_ms[0],
                "p50": percentile(0.50),
                "p95": percentile(0.95),
                "max": total_ms[sample_count - 1],
            },
            "stage_mean_ms": stages.means(divisor),
        },
    })
}
