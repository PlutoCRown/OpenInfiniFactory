//! 暂停、背包、快捷栏与配置剪贴板输入。

use crate::game::local_player::{ClipboardPlayerMut, GameplayInputPlayerMut};
use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;

use crate::game::state::{BuilderMode, CopiedMachine, GameMode, SimulationState, SolutionState};
use crate::game::ui::HOTBAR_SLOTS;
use crate::game::ui::PanelCloseDeps;

use crate::game::edit_history::EditTx;
use crate::game::session::EditableWorldParams;
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::ui::core::text_input::InlineTextEditState;
use crate::game::ui::{AreaKind, InventoryItem};
use crate::game::world::grid::BlockSettings;
use crate::shared::config::{ActionKeyName, GameConfig};

pub use crate::game::local_player::{BlockSettingsClipboard, SelectionToolSwap};

/// 处理暂停、背包与快捷栏切换输入
pub fn gameplay_input(
    input: Res<crate::game::input::GameplayInputState>,
    mut mouse_wheel: MessageReader<MouseWheel>,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<State<GameMode>>,
    mut player: GameplayInputPlayerMut,
    mut panel_close: PanelCloseDeps,
    mut simulation: ResMut<SimulationState>,
    mut commands: Commands,
) {
    let typing = panel_close.pending_key_bind.0.is_some()
        || panel_close.ui_navigation.prompt_open()
        || panel_close.inline_edit.is_active();
    if typing || *mode.get() != GameMode::Playing {
        mouse_wheel.clear();
        return;
    }

    // 模拟中若背包仍开着则关掉，并禁止再次打开
    if simulation.is_active() && panel_close.ui_navigation.is_inventory_open() {
        panel_close.ui_navigation.close_inventory();
    }

    if input.pause
        && !panel_close.dismiss_playing_overlay(&mut commands)
        && panel_close.ui_navigation.toggle_pause()
    {
        simulation.pause();
    }
    if input.inventory
        && !panel_close.dismiss_playing_overlay(&mut commands)
        && !simulation.is_active()
    {
        panel_close.ui_navigation.open_inventory();
    }

    if !panel_close.ui_navigation.active_play() {
        mouse_wheel.clear();
        return;
    }

    for slot in crate::game::ui::pressed_slots(&keys) {
        player.placement.select_slot(slot);
    }
    let wheel_delta: f32 = mouse_wheel.read().map(|event| event.y).sum();
    if wheel_delta.abs() > f32::EPSILON {
        let slot = (player.placement.selected as i32 - wheel_delta.signum() as i32)
            .rem_euclid(HOTBAR_SLOTS as i32);
        player.placement.select_slot(slot as usize);
    }
}

/// 处理复制/粘贴配置与选区工具切换快捷键
pub fn clipboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    config: Res<GameConfig>,
    time: Res<Time<Real>>,
    gate: GameplayPlayGate,
    inline_edit: Res<InlineTextEditState>,
    mut player: ClipboardPlayerMut,
    mut world: EditableWorldParams,
    mut solution_state: ResMut<SolutionState>,
) {
    if !gate.allows_world_edit() || inline_edit.is_active() {
        return;
    }

    let pressed = |key| config.chord(key).just_triggered(&keys);
    if pressed(ActionKeyName::ToggleSelectionTool) {
        let slot = &mut player.inventory.hotbar[player.placement.selected];
        if slot.as_ref().and_then(|item| item.area()) == Some(AreaKind::Selection) {
            if let Some(previous) = player.tool_swap.displaced.take() {
                *slot = previous;
                player.placement.selection.clear();
            }
        } else {
            player.tool_swap.displaced = Some(*slot);
            *slot = Some(InventoryItem::Area(AreaKind::Selection));
        }
        return;
    }

    // 拖动选区时 Ctrl+C 由选区逻辑立即复制方块，不碰配置剪贴板
    if player.placement.selection.drag.is_some() {
        return;
    }

    if *player.builder_mode != BuilderMode::Edit
        && solution_state.entry != crate::game::state::WorldEntryMode::Free
    {
        return;
    }

    let copy = pressed(ActionKeyName::Copy);
    if !copy && !pressed(ActionKeyName::Paste) {
        return;
    }
    let Some(pos) = player.placement.target.map(|hit| hit.pos) else {
        return;
    };
    let Some(block) = world.world.system_blocks().get(&pos) else {
        return;
    };
    let Some(mut current) = world
        .world
        .block_settings()
        .get(&pos)
        .cloned()
        .or_else(|| block.kind.default_settings(pos))
    else {
        return;
    };
    if copy {
        // 复制传送门的显示配置，不复制世界中的配对引用。
        if let BlockSettings::Teleport(settings) = &mut current {
            settings.pair = None;
        }
        player.clipboard.0 = Some(current);
        player.placement.copied_machine = Some(CopiedMachine {
            pos,
            kind: block.kind,
            copied_at: time.elapsed(),
        });
        return;
    }
    let Some(copied) = player
        .clipboard
        .0
        .as_ref()
        .filter(|saved| std::mem::discriminant(*saved) == std::mem::discriminant(&current))
        .cloned()
    else {
        return;
    };
    let mut tx = EditTx {
        history: &mut player.edit_history,
        edit: &mut world,
    };
    let changed = match copied {
        BlockSettings::Teleport(settings) => tx.pair(pos, None, Some(settings.name)),
        other => tx.settings(pos, |blocks| blocks.set_block_settings(pos, other)),
    };
    if changed {
        solution_state.dirty = true;
    }
}
