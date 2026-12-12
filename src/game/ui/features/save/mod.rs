mod actions;
/// 管理通关弹窗、玩家保存和下一关导航。
mod completion;
mod confirm;
mod prompt;
pub(crate) mod sidebar;
pub mod types;
mod update;
mod view;

use bevy::prelude::*;

use actions::{dispatch_save_list_actions, emit_save_list_actions};
pub use confirm::open_save_puzzle_confirm;
pub use prompt::{open_export_as_puzzle_prompt, open_save_as_new_puzzle_prompt};
use types::SaveListRenderState;
use update::{update_save_list_cover, update_save_list_rows, update_save_list_styles};
pub use view::save_list_title;

/// 注册存档页与解题完成弹窗。
pub struct SavePlugin;

impl Plugin for SavePlugin {
    /// 列表仅在对应菜单页运行，卸载时由挂载系统释放封面任务。
    fn build(&self, app: &mut App) {
        app.add_message::<types::SaveListAction>();
        app.insert_resource(SaveListRenderState::default())
            .init_resource::<sidebar::SidebarWidth>()
            .add_observer(emit_save_list_actions)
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
                        sidebar::sync_sidebar,
                        update_save_list_rows,
                        update_save_list_cover,
                        update_save_list_styles,
                    )
                        .chain()
                        .run_if(update::save_list_visible)
                        .in_set(crate::game::schedule::GameSet::UiFeat),
                ),
            );
    }
}
