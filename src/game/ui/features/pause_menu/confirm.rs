use crate::shared::i18n::I18n;
use bevy::prelude::*;

use crate::game::session::{
    exit_to_save_list_in_world, puzzle_save_needs_confirm, reset_solution_in_world,
    switch_to_edit_mode_in_world,
};

use crate::game::ui::core::confirm_dialog::{ConfirmExtraButton, ConfirmProps, ConfirmResult};
use crate::game::ui::features::save::open_save_puzzle_confirm_before_exit;
use crate::shared::save::SaveState;

pub const EXTRA_DISCARD: u32 = 0;

pub fn reset_solution_spec(locale: &I18n) -> ConfirmProps {
    ConfirmProps {
        title: locale.t("confirm.title").to_owned(),
        message: locale.t("confirm.reset_solution").to_owned(),
        confirm_text: locale.t("button.confirm_reset_solution").to_owned(),
        cancel_text: locale.t("button.cancel").to_owned(),
        extra: None,
    }
}

/// 询问返回当前存档所属列表前如何处理尚未保存的修改。
pub fn return_to_save_list_spec(
    locale: &I18n,
    collection: crate::shared::save::SaveCollection,
) -> ConfirmProps {
    ConfirmProps {
        title: locale.t("confirm.title").to_owned(),
        message: locale
            .t(match collection {
                crate::shared::save::SaveCollection::User => "confirm.return_to_save_list",
                crate::shared::save::SaveCollection::Levels => "confirm.return_to_level_list",
            })
            .to_owned(),
        confirm_text: locale.t("button.save_and_back").to_owned(),
        cancel_text: locale.t("button.cancel").to_owned(),
        extra: Some(ConfirmExtraButton {
            text: locale.t("button.discard_and_back").to_owned(),
            tag: EXTRA_DISCARD,
        }),
    }
}

pub fn save_before_edit_spec(locale: &I18n) -> ConfirmProps {
    ConfirmProps {
        title: locale.t("confirm.title").to_owned(),
        message: locale.t("confirm.save_solution_before_edit").to_owned(),
        confirm_text: locale.t("button.save_solution_and_edit").to_owned(),
        cancel_text: locale.t("button.cancel").to_owned(),
        extra: Some(ConfirmExtraButton {
            text: locale.t("button.discard_solution_and_edit").to_owned(),
            tag: EXTRA_DISCARD,
        }),
    }
}

pub fn on_reset_solution(result: ConfirmResult, world: &mut World) {
    if matches!(result, ConfirmResult::Confirmed) {
        reset_solution_in_world(world);
    }
}

/// 按确认选择保存或放弃修改，再返回当前存档所属列表。
pub fn on_return_to_save_list(result: ConfirmResult, world: &mut World) {
    match result {
        ConfirmResult::Confirmed => {
            if puzzle_save_needs_confirm(world.resource::<SaveState>()) {
                let locale = world.resource::<I18n>().clone();
                open_save_puzzle_confirm_before_exit(&locale, &mut world.commands());
            } else {
                exit_to_save_list_in_world(world, true, false);
            }
        }
        ConfirmResult::Extra(EXTRA_DISCARD) => exit_to_save_list_in_world(world, false, false),
        ConfirmResult::Cancelled | ConfirmResult::Extra(_) => {}
    }
}

pub fn on_save_before_edit(result: ConfirmResult, world: &mut World) {
    match result {
        ConfirmResult::Confirmed => switch_to_edit_mode_in_world(world, true),
        ConfirmResult::Extra(EXTRA_DISCARD) => switch_to_edit_mode_in_world(world, false),
        ConfirmResult::Cancelled | ConfirmResult::Extra(_) => {}
    }
}
