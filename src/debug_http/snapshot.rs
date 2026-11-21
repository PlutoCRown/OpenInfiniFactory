use bevy::prelude::*;
use serde_json::{Value, json};

use crate::game::blocks::BlockKind;
use crate::game::simulation::stats::SimulationStepStats;
use crate::game::state::{
    BuilderMode, GameMode, PlacementState, SimulationState, SolutionState, WorldEntryMode,
};
use crate::game::systems::perf::{PerfScope, PerfStats};
use crate::game::ui::UiNavigation;
use crate::game::world::direction::Facing;
use crate::game::world::grid::{TargetHit, WorldBlocks};
use crate::shared::save::{SaveKind, SaveState};
use oif_sim::SimulationControl;
use oif_sim::blocks::{
    MaterialBlockId, PaintMaterialId, StampMaterialId, material_catalog, paint_catalog,
    scene_catalog, stamp_catalog,
};
use oif_sim::world::grid::{
    BlockSettings, ConverterMode, GeneratorMode, GoalSettings, SignDisplay,
};

pub fn block_json(world: &oif_sim::WorldBlocks, pos: IVec3) -> Value {
    block_json_with_structure(world, None, pos)
}

/// 方块调试信息；可选附带结构摘要
pub fn block_json_with_structure(
    world: &oif_sim::WorldBlocks,
    structures: Option<&oif_sim::simulation::structure_state::StructureState>,
    pos: IVec3,
) -> Value {
    let material_block = world.blocks().get(&pos).copied();
    let system_block = world.system_blocks().get(&pos).copied();

    let Some(block) = material_block.or(system_block) else {
        return Value::Null;
    };

    let layer = if material_block.is_some() {
        block_layer(block.kind)
    } else {
        "system"
    };
    let id = block.id;

    let paints: Vec<Value> = world
        .material_paints()
        .iter()
        .filter(|(face, _)| face.block == id)
        .map(|(face, paint)| {
            json!({
                "normal": pos_json(face.normal),
                "paint": paint_string_id(*paint),
            })
        })
        .collect();

    let attached_stamps: Vec<Value> = world
        .material_stamps()
        .iter()
        .filter(|(face, _)| face.block == id)
        .map(|(face, stamp)| {
            json!({
                "pos": pos_json(pos + face.normal),
                "stamp": stamp_string_id(*stamp),
                "parent_face_normal": pos_json(face.normal),
            })
        })
        .collect();

    let attachment = world.factory_attachments().get(&id).map(|att| {
        let parent_pos = world
            .blocks()
            .iter()
            .find(|(_, b)| b.id == att.parent)
            .map(|(p, _)| pos_json(*p));
        json!({
            "parent_id": att.parent.0,
            "parent_pos": parent_pos,
            "parent_face_normal": pos_json(att.parent_face_normal),
        })
    });

    let welds: Vec<Value> = world
        .material_welds()
        .iter()
        .filter_map(|weld| {
            let other = weld.other(id)?;
            let other_pos = world
                .blocks()
                .iter()
                .find(|(_, b)| b.id == other)
                .map(|(p, _)| pos_json(*p));
            Some(json!({
                "other_id": other.0,
                "other_pos": other_pos,
            }))
        })
        .collect();

    let wire_panels: Vec<Value> = world
        .wire_face_panels()
        .iter()
        .filter(|face| face.block == id)
        .map(|face| json!({ "normal": pos_json(face.normal) }))
        .collect();

    let settings = world
        .block_settings()
        .get(&pos)
        .map(block_settings_json)
        .unwrap_or(Value::Null);

    let acceptor_id = world.acceptor_id_at(pos).map(|id| id.0);
    let acceptor_count = acceptor_id.and_then(|aid| {
        structures.and_then(|state| {
            state
                .acceptor_structures()
                .iter()
                .find(|a| a.id.0 == aid)
                .map(|a| a.count)
        })
    });

    let structure_summary = structures.and_then(|state| {
        let id = state.id_at(pos)?;
        let structure = state.get(id)?;
        Some(json!({
            "id": id.0,
            "kind": format!("{:?}", structure.kind),
            "anchored": structure.is_anchored(),
            "size": structure.positions.len(),
        }))
    });

    json!({
        "layer": layer,
        "kind": format!("{:?}", block.kind),
        "kind_detail": kind_detail(block.kind),
        "facing": format!("{:?}", block.facing),
        "yaw": block.facing.yaw(),
        "id": id.0,
        "directional": block.kind.is_directional(),
        "paints": paints,
        "attached_stamps": attached_stamps,
        "attachment": attachment,
        "welds": welds,
        "wire_panels": wire_panels,
        "settings": settings,
        "acceptor_id": acceptor_id,
        "acceptor_count": acceptor_count,
        "structure": structure_summary,
        "system_overlap": material_block.is_some().then(|| system_block.map(|sys| json!({
            "kind": format!("{:?}", sys.kind),
            "facing": format!("{:?}", sys.facing),
            "id": sys.id.0,
        }))).flatten(),
    })
}

/// 结构完整调试信息（成员方块 + 可移动性）
pub fn structure_json(
    world: &oif_sim::WorldBlocks,
    structures: &oif_sim::simulation::structure_state::StructureState,
    id: oif_sim::simulation::structure_state::StructureId,
) -> Option<Value> {
    let structure = structures.get(id)?;
    let mut blocks: Vec<Value> = structure
        .positions
        .iter()
        .map(|pos| {
            let block = world
                .blocks()
                .get(pos)
                .or_else(|| world.system_blocks().get(pos));
            json!({
                "pos": pos_json(*pos),
                "kind": block.map(|b| format!("{:?}", b.kind)),
                "id": block.map(|b| b.id.0),
                "facing": block.map(|b| format!("{:?}", b.facing)),
            })
        })
        .collect();
    blocks.sort_by_key(|value| {
        let pos = value.get("pos").cloned().unwrap_or(Value::Null);
        (
            pos.get("x").and_then(|v| v.as_i64()).unwrap_or(0),
            pos.get("y").and_then(|v| v.as_i64()).unwrap_or(0),
            pos.get("z").and_then(|v| v.as_i64()).unwrap_or(0),
        )
    });
    Some(json!({
        "id": id.0,
        "kind": format!("{:?}", structure.kind),
        "anchored": structure.is_anchored(),
        "size": structure.positions.len(),
        "blocks": blocks,
        "head_of": structure
            .head_of
            .iter()
            .map(|(body, head)| json!({ "body": body.0, "head": head }))
            .collect::<Vec<_>>(),
        "deform_groups": structure
            .deform_groups
            .iter()
            .map(|group| {
                json!({
                    "actions": group
                        .actions
                        .iter()
                        .map(|(id, forward)| json!({ "body": id.0, "forward": forward }))
                        .collect::<Vec<_>>(),
                    "nodes": group.nodes.as_ref(),
                })
            })
            .collect::<Vec<_>>(),
    }))
}

/// 按坐标 / 方块 ID / 结构 ID 解析结构查询
pub fn resolve_structure_query(
    world: &oif_sim::WorldBlocks,
    structures: &mut oif_sim::simulation::structure_state::StructureState,
    x: Option<i32>,
    y: Option<i32>,
    z: Option<i32>,
    block_id: Option<u64>,
    structure_id: Option<u64>,
) -> Result<Value, String> {
    if structures.is_empty() && !world.blocks().is_empty() {
        structures.rebuild_factory_for_debug(world);
    }

    let id = if let Some(structure_id) = structure_id {
        oif_sim::simulation::structure_state::StructureId(structure_id)
    } else if let Some(block_id) = block_id {
        let pos = world
            .blocks()
            .iter()
            .chain(world.system_blocks().iter())
            .find(|(_, block)| block.id.0 == block_id)
            .map(|(pos, _)| *pos)
            .ok_or_else(|| format!("no block with id={block_id}"))?;
        structures.id_at(pos).ok_or_else(|| {
            format!(
                "block id={block_id} at ({}, {}, {}) has no structure",
                pos.x, pos.y, pos.z
            )
        })?
    } else if let (Some(x), Some(y), Some(z)) = (x, y, z) {
        let pos = IVec3::new(x, y, z);
        structures
            .id_at(pos)
            .ok_or_else(|| format!("no structure at ({x}, {y}, {z})"))?
    } else {
        return Err("getStructure requires ?id= or ?blockId= or ?x=&y=&z=".into());
    };

    structure_json(world, structures, id).ok_or_else(|| format!("structure id={} not found", id.0))
}

/// 按方块 ID 查找坐标
pub fn find_block_pos(world: &oif_sim::WorldBlocks, block_id: u64) -> Option<IVec3> {
    world
        .blocks()
        .iter()
        .chain(world.system_blocks().iter())
        .find(|(_, block)| block.id.0 == block_id)
        .map(|(pos, _)| *pos)
}

/// 解析坐标或方块 ID 为格子位置
pub fn resolve_pos_query(
    world: &oif_sim::WorldBlocks,
    x: Option<i32>,
    y: Option<i32>,
    z: Option<i32>,
    block_id: Option<u64>,
) -> Result<IVec3, String> {
    if let Some(block_id) = block_id {
        return find_block_pos(world, block_id)
            .ok_or_else(|| format!("no block with id={block_id}"));
    }
    if let (Some(x), Some(y), Some(z)) = (x, y, z) {
        return Ok(IVec3::new(x, y, z));
    }
    Err("requires ?x=&y=&z= or ?id=".into())
}

/// 按方块种类、范围或距离查询世界中的方块实例
pub fn blocks_json(
    world: &WorldBlocks,
    structures: &oif_sim::simulation::structure_state::StructureState,
    query: super::protocol::BlocksQuery,
) -> String {
    match filtered_blocks(world, structures, query) {
        Ok(blocks) => super::protocol::json_ok(blocks),
        Err(error) => super::protocol::json_error(&error),
    }
}

/// 校验方块种类和范围，并生成符合条件的实例列表。
fn filtered_blocks(
    world: &WorldBlocks,
    structures: &oif_sim::simulation::structure_state::StructureState,
    query: super::protocol::BlocksQuery,
) -> Result<Value, String> {
    let super::protocol::BlocksQuery {
        kind,
        x,
        y,
        z,
        x1,
        y1,
        z1,
        radius,
        limit,
    } = query;
    let kind = kind
        .map(|name| {
            super::world_ops::parse_block_kind_exact(&name)
                .ok_or_else(|| format!("unknown block kind `{name}`"))
        })
        .transpose()?;
    let structures = Some(structures);
    let center = match (x, y, z) {
        (Some(x), Some(y), Some(z)) => Some(IVec3::new(x, y, z)),
        (None, None, None) => None,
        _ => return Err("blocks query requires x, y and z together".into()),
    };
    let range = match (center, x1, y1, z1) {
        (Some(start), Some(x1), Some(y1), Some(z1)) => {
            let end = IVec3::new(x1, y1, z1);
            Some((start.min(end), start.max(end)))
        }
        (Some(_), None, None, None) | (None, None, None, None) => None,
        _ => return Err("blocks range requires x1, y1 and z1 together with x, y and z".into()),
    };
    let radius_squared = match radius {
        Some(value) if value < 0 => return Err("blocks radius cannot be negative".into()),
        Some(value) => Some(i64::from(value) * i64::from(value)),
        None => None,
    };
    if radius_squared.is_some() && center.is_none() {
        return Err("blocks radius requires x, y and z".into());
    }
    let limit = limit.clamp(1, 1000);

    let mut matches = world
        .blocks()
        .iter()
        .chain(world.system_blocks().iter())
        .filter_map(|(pos, block)| {
            if kind.is_some_and(|wanted| wanted != block.kind) {
                return None;
            }
            if let Some((min, max)) = range
                && ((*pos).x < min.x
                    || (*pos).y < min.y
                    || (*pos).z < min.z
                    || (*pos).x > max.x
                    || (*pos).y > max.y
                    || (*pos).z > max.z)
            {
                return None;
            }
            let distance_squared = center.map(|origin| {
                let delta = *pos - origin;
                i64::from(delta.x) * i64::from(delta.x)
                    + i64::from(delta.y) * i64::from(delta.y)
                    + i64::from(delta.z) * i64::from(delta.z)
            });
            if radius_squared.is_some_and(|max_distance| {
                distance_squared.map_or(true, |distance| distance > max_distance)
            }) {
                return None;
            }
            Some((*pos, distance_squared, block.id.0))
        })
        .collect::<Vec<_>>();

    matches.sort_by_key(|(pos, distance_squared, id)| {
        (
            distance_squared.unwrap_or(i64::MAX),
            pos.x,
            pos.y,
            pos.z,
            *id,
        )
    });
    let matched = matches.len();
    let blocks = matches
        .into_iter()
        .take(limit)
        .map(|(pos, distance_squared, _)| {
            let mut block = block_json_with_structure(world, structures, pos);
            if let Some(object) = block.as_object_mut() {
                object.insert("pos".into(), pos_json(pos));
                if let Some(distance_squared) = distance_squared {
                    object.insert("distance".into(), json!((distance_squared as f64).sqrt()));
                }
            }
            block
        })
        .collect::<Vec<_>>();

    Ok(json!({
        "kind": kind.map(|value| format!("{value:?}")),
        "center": center.map(pos_json),
        "radius": radius,
        "range": range.map(|(min, max)| json!({ "min": pos_json(min), "max": pos_json(max) })),
        "matched": matched,
        "limit": limit,
        "truncated": matched > limit,
        "blocks": blocks,
    }))
}

/// 电力网络调试 JSON
pub fn power_query_json(
    cache: &mut oif_sim::simulation::signals::SignalNetworkCache,
    world: &oif_sim::WorldBlocks,
    pos: IVec3,
) -> Value {
    match cache.query_power_at(world, pos) {
        Some(query) => json!({
            "pos": pos_json(pos),
            "component_id": query.component.0,
            "powered": query.powered,
            "wires": query.wires.iter().map(|p| pos_json(*p)).collect::<Vec<_>>(),
            "devices": query.devices.iter().map(|p| pos_json(*p)).collect::<Vec<_>>(),
        }),
        None => json!({
            "pos": pos_json(pos),
            "component_id": null,
            "powered": false,
            "wires": [],
            "devices": [],
        }),
    }
}

/// 验收结构列表；有 StructureState 用其 count，否则从世界列出且 count=0
pub fn acceptors_json(
    world: &oif_sim::WorldBlocks,
    structures: &oif_sim::simulation::structure_state::StructureState,
) -> Value {
    let list: Vec<Value> = if !structures.acceptor_structures().is_empty() {
        let mut items: Vec<_> = structures.acceptor_structures().iter().collect();
        items.sort_by_key(|a| a.id.0);
        items
            .into_iter()
            .map(|a| {
                let mut positions: Vec<_> = a.positions.iter().copied().collect();
                positions.sort_by_key(|p| (p.x, p.y, p.z));
                json!({
                    "id": a.id.0,
                    "positions": positions.iter().map(|p| pos_json(*p)).collect::<Vec<_>>(),
                    "count": a.count,
                })
            })
            .collect()
    } else {
        world
            .stored_acceptor_structures()
            .iter()
            .map(|a| {
                json!({
                    "id": a.id.0,
                    "positions": a.positions.iter().map(|p| pos_json(*p)).collect::<Vec<_>>(),
                    "count": 0,
                })
            })
            .collect()
    };
    json!(list)
}

/// 玩家条目：相机位置 + 准星目标
pub fn player_entry_json(position: Vec3, look_target: Value) -> Value {
    json!({
        "position": {
            "x": position.x,
            "y": position.y,
            "z": position.z,
        },
        "look_target": look_target,
    })
}

/// 单回合模拟耗时采样 JSON
pub fn sim_turn_stats_json(stats: &oif_sim::simulation::stats::SimulationStepStats) -> Value {
    if !stats.has_sample {
        return Value::Null;
    }
    json!({
        "total_ms": stats.total_ms,
        "prep_ms": stats.prep_ms,
        "gravity_ms": stats.gravity_ms,
        "deform_prepare_ms": stats.deform_prepare_ms,
        "signal_ms": stats.signal_ms,
        "marker_before_move_ms": stats.marker_before_move_ms,
        "movement_mark_ms": stats.movement_mark_ms,
        "movement_execute_ms": stats.movement_execute_ms,
        "marker_after_move_ms": stats.marker_after_move_ms,
        "behavior_ms": stats.behavior_ms,
        "signal_refresh_ms": stats.signal_refresh_ms,
        "render_rebuild_ms": stats.render_rebuild_ms,
        "render_anim_ms": stats.render_anim_ms,
        "render_teleport_ms": stats.render_teleport_ms,
        "render_collect_ms": stats.render_collect_ms,
        "render_refresh_ms": stats.render_refresh_ms,
        "render_scene_ms": stats.render_scene_ms,
        "render_fill_ms": stats.render_fill_ms,
        "render_fx_ms": stats.render_fx_ms,
    })
}

/// 无头 /perf：load_ms + 最近回合，无帧计时
pub fn headless_perf_json(
    load_ms: Option<f64>,
    stats: &oif_sim::simulation::stats::SimulationStepStats,
) -> Value {
    json!({
        "load_ms": load_ms,
        "sim_turn": sim_turn_stats_json(stats),
        "frame": null,
    })
}

fn kind_detail(kind: BlockKind) -> Value {
    match kind {
        BlockKind::Material(id) => json!({
            "type": "material",
            "string_id": material_string_id(id),
        }),
        BlockKind::Stamp(id) => json!({
            "type": "stamp",
            "string_id": stamp_string_id(id),
        }),
        BlockKind::Scene(id) => json!({
            "type": "scene",
            "string_id": scene_catalog().string_id(id).unwrap_or("?"),
        }),
        _ => json!({ "type": "block" }),
    }
}

fn material_string_id(id: MaterialBlockId) -> String {
    material_catalog().string_id(id).unwrap_or("?").to_string()
}

fn stamp_string_id(id: StampMaterialId) -> String {
    stamp_catalog().string_id(id).unwrap_or("?").to_string()
}

fn paint_string_id(id: PaintMaterialId) -> String {
    paint_catalog().string_id(id).unwrap_or("?").to_string()
}

fn block_settings_json(settings: &BlockSettings) -> Value {
    match settings {
        BlockSettings::Generator(s) => json!({
            "type": "generator",
            "mode": match s.mode {
                GeneratorMode::Period { period, offset } => json!({
                    "kind": "period",
                    "period": period,
                    "offset": offset,
                }),
                GeneratorMode::Link { anchor } => json!({
                    "kind": "link",
                    "anchor": anchor.map(pos_json),
                }),
            },
            "material": material_string_id(s.material),
            "facing": format!("{:?}", s.facing),
            "yaw": s.facing.yaw(),
        }),
        BlockSettings::Goal(s) => goal_settings_json(s),
        BlockSettings::Stamper(s) => json!({
            "type": "stamper",
            "stamp": stamp_string_id(s.stamp),
        }),
        BlockSettings::Roller(s) => json!({
            "type": "roller",
            "paint": paint_string_id(s.paint),
        }),
        BlockSettings::Converter(s) => json!({
            "type": "converter",
            "mode": match s.mode {
                ConverterMode::AnyInput => "any_input",
                ConverterMode::SpecificInput => "specific_input",
            },
            "input": material_string_id(s.input),
            "output": material_string_id(s.output),
        }),
        BlockSettings::Teleport(s) => json!({
            "type": "teleport",
            "name": s.name,
            "pair": s.pair.map(pos_json),
        }),
        BlockSettings::Sign(s) => json!({
            "type": "sign",
            "text": s.text,
            "display": match s.display {
                Some(SignDisplay::Material(id)) => json!({
                    "kind": "material",
                    "id": material_string_id(id),
                }),
                Some(SignDisplay::Stamp(id)) => json!({
                    "kind": "stamp",
                    "id": stamp_string_id(id),
                }),
                None => Value::Null,
            },
        }),
    }
}

fn goal_settings_json(s: &GoalSettings) -> Value {
    json!({
        "type": "goal",
        "material": material_string_id(s.material),
        "facing": format!("{:?}", s.facing),
        "yaw": s.facing.yaw(),
        "stamps": s.stamps.map(|slot| slot.map(stamp_string_id)),
        "paints": s.paints.map(|slot| slot.map(paint_string_id)),
    })
}

pub fn block_layer(kind: BlockKind) -> &'static str {
    if kind.is_scene() {
        "scene"
    } else if kind.is_factory() {
        "factory"
    } else if kind.is_material() {
        "material"
    } else if kind.is_system_layer() && kind.is_system_block() {
        "system"
    } else {
        "virtual"
    }
}

pub fn pos_json(pos: IVec3) -> Value {
    json!({ "x": pos.x, "y": pos.y, "z": pos.z })
}

pub fn target_hit_json(world: &WorldBlocks, hit: &TargetHit) -> Value {
    json!({
        "pos": pos_json(hit.pos),
        "normal": pos_json(hit.normal),
        "block": block_json(world, hit.pos),
        "place_at": pos_json(hit.pos + hit.normal),
    })
}

pub fn cursor_target_json(placement: &PlacementState, world: &WorldBlocks) -> Value {
    match placement.target.as_ref() {
        Some(hit) => target_hit_json(world, hit),
        None => Value::Null,
    }
}

/// 模拟阶段：未开局 / 连续跑且无动画 / 回合间（含动画或停在回合边界）
pub fn sim_phase_label(simulation: &SimulationState, animating: bool) -> &'static str {
    if !simulation.is_active() {
        "idle"
    } else if animating {
        "between_turns"
    } else if simulation.running {
        "running"
    } else {
        "between_turns"
    }
}

pub fn simulation_status_json(
    simulation: &SimulationState,
    builder_mode: BuilderMode,
    animating: bool,
) -> Value {
    json!({
        "builder_mode": match builder_mode {
            BuilderMode::Edit => "Edit",
            BuilderMode::Play => "Play",
        },
        "active": simulation.is_active(),
        "running": simulation.running,
        "step_requested": simulation.step_requested,
        "turn": simulation.turn,
        "speed": simulation.speed,
        "sim_phase": sim_phase_label(simulation, animating),
        "accumulator": simulation.accumulator,
    })
}

pub fn save_status_json(save_state: &SaveState, solution_state: &SolutionState) -> Value {
    let Some(slot) = save_state.current.as_ref() else {
        return Value::Null;
    };
    let kind = save_state.current_kind.unwrap_or_else(|| slot.kind());
    json!({
        "path": slot.storage_path(),
        "kind": match kind {
            SaveKind::Puzzle => "puzzle",
            SaveKind::Free => "free",
            SaveKind::Solution => "solution",
        },
        "entry": match solution_state.entry {
            WorldEntryMode::EditPuzzle => "edit_puzzle",
            WorldEntryMode::PlaySolution => "play_solution",
            WorldEntryMode::Free => "free",
        },
        "puzzle_id": solution_state.puzzle_id,
        "dirty": solution_state.has_unsaved_changes(),
        "exit_requires_save": solution_state.has_unsaved_changes(),
    })
}

/// 嵌入式客户端完整 /status（主菜单与 Playing 均可）
pub fn embedded_status_json(
    mode: GameMode,
    builder_mode: BuilderMode,
    ui_navigation: &UiNavigation,
    simulation: &SimulationState,
    save_state: &SaveState,
    solution_state: &SolutionState,
    render_ready: bool,
    animating: bool,
    cursor: Value,
) -> Value {
    let in_world = mode == GameMode::Playing;
    json!({
        "ok": true,
        "mode": "embedded",
        "in_world": in_world,
        "game_mode": match mode {
            GameMode::StartMenu => "start_menu",
            GameMode::Playing => "playing",
        },
        "builder_mode": match builder_mode {
            BuilderMode::Edit => "Edit",
            BuilderMode::Play => "Play",
        },
        "world_entry": match solution_state.entry {
            WorldEntryMode::EditPuzzle => "edit_puzzle",
            WorldEntryMode::PlaySolution => "play_solution",
            WorldEntryMode::Free => "free",
        },
        "paused": ui_navigation.is_paused(),
        "inventory_open": ui_navigation.is_inventory_open(),
        "active_play": ui_navigation.active_play(),
        "ui_blocks_gameplay": ui_navigation.blocks_gameplay(),
        "render_ready": render_ready,
        "save": save_status_json(save_state, solution_state),
        "simulation": simulation_status_json(simulation, builder_mode, animating),
        "cursor": cursor,
    })
}

/// 无头会话 /status
pub fn headless_status_json(
    control: &SimulationControl,
    current_save: Option<&str>,
    dirty: bool,
) -> Value {
    let phase = if !control.is_active() {
        "idle"
    } else if control.running {
        "running"
    } else {
        "between_turns"
    };
    json!({
        "ok": true,
        "mode": "headless",
        "in_world": true,
        "game_mode": "headless",
        "builder_mode": null,
        "world_entry": null,
        "paused": false,
        "inventory_open": false,
        "active_play": true,
        "ui_blocks_gameplay": false,
        "render_ready": true,
        "save": current_save.map(|name| json!({
            "name": name,
            "kind": null,
            "path": name,
            "dirty": dirty,
            "exit_requires_save": dirty,
        })),
        "simulation": {
            "mode": "headless",
            "active": control.is_active(),
            "running": control.running,
            "step_requested": control.step_requested,
            "turn": control.turn,
            "speed": control.speed,
            "sim_phase": phase,
        },
        "cursor": null,
    })
}

pub fn session_status_json(control: &SimulationControl) -> Value {
    let phase = if !control.is_active() {
        "idle"
    } else if control.running {
        "running"
    } else {
        "between_turns"
    };
    json!({
        "mode": "headless",
        "active": control.is_active(),
        "running": control.running,
        "step_requested": control.step_requested,
        "turn": control.turn,
        "speed": control.speed,
        "sim_phase": phase,
    })
}

pub fn perf_stats_json(
    fps: f64,
    perf: &PerfStats,
    sim_stats: &SimulationStepStats,
    builder_mode: BuilderMode,
    simulation: &SimulationState,
    block_count: usize,
    entity_count: usize,
    player: Option<Vec3>,
    window: Option<&Window>,
) -> Value {
    let render_remainder_ms = (perf.render_other_ms() - perf.render_gap_ms()).max(0.0);
    let scopes: Vec<Value> = PerfScope::ORDER
        .iter()
        .map(|scope| {
            let ms = perf.scope_ms(*scope);
            json!({
                "name": scope.label(),
                "ms": ms,
                "us": ms * 1000.0,
            })
        })
        .collect();
    json!({
        "load_ms": null,
        "sim_turn": sim_turn_stats_json(sim_stats),
        "frame": {
            "fps": fps,
            "frame_ms": perf.frame_ms(),
            "main_ms": perf.main_ms(),
            "main_other_us": perf.main_other_ms() * 1000.0,
            "render_ms": perf.render_other_ms(),
            "render_gap_ms": perf.render_gap_ms(),
            "render_remainder_ms": render_remainder_ms,
            "scopes": scopes,
            "blocks": block_count,
            "entities": entity_count,
            "builder_mode": match builder_mode {
                BuilderMode::Edit => "Edit",
                BuilderMode::Play => "Play",
            },
            "simulation_active": simulation.is_active(),
            "window": window.map(|window| json!({
                "focused": window.focused,
                "present_mode": format!("{:?}", window.present_mode),
                "window_level": format!("{:?}", window.window_level),
                "desired_maximum_frame_latency": window.desired_maximum_frame_latency.map(|latency| latency.get()),
                "physical_width": window.physical_width(),
                "physical_height": window.physical_height(),
                "scale_factor": window.scale_factor(),
            })),
            "player": player.map(|pos| json!({
                "x": pos.x,
                "y": pos.y,
                "z": pos.z,
            })),
        },
    })
}

pub fn facing_label(facing: Facing) -> &'static str {
    match facing {
        Facing::North => "N",
        Facing::East => "E",
        Facing::South => "S",
        Facing::West => "W",
    }
}

pub fn target_status_line(placement: &PlacementState, world: &WorldBlocks) -> String {
    let Some(hit) = placement.target.as_ref() else {
        return "Target: —".into();
    };
    let place_at = hit.pos + hit.normal;
    let block_label = world
        .blocks()
        .get(&hit.pos)
        .map(|block| format!("{:?}", block.kind))
        .or_else(|| {
            world
                .system_blocks()
                .get(&hit.pos)
                .map(|block| format!("{:?}", block.kind))
        })
        .unwrap_or_else(|| "Scene".into());
    let facing = world
        .blocks()
        .get(&hit.pos)
        .or_else(|| world.system_blocks().get(&hit.pos))
        .map(|block| facing_label(block.facing))
        .unwrap_or("-");
    format!(
        "Target: ({}, {}, {}) {} [{facing}]   Place: ({}, {}, {})",
        hit.pos.x, hit.pos.y, hit.pos.z, block_label, place_at.x, place_at.y, place_at.z
    )
}
