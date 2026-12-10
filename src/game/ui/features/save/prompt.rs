use crate::shared::i18n::I18n;
use bevy::prelude::*;

use crate::game::session;
use crate::game::ui::core::text_prompt::request_name;
use crate::shared::save::{SaveSlot, SaveState, rename_save_to};

use crate::game::ui::core::text_input::{NameField, edit_name};

/// 新建谜题使用独立的编辑会话。
pub fn open_new_puzzle_prompt(locale: &I18n, commands: &mut Commands) {
    request_name(
        locale,
        commands,
        "save.prompt.new_puzzle",
        "puzzle",
        session::create_new_puzzle_in_world,
    );
}

/// 新建自由世界。
pub fn open_new_free_prompt(locale: &I18n, commands: &mut Commands) {
    request_name(
        locale,
        commands,
        "save.prompt.new_free",
        "free",
        session::create_new_free_in_world,
    );
}

/// 统一重命名入口，谜题改名还需同步正在游玩的子方案路径。
pub fn open_rename_prompt(commands: &mut Commands, slot: SaveSlot, current_name: String) {
    let field = slot
        .solution
        .clone()
        .map(NameField::Solution)
        .unwrap_or(NameField::Puzzle);
    edit_name(
        commands,
        field,
        current_name.clone(),
        Some(24),
        move |requested, world| {
            let name = requested.trim();
            if name.is_empty() || name == current_name {
                return;
            }
            let Some(new_slot) = rename_save_to(&slot, name) else {
                return;
            };
            let mut state = world.resource_mut::<SaveState>();
            if state.current.as_ref() == Some(&slot) {
                state.current = Some(new_slot.clone());
            } else if slot.solution.is_none()
                && let Some(current) = state.current.as_mut()
                && current.puzzle == slot.puzzle
            {
                current.puzzle.clone_from(&new_slot.puzzle);
            }
            if state.selected_puzzle.as_ref() == Some(&slot.puzzle) {
                if slot.solution.is_none() {
                    state.selected_puzzle = Some(new_slot.puzzle);
                } else if state.selected_solution == slot.solution {
                    state.selected_solution = new_slot.solution;
                }
            }
            state.refresh();
        },
    );
}

/// 输入新谜题名称，按来源决定保存成功后是否返回关卡列表。
pub fn open_save_as_new_puzzle_prompt(
    locale: &I18n,
    commands: &mut Commands,
    return_to_list: bool,
) {
    request_name(
        locale,
        commands,
        "save.prompt.save_as_new_puzzle",
        "puzzle",
        move |world, name| session::save_world_as_new_puzzle_in_world(world, name, return_to_list),
    );
}

/// 在当前自由世界内导出新谜题。
pub fn open_export_as_puzzle_prompt(locale: &I18n, commands: &mut Commands) {
    request_name(
        locale,
        commands,
        "save.prompt.export_as_puzzle",
        "puzzle",
        session::export_as_puzzle_in_world,
    );
}
