use crate::shared::i18n::I18n;
use bevy::prelude::*;

use crate::game::session::exit_to_save_list_in_world;
use crate::game::session::save_current_world_invalidate_in_world;
use crate::game::ui::access::ui;
use crate::game::ui::core::confirm_dialog::{ConfirmExtraButton, ConfirmProps, ConfirmResult};
use crate::shared::save::{SaveSlot, SaveState, delete_save, invalidate_solutions_for_puzzle};

use super::prompt::open_save_as_new_puzzle_prompt;

pub const EXTRA_SAVE_AS: u32 = 1;

pub fn open_delete_confirm(locale: &I18n, commands: &mut Commands, slot: SaveSlot) {
    let display = slot.display_name();
    let spec = ConfirmProps {
        title: locale.t("confirm.title").to_owned(),
        message: locale.fmt("save.confirm_delete", &[("name", display.as_str())]),
        confirm_text: locale.t("button.delete").to_owned(),
        cancel_text: locale.t("button.cancel").to_owned(),
        extra: None,
    };
    ui.open_confirm_then(commands, spec, move |result, world| {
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
    ConfirmProps {
        title: locale.t("confirm.title").to_owned(),
        message: locale
            .t("confirm.save_puzzle_invalidate_solutions")
            .to_owned(),
        confirm_text: locale.t("button.save_anyway").to_owned(),
        cancel_text: locale.t("button.cancel").to_owned(),
        extra: Some(ConfirmExtraButton {
            text: locale.t("button.save_as").to_owned(),
            tag: EXTRA_SAVE_AS,
        }),
    }
}

pub fn open_save_puzzle_confirm(locale: &I18n, commands: &mut Commands) {
    let spec = save_puzzle_confirmation(locale);
    ui.open_confirm_then(commands, spec, on_save_puzzle_confirm);
}

pub fn on_save_puzzle_confirm(result: ConfirmResult, world: &mut World) {
    match result {
        ConfirmResult::Confirmed => save_current_world_invalidate_in_world(world),
        ConfirmResult::Extra(EXTRA_SAVE_AS) => {
            let locale = world.resource::<I18n>().clone();
            open_save_as_new_puzzle_prompt(&locale, &mut world.commands(), false)
        }
        ConfirmResult::Cancelled | ConfirmResult::Extra(_) => {}
    }
}

pub fn open_save_puzzle_confirm_before_exit(locale: &I18n, commands: &mut Commands) {
    let spec = save_puzzle_confirmation(locale);
    ui.open_confirm_then(commands, spec, on_save_puzzle_confirm_before_exit);
}

pub fn on_save_puzzle_confirm_before_exit(result: ConfirmResult, world: &mut World) {
    match result {
        ConfirmResult::Confirmed => {
            exit_to_save_list_in_world(world, true, true);
        }
        ConfirmResult::Extra(EXTRA_SAVE_AS) => {
            let locale = world.resource::<I18n>().clone();
            open_save_as_new_puzzle_prompt(&locale, &mut world.commands(), true)
        }
        ConfirmResult::Cancelled | ConfirmResult::Extra(_) => {}
    }
}
