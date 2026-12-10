pub mod block_panels;
pub mod gameplay_toast;
pub mod inventory;
pub mod menu;
pub mod save;
pub mod save_settings;
pub mod session_busy;
pub mod settings;
pub mod tutorial;
pub mod virtual_remote;

use bevy::prelude::*;

use crate::game::ui::core::text_prompt::text_prompt_hotkeys;
use settings::settings_menu_actions;

use crate::game::ui::core::modal::dispatch_dialog_actions;

pub use block_panels::BlockPanelsPlugin;
pub use gameplay_toast::{GameplayToast, GameplayToastPlugin};
pub use inventory::InventoryPlugin;
pub use save::SavePlugin;
pub use save_settings::SaveSettingsPlugin;
pub use settings::SettingsPlugin;
pub use tutorial::{
    TutorialCatalog, TutorialDefinition, TutorialIntent, TutorialPlugin, TutorialStep,
};
pub use virtual_remote::VirtualRemotePlugin;

pub struct UiFeaturesPlugin;

impl Plugin for UiFeaturesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            menu::MenuPlugin,
            SavePlugin,
            SaveSettingsPlugin,
            SettingsPlugin,
            BlockPanelsPlugin,
            InventoryPlugin,
            GameplayToastPlugin,
            VirtualRemotePlugin,
            TutorialPlugin,
        ))
        .add_systems(
            Update,
            (
                text_prompt_hotkeys,
                dispatch_dialog_actions,
                settings_menu_actions,
            )
                .chain()
                .in_set(crate::game::schedule::GameSet::Menus),
        );
    }
}
