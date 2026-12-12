use crate::shared::i18n::I18n;
use bevy::prelude::*;

use crate::game::session::{
    SolutionPolicy, exit_to_save_list_in_world, puzzle_save_needs_confirm, reset_solution_in_world,
    switch_to_edit_mode_in_world,
};

use crate::game::ui::core::confirm_dialog::{ConfirmProps, ConfirmResult};
use crate::game::ui::features::save::open_save_puzzle_confirm;
use crate::shared::save::SaveState;

/// 重置方案前要求玩家确认。
pub fn reset_solution_spec(locale: &I18n) -> ConfirmProps {
    ConfirmProps::new(
        locale,
        "confirm.reset_solution",
        "button.confirm_reset_solution",
        None,
    )
}

/// 询问返回当前存档所属列表前如何处理尚未保存的修改。
pub fn return_to_save_list_spec(
    locale: &I18n,
    collection: crate::shared::save::SaveCollection,
) -> ConfirmProps {
    let message = match collection {
        crate::shared::save::SaveCollection::User => "confirm.return_to_save_list",
        crate::shared::save::SaveCollection::Levels => "confirm.return_to_level_list",
    };
    ConfirmProps::new(
        locale,
        message,
        "button.save_and_back",
        Some("button.discard_and_back"),
    )
}

/// 进入谜题编辑前允许保存或放弃当前方案。
pub fn save_before_edit_spec(locale: &I18n) -> ConfirmProps {
    ConfirmProps::new(
        locale,
        "confirm.save_solution_before_edit",
        "button.save_solution_and_edit",
        Some("button.discard_solution_and_edit"),
    )
}

/// 玩家确认后重置当前方案。
pub fn on_reset_solution(result: ConfirmResult, world: &mut World) {
    if matches!(result, ConfirmResult::Confirmed) {
        reset_solution_in_world(world);
    }
}

/// 按确认选择保存或放弃修改，再返回当前存档所属列表。
pub fn on_return_to_save_list(result: ConfirmResult, world: &mut World) {
    match result {
        ConfirmResult::Confirmed => {
            if puzzle_save_needs_confirm(
                world.resource::<SaveState>(),
                world.resource::<crate::game::state::SolutionState>(),
            ) {
                let locale = world.resource::<I18n>().clone();
                open_save_puzzle_confirm(&locale, &mut world.commands(), true);
            } else {
                exit_to_save_list_in_world(world, Some(SolutionPolicy::RequireConfirmation));
            }
        }
        ConfirmResult::Extra => exit_to_save_list_in_world(world, None),
        ConfirmResult::Cancelled => {}
    }
}

/// 按所选策略切换到编辑模式。
pub fn on_save_before_edit(result: ConfirmResult, world: &mut World) {
    match result {
        ConfirmResult::Confirmed => switch_to_edit_mode_in_world(world, true),
        ConfirmResult::Extra => switch_to_edit_mode_in_world(world, false),
        ConfirmResult::Cancelled => {}
    }
}
