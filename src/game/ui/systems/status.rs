use std::fmt::{Display as FormatDisplay, Write};

use bevy::prelude::*;

use crate::game::state::{BuilderMode, PlacementState, SimulationState};
use crate::game::systems::gameplay::AimFocus;
use crate::game::ui::types::{InventoryItem, InventoryItems, StatusText};
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::shared::config::{ActionKeyName, GameConfig};
use crate::shared::i18n::I18n;
use crate::shared::save::{SaveKind, SaveState};
use crate::shared::touch_profile::TouchProfile;

/// 游戏状态栏缓存：世界/手持很少变，瞄准行跟 AimFocus 变
#[derive(Default)]
pub struct GameplayStatusCache {
    /// 只记录文案使用的字段，不让动画累计时间触发重排
    held: Option<InventoryItem>,
    simulation_key: Option<(bool, bool, bool, u64, BuilderMode)>,
    block_counts: Option<(usize, usize, usize)>,
    world_line: String,
    blocks_line: String,
    held_line: String,
    aim_line: String,
    structure_line: String,
    place_line: String,
    composed: String,
    numbers: [String; 3],
    /// 模拟 overlay 嵌套模板缓冲
    overlay_controls: String,
    overlay_out: String,
}

/// 只更新显示内容发生变化的状态栏和模拟提示。
pub fn update_status_ui(
    locale: Res<I18n>,
    placement: Res<PlacementState>,
    world: Res<WorldBlocks>,
    aim: Res<AimFocus>,
    inventory: Res<InventoryItems>,
    builder_mode: Res<BuilderMode>,
    simulation: Res<SimulationState>,
    save_state: Res<SaveState>,
    config: Res<GameConfig>,
    touch: Res<TouchProfile>,
    mut cache: Local<GameplayStatusCache>,
    mut texts: Query<(&StatusText, &mut Text)>,
    added_texts: Query<(), Added<StatusText>>,
) {
    let cache = &mut *cache;
    let force = locale.is_changed() || !added_texts.is_empty();
    let simulation_key = (
        simulation.is_active(),
        simulation.running,
        simulation.speed > 1.0,
        simulation.turn,
        *builder_mode,
    );
    let simulation_dirty = cache.simulation_key.replace(simulation_key) != Some(simulation_key)
        || force
        || config.is_changed()
        || touch.is_changed();
    let mut gameplay_dirty = false;
    if !touch.enabled {
        let held = inventory.hotbar[placement.selected];
        let world_dirty = save_state.is_changed() || force;
        let held_dirty = std::mem::replace(&mut cache.held, held) != held || force;
        let aim_dirty = force || aim.is_changed() || cache.block_counts.is_none();
        let counts = world.block_counts();
        let blocks_dirty = cache.block_counts.replace(counts) != Some(counts) || force;
        gameplay_dirty = world_dirty || held_dirty || aim_dirty || blocks_dirty;
        if world_dirty {
            write_world_status_line(&mut cache.world_line, &locale, &save_state);
        }
        if held_dirty {
            let item = locale.t(held.map_or("empty", InventoryItem::name_key));
            locale.fmt_into(
                &mut cache.held_line,
                "status.gameplay.held",
                &[("item", item)],
            );
        }
        if aim_dirty {
            refresh_gameplay_target(cache, &locale, &aim);
        }
        if blocks_dirty {
            let [scene, factory, material] = numbers(&mut cache.numbers, counts.into());
            locale.fmt_into(
                &mut cache.blocks_line,
                "status.gameplay.blocks",
                &[
                    ("scene", scene),
                    ("factory", factory),
                    ("material", material),
                ],
            );
        }
        if gameplay_dirty {
            compose_gameplay_status(cache, &aim);
        }
    }
    if !gameplay_dirty && !simulation_dirty {
        return;
    }
    if simulation_dirty {
        if *builder_mode == BuilderMode::Play {
            write_simulation_overlay(cache, &locale, &simulation, &config, touch.enabled);
        } else {
            cache.overlay_out.clear();
        }
    }
    for (status, mut text) in &mut texts {
        let next = match status {
            StatusText::Gameplay if gameplay_dirty => &cache.composed,
            StatusText::SimulationOverlay if simulation_dirty => &cache.overlay_out,
            _ => continue,
        };
        if text.0 != *next {
            text.0.clone_from(next);
        }
    }
}

/// 根据当前准星和语言直接生成瞄准、结构及放置位置文案。
fn refresh_gameplay_target(cache: &mut GameplayStatusCache, locale: &I18n, aim: &AimFocus) {
    let Some(hit) = aim.hit else {
        locale
            .t("status.gameplay.aim_none")
            .clone_into(&mut cache.aim_line);
        cache.structure_line.clear();
        cache.place_line.clear();
        return;
    };
    let (block, facing) = aim.block.map_or(("status.gameplay.scene", "-"), |block| {
        (block.kind.name_key(), facing_label(block.facing))
    });
    let [x, y, z] = numbers(&mut cache.numbers, hit.pos.to_array());
    locale.fmt_into(
        &mut cache.aim_line,
        "status.gameplay.aim",
        &[
            ("x", x),
            ("y", y),
            ("z", z),
            ("block", locale.t(block)),
            ("facing", facing),
        ],
    );
    if let Some(block) = aim.block
        && !block.id.is_none()
    {
        let _ = write!(cache.aim_line, " #{}", block.id.0);
    }
    if let Some(id) = aim.structure_id {
        let id = number(&mut cache.numbers[0], id.0);
        locale.fmt_into(
            &mut cache.structure_line,
            "status.gameplay.structure",
            &[("id", id)],
        );
    } else {
        locale
            .t("status.gameplay.structure_none")
            .clone_into(&mut cache.structure_line);
    }
    let [x, y, z] = numbers(
        &mut cache.numbers,
        aim.place_at.unwrap_or(hit.pos).to_array(),
    );
    locale.fmt_into(
        &mut cache.place_line,
        "status.gameplay.place",
        &[("x", x), ("y", y), ("z", z)],
    );
}

/// 固定四行基础信息，按需追加结构、形变和放置坐标。
fn compose_gameplay_status(cache: &mut GameplayStatusCache, aim: &AimFocus) {
    cache.composed.clone_from(&cache.world_line);
    for line in [
        &cache.blocks_line,
        &cache.held_line,
        &cache.aim_line,
        &cache.structure_line,
        aim.deform_summary.as_deref().unwrap_or_default(),
        &cache.place_line,
    ] {
        if !line.is_empty() {
            cache.composed.push('\n');
            cache.composed.push_str(line);
        }
    }
}

/// 一次生成本帧共用的模拟状态和按键提示。
fn write_simulation_overlay(
    cache: &mut GameplayStatusCache,
    locale: &I18n,
    simulation: &SimulationState,
    config: &GameConfig,
    touch: bool,
) {
    use ActionKeyName::*;
    let (state_key, controls_key) = if !simulation.is_active() {
        ("simulation_state.ready", "simulation_controls.ready")
    } else if simulation.running && simulation.speed > 1.0 {
        ("simulation_state.fast", "simulation_controls.fast")
    } else if simulation.running {
        ("simulation_state.playing", "simulation_controls.playing")
    } else {
        ("simulation_state.paused", "simulation_controls.paused")
    };
    let turns = number(&mut cache.numbers[0], simulation.turn);
    // 触控操作由屏幕按键表示，状态栏只保留模拟状态和回合数。
    if touch {
        locale.fmt_into(
            &mut cache.overlay_out,
            "status.simulation_overlay_touch",
            &[("state", locale.t(state_key)), ("turns", turns)],
        );
        return;
    }
    locale.fmt_into(
        &mut cache.overlay_controls,
        controls_key,
        &[
            ("start", config.input(Simulate).name()),
            ("fast", config.input(SimulationFast).name()),
            ("step", config.input(SimulationStep).name()),
            ("rollback", config.input(SimulationRollback).name()),
        ],
    );
    locale.fmt_into(
        &mut cache.overlay_out,
        "status.simulation_overlay",
        &[
            ("state", locale.t(state_key)),
            ("turns", turns),
            ("controls", &cache.overlay_controls),
        ],
    );
}

/// 按存档类型生成当前世界名。
fn write_world_status_line(out: &mut String, locale: &I18n, save_state: &SaveState) {
    let Some(slot) = save_state.current.as_ref() else {
        locale.t("status.gameplay.no_world").clone_into(out);
        return;
    };
    let kind = save_state.current_kind.unwrap_or_else(|| slot.kind());
    let kind_label = locale.t(match kind {
        SaveKind::Puzzle => "save.kind.puzzle",
        SaveKind::Free => "save.kind.free",
        SaveKind::Solution => "save.kind.solution",
    });
    let name = slot.display_name();
    locale.fmt_into(
        out,
        "status.gameplay.world",
        &[("name", name.as_str()), ("kind", kind_label)],
    );
}

/// 生成面向方向的单字母缩写。
fn facing_label(facing: Facing) -> &'static str {
    match facing {
        Facing::North => "N",
        Facing::East => "E",
        Facing::South => "S",
        Facing::West => "W",
    }
}

/// 重用现有缓冲区写入坐标、轮次或计数。
fn number(buf: &mut String, value: impl FormatDisplay) -> &str {
    buf.clear();
    let _ = write!(buf, "{value}");
    buf
}

/// 坐标和三层方块计数共用三个临时缓冲区。
fn numbers<T: FormatDisplay>(buffers: &mut [String; 3], values: [T; 3]) -> [&str; 3] {
    let [a, b, c] = buffers;
    let [x, y, z] = values;
    [number(a, x), number(b, y), number(c, z)]
}
