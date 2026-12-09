mod actions;
/// 管理通关弹窗、玩家保存和下一关导航。
mod completion;
mod confirm;
/// 原生 GPU 回读实际主菜单和存档列表，用于表面层次与状态截图验收。
#[cfg(all(test, not(target_arch = "wasm32")))]
mod preview_tests;
mod prompt;
pub mod types;
mod update;
mod view;

use bevy::prelude::*;

pub use actions::{dispatch_save_list_actions, emit_save_list_actions};
pub use confirm::{EXTRA_SAVE_AS, open_save_puzzle_confirm, open_save_puzzle_confirm_before_exit};
pub use prompt::{open_export_as_puzzle_prompt, open_save_as_new_puzzle_prompt};
pub use types::*;
pub use update::{update_save_list_cover, update_save_list_rows, update_save_list_styles};
pub use view::save_list_title;

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<crate::game::ui::core::host::UiAction<types::SaveListAction>>();
        app.insert_resource(SaveListRenderState::default())
            .add_observer(emit_save_list_actions)
            .add_observer(actions::filter_archive)
            .add_observer(completion::handle_completion_choice)
            .add_systems(
                Update,
                (
                    (completion::check_level_completion, completion::sync_dialog)
                        .chain()
                        .run_if(in_state(crate::game::state::GameMode::Playing))
                        .in_set(crate::game::schedule::GameSet::Presentation),
                    dispatch_save_list_actions.in_set(crate::game::schedule::GameSet::Menus),
                    (
                        update_save_list_rows,
                        update_save_list_cover,
                        update_save_list_styles,
                    )
                        .chain()
                        .in_set(crate::game::schedule::GameSet::UiFeat),
                ),
            );
    }
}
