use crate::shared::i18n::I18n;
use bevy::prelude::*;

use crate::game::session::{SolutionPolicy, save_puzzle_in_world};
use crate::game::ui::core::confirm_dialog::{ConfirmOption, ConfirmProps, ConfirmResult};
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

/// 直接保存和保存退出共用清除警告，选择保留时明确提示兼容风险。
pub fn open_save_puzzle_confirm(locale: &I18n, commands: &mut Commands, return_to_list: bool) {
    let keep = ConfirmOption {
        label: locale.t("confirm.keep_solutions").to_owned(),
        message: locale.t("confirm.save_puzzle_keep_solutions").to_owned(),
        confirm: locale.t("button.save_anyway").to_owned(),
    };
    ConfirmProps::new(
        locale,
        "confirm.save_puzzle_invalidate_solutions",
        "button.save_clear_solutions",
        Some("button.save_as"),
    )
    .open_with_option(
        commands,
        Some(keep),
        move |result, checked, world| match result {
            ConfirmResult::Confirmed => {
                let policy = if checked {
                    SolutionPolicy::Keep
                } else {
                    SolutionPolicy::Clear
                };
                save_puzzle_in_world(world, policy, return_to_list);
            }
            ConfirmResult::Extra => {
                let locale = world.resource::<I18n>().clone();
                open_save_as_new_puzzle_prompt(&locale, &mut world.commands(), return_to_list)
            }
            ConfirmResult::Cancelled => {}
        },
    );
}
