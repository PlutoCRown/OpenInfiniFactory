use std::fmt::Write;

use bevy::prelude::*;

use crate::game::state::{BuilderMode, PlacementState, SimulationState};
use crate::game::systems::gameplay::AimFocus;
use crate::game::ui::types::{InventoryItem, InventoryItems, StatusText, StatusTextKind};
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::shared::config::{ActionKeyName, GameConfig};
use crate::shared::i18n::{I18n, subst_template};
use crate::shared::save::{SaveKind, SaveState};

/// 游戏状态栏缓存：世界/手持很少变，瞄准行跟 AimFocus 变
#[derive(Default)]
pub struct GameplayStatusCache {
    /// 只记录文案使用的字段，不让动画累计时间触发重排
    simulation_key: Option<(bool, bool, bool, u64, BuilderMode)>,
    block_counts: Option<(usize, usize, usize)>,
    world_line: String,
    blocks_line: String,
    held_line: String,
    aim_line: String,
    structure_line: String,
    place_line: String,
    deform_line: String,
    composed: String,
    num_x: String,
    num_y: String,
    num_z: String,
    num_scene: String,
    num_factory: String,
    num_material: String,
    /// 模拟 overlay 嵌套模板缓冲
    overlay_controls: String,
    overlay_out: String,
    turn_buf: String,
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
    mut primed: Local<bool>,
    mut last_selected: Local<usize>,
    mut last_held: Local<Option<InventoryItem>>,
    mut gameplay_cache: Local<GameplayStatusCache>,
    mut texts: Query<(&StatusText, &mut Text)>,
    added_texts: Query<(), Added<StatusText>>,
) {
    let force = !*primed || locale.is_changed() || !added_texts.is_empty();
    let held = inventory.hotbar[placement.selected];
    // 勿用 inventory.is_changed()：其它系统若误 DerefMut 会每帧脏，状态栏文案其实没变
    let headers_dirty = force
        || save_state.is_changed()
        || placement.selected != *last_selected
        || held != *last_held;
    let aim_dirty = force || aim.is_changed();
    let block_counts = world.block_counts();
    let blocks_dirty = force || gameplay_cache.block_counts != Some(block_counts);
    gameplay_cache.block_counts = Some(block_counts);
    let gameplay_dirty = headers_dirty || aim_dirty || blocks_dirty;
    let simulation_key = (
        simulation.is_active(),
        simulation.running,
        simulation.speed > 1.0,
        simulation.turn,
        *builder_mode,
    );
    let simulation_dirty =
        force || gameplay_cache.simulation_key != Some(simulation_key) || config.is_changed();
    gameplay_cache.simulation_key = Some(simulation_key);
    *primed = true;
    *last_selected = placement.selected;
    *last_held = held;
    if !force && !gameplay_dirty && !simulation_dirty {
        return;
    }

    if gameplay_dirty {
        if headers_dirty {
            write_world_status_line(&mut gameplay_cache.world_line, &locale, &save_state);
            write_held_status_line(
                &mut gameplay_cache.held_line,
                &locale,
                &inventory,
                &placement,
            );
        }
        if aim_dirty {
            refresh_gameplay_target(&mut gameplay_cache, &locale, &aim);
        }
        if blocks_dirty {
            write_blocks_status_line(&mut gameplay_cache, &locale, block_counts);
        }
        compose_gameplay_status(&mut gameplay_cache);
    }

    for (status, mut text) in &mut texts {
        match status.0 {
            StatusTextKind::Gameplay => {
                if force || gameplay_dirty {
                    if text.0 != gameplay_cache.composed {
                        text.0.clone_from(&gameplay_cache.composed);
                    }
                }
            }
            StatusTextKind::SimulationOverlay => {
                if !force && !simulation_dirty {
                    continue;
                }
                let next_empty = *builder_mode != BuilderMode::Play;
                if next_empty {
                    if !text.0.is_empty() {
                        text.0.clear();
                    }
                } else {
                    write_simulation_overlay(&mut gameplay_cache, &locale, &simulation, &config);
                    if text.0 != gameplay_cache.overlay_out {
                        text.0.clone_from(&gameplay_cache.overlay_out);
                    }
                }
            }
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
        cache.deform_line.clear();
        return;
    };
    let block_label = locale.t(aim
        .block
        .map_or("status.gameplay.scene", |block| block.kind.name_key()));
    let facing = aim
        .block
        .map(|block| facing_label(block.facing))
        .unwrap_or("-");
    write_i32(&mut cache.num_x, hit.pos.x);
    write_i32(&mut cache.num_y, hit.pos.y);
    write_i32(&mut cache.num_z, hit.pos.z);
    subst_template(
        locale.t("status.gameplay.aim"),
        &[
            ("x", cache.num_x.as_str()),
            ("y", cache.num_y.as_str()),
            ("z", cache.num_z.as_str()),
            ("block", block_label),
            ("facing", facing),
        ],
        &mut cache.aim_line,
    );
    if let Some(block) = aim.block {
        if !block.id.is_none() {
            let _ = write!(cache.aim_line, " #{}", block.id.0);
        }
    }
    match aim.structure_id {
        Some(id) => {
            write_u64(&mut cache.num_x, id.0);
            subst_template(
                locale.t("status.gameplay.structure"),
                &[("id", cache.num_x.as_str())],
                &mut cache.structure_line,
            );
        }
        None => locale
            .t("status.gameplay.structure_none")
            .clone_into(&mut cache.structure_line),
    }
    match &aim.deform_summary {
        Some(summary) => cache.deform_line.clone_from(summary),
        None => cache.deform_line.clear(),
    }
    let place_at = aim.place_at.unwrap_or(hit.pos);
    write_i32(&mut cache.num_x, place_at.x);
    write_i32(&mut cache.num_y, place_at.y);
    write_i32(&mut cache.num_z, place_at.z);
    subst_template(
        locale.t("status.gameplay.place"),
        &[
            ("x", cache.num_x.as_str()),
            ("y", cache.num_y.as_str()),
            ("z", cache.num_z.as_str()),
        ],
        &mut cache.place_line,
    );
}

fn compose_gameplay_status(cache: &mut GameplayStatusCache) {
    cache.composed.clear();
    cache.composed.push_str(&cache.world_line);
    cache.composed.push('\n');
    cache.composed.push_str(&cache.blocks_line);
    cache.composed.push('\n');
    cache.composed.push_str(&cache.held_line);
    cache.composed.push('\n');
    cache.composed.push_str(&cache.aim_line);
    if !cache.structure_line.is_empty() {
        cache.composed.push('\n');
        cache.composed.push_str(&cache.structure_line);
    }
    if !cache.deform_line.is_empty() {
        cache.composed.push('\n');
        cache.composed.push_str(&cache.deform_line);
    }
    if !cache.place_line.is_empty() {
        cache.composed.push('\n');
        cache.composed.push_str(&cache.place_line);
    }
}

/// 统计场景 / 工厂 / 材料三层方块数量（读 WorldBlocks 增量计数，O(1)）
fn write_blocks_status_line(
    cache: &mut GameplayStatusCache,
    locale: &I18n,
    (scene, factory, material): (usize, usize, usize),
) {
    write_usize(&mut cache.num_scene, scene);
    write_usize(&mut cache.num_factory, factory);
    write_usize(&mut cache.num_material, material);
    subst_template(
        locale.t("status.gameplay.blocks"),
        &[
            ("scene", cache.num_scene.as_str()),
            ("factory", cache.num_factory.as_str()),
            ("material", cache.num_material.as_str()),
        ],
        &mut cache.blocks_line,
    );
}

fn write_simulation_overlay(
    cache: &mut GameplayStatusCache,
    locale: &I18n,
    simulation: &SimulationState,
    config: &GameConfig,
) {
    let start = config.input(ActionKeyName::Simulate).name();
    let fast = config.input(ActionKeyName::SimulationFast).name();
    let step = config.input(ActionKeyName::SimulationStep).name();
    let rollback = config.input(ActionKeyName::SimulationRollback).name();
    let (state_key, controls_key, controls_args): (&str, &str, &[(&str, &str)]) =
        if !simulation.is_active() {
            (
                "simulation_state.ready",
                "simulation_controls.ready",
                &[("start", start)],
            )
        } else if simulation.running && simulation.speed > 1.0 {
            (
                "simulation_state.fast",
                "simulation_controls.fast",
                &[("fast", fast), ("step", step), ("rollback", rollback)],
            )
        } else if simulation.running {
            (
                "simulation_state.playing",
                "simulation_controls.playing",
                &[("step", step), ("fast", fast), ("rollback", rollback)],
            )
        } else {
            (
                "simulation_state.paused",
                "simulation_controls.paused",
                &[("step", step), ("start", start), ("rollback", rollback)],
            )
        };
    subst_template(
        locale.t(controls_key),
        controls_args,
        &mut cache.overlay_controls,
    );
    write_u64(&mut cache.turn_buf, simulation.turn);
    let state = locale.t(state_key);
    subst_template(
        locale.t("status.simulation_overlay"),
        &[
            ("state", state),
            ("turns", cache.turn_buf.as_str()),
            ("controls", cache.overlay_controls.as_str()),
        ],
        &mut cache.overlay_out,
    );
}

fn write_world_status_line(out: &mut String, locale: &I18n, save_state: &SaveState) {
    let Some(slot) = save_state.current.as_ref() else {
        out.clear();
        out.push_str(locale.t("status.gameplay.no_world"));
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

fn write_held_status_line(
    out: &mut String,
    locale: &I18n,
    inventory: &InventoryItems,
    placement: &PlacementState,
) {
    let item_label = match inventory.hotbar[placement.selected] {
        Some(item) => locale.t(item.name_key()),
        None => locale.t("empty"),
    };
    locale.fmt_into(out, "status.gameplay.held", &[("item", item_label)]);
}

fn facing_label(facing: Facing) -> &'static str {
    match facing {
        Facing::North => "N",
        Facing::East => "E",
        Facing::South => "S",
        Facing::West => "W",
    }
}

fn write_i32(buf: &mut String, value: i32) {
    buf.clear();
    let _ = write!(buf, "{value}");
}

fn write_u64(buf: &mut String, value: u64) {
    buf.clear();
    let _ = write!(buf, "{value}");
}

fn write_usize(buf: &mut String, value: usize) {
    buf.clear();
    let _ = write!(buf, "{value}");
}

/// 验证瞄准状态在相同目标下也能使用当前语言和正确的场景名称。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::grid::TargetHit;
    use crate::shared::i18n::Language;

    /// 从无目标转为命中场景后，再切换语言，均从当前输入生成标签。
    #[test]
    fn target_labels_follow_hit_and_language() {
        let mut cache = GameplayStatusCache::default();
        let mut aim = AimFocus::default();
        let english = I18n::new(Language::English);
        refresh_gameplay_target(&mut cache, &english, &aim);
        assert_eq!(cache.aim_line, english.t("status.gameplay.aim_none"));
        aim.hit = Some(TargetHit {
            pos: IVec3::X,
            normal: IVec3::Y,
        });
        for locale in [english, I18n::new(Language::ChineseSimplified)] {
            refresh_gameplay_target(&mut cache, &locale, &aim);
            assert!(cache.aim_line.contains(locale.t("status.gameplay.scene")));
            assert_eq!(
                cache.structure_line,
                locale.t("status.gameplay.structure_none")
            );
        }
    }
}
