use std::fmt::{Display as FormatDisplay, Write};

use bevy::prelude::*;

use crate::game::state::PlacementState;
use crate::game::systems::debug::DebugState;
use crate::game::systems::gameplay::AimFocus;
use crate::game::ui::types::{GameplayDebugText, InventoryItem, InventoryItems};
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::shared::i18n::I18n;
use crate::shared::save::{SaveKind, SaveState};

/// 游戏状态栏缓存：世界/手持很少变，瞄准行跟 AimFocus 变
#[derive(Default)]
pub struct GameplayStatusCache {
    /// 只记录文案使用的字段，不让动画累计时间触发重排
    held: Option<InventoryItem>,
    block_counts: Option<(usize, usize, usize)>,
    world_line: String,
    blocks_line: String,
    held_line: String,
    aim_line: String,
    structure_line: String,
    place_line: String,
    composed: String,
    numbers: [String; 3],
}

/// 调试关闭时跳过方块统计和文本拼接，重新打开时完整刷新。
pub fn update_status_ui(
    locale: Res<I18n>,
    placement: Res<PlacementState>,
    world: Res<WorldBlocks>,
    aim: Res<AimFocus>,
    inventory: Res<InventoryItems>,
    save_state: Res<SaveState>,
    debug: Res<DebugState>,
    mut cache: Local<GameplayStatusCache>,
    mut texts: Query<&mut Text, With<GameplayDebugText>>,
) {
    if !debug.enabled {
        return;
    }
    let Ok(mut text) = texts.single_mut() else {
        return;
    };
    let cache = &mut *cache;
    let force = locale.is_changed() || debug.is_changed() || text.is_added();
    let held = inventory.hotbar[placement.selected];
    let world_dirty = save_state.is_changed() || force;
    let held_dirty = std::mem::replace(&mut cache.held, held) != held || force;
    let aim_dirty = force || aim.is_changed() || cache.block_counts.is_none();
    let counts = world.block_counts();
    let blocks_dirty = cache.block_counts.replace(counts) != Some(counts) || force;
    let gameplay_dirty = world_dirty || held_dirty || aim_dirty || blocks_dirty;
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
        if text.0 != cache.composed {
            text.0.clone_from(&cache.composed);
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
