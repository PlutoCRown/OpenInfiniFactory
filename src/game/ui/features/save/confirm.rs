use crate::shared::i18n::I18n;
use bevy::prelude::*;

use crate::game::session::exit_to_save_list_in_world;
use crate::game::session::save_current_world_invalidate_in_world;
use crate::game::ui::core::confirm_dialog::{ConfirmProps, ConfirmResult};
use crate::shared::save::{SaveSlot, SaveState, delete_save, invalidate_solutions_for_puzzle};

use super::prompt::open_save_as_new_puzzle_prompt;

/// 删除前展示实际存档名。
pub fn open_delete_confirm(locale: &I18n, commands: &mut Commands, slot: SaveSlot) {
    let display = slot.display_name();
    let mut spec = ConfirmProps::new(locale, "save.confirm_delete", "button.delete", None);
    spec.message = locale.fmt("save.confirm_delete", &[("name", &display)]);
    spec.open(commands, move |result, world| {
        if !matches!(result, ConfirmResult::Confirmed) {
            return;
        }
        if slot.solution.is_none() {
            invalidate_solutions_for_puzzle(&slot.puzzle);
        }
        delete_save(&slot);
        let mut save_state = world.resource_mut::<SaveState>();
        if save_state.current.as_ref() == Some(&slot) {
            save_state.current = None;
            save_state.current_kind = None;
        }
        if slot.solution.is_none()
            && save_state.selected_puzzle.as_deref() == Some(slot.puzzle.as_str())
        {
            save_state.select_puzzle(None);
        }
        save_state.refresh();
    });
}

/// 保存谜题将影响已有解法，局内保存和退出共用同一份提示。
fn save_puzzle_confirmation(locale: &I18n) -> ConfirmProps {
    ConfirmProps::new(
        locale,
        "confirm.save_puzzle_invalidate_solutions",
        "button.save_anyway",
        Some("button.save_as"),
    )
}

/// 保存谜题时明确区分直接保存和保存后返回列表两种结果。
pub fn open_save_puzzle_confirm(locale: &I18n, commands: &mut Commands, return_to_list: bool) {
    save_puzzle_confirmation(locale).open(commands, move |result, world| match result {
        ConfirmResult::Confirmed if return_to_list => exit_to_save_list_in_world(world, true, true),
        ConfirmResult::Confirmed => save_current_world_invalidate_in_world(world),
        ConfirmResult::Extra => {
            let locale = world.resource::<I18n>().clone();
            open_save_as_new_puzzle_prompt(&locale, &mut world.commands(), return_to_list)
        }
        ConfirmResult::Cancelled => {}
    });
}
