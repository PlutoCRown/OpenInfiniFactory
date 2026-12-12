mod actions;
pub mod types;
mod update;

use crate::game::ui::components::form::{register_form_actions, show_page};
use crate::game::ui::core::UiNavigation;
use bevy::prelude::*;

use crate::game::schedule::GameSet;
pub(crate) use actions::settings_menu_actions;
use types::{
    ActiveSettingsSlider, OpenSettingsDropdown, PendingKeyBind, SettingsAction, SettingsPage,
    SettingsTab,
};

/// 游戏设置表单的状态、输入和界面同步。
pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    /// 先分发菜单操作，再刷新页签与当前控件。
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            sync_settings_tab_panels
                .in_set(GameSet::UiChrome)
                .before(crate::game::ui::update_panel_visibility),
        );

        register_form_actions::<SettingsAction>(app, UiNavigation::is_settings_open);
        app.insert_resource(SettingsTab::default())
            .insert_resource(OpenSettingsDropdown::default())
            .insert_resource(PendingKeyBind::default())
            .insert_resource(ActiveSettingsSlider::default())
            .add_observer(actions::settings_choice_changed)
            .add_observer(actions::settings_slider_changed)
            .add_observer(actions::settings_slider_released)
            .add_systems(
                Update,
                (
                    actions::dispatch_settings_actions,
                    update::update_settings_tabs_ui,
                    update::sync_settings_choices,
                )
                    .chain()
                    .in_set(GameSet::Menus),
            )
            .add_systems(
                Update,
                (
                    update::update_settings_text_ui,
                    update::update_settings_sliders_ui,
                    update::update_touch_margin_masks,
                    update::update_settings_dropdowns_ui,
                )
                    .run_if(|nav: Res<UiNavigation>| nav.is_settings_open())
                    .in_set(GameSet::UiFeat),
            );
    }
}

/// 根据设置页自身状态切换标签对应面板，挂载时也进行初始化。
fn sync_settings_tab_panels(
    tab: Res<SettingsTab>,
    navigation: Res<UiNavigation>,
    mut panels: Query<(&SettingsPage, &mut Node)>,
) {
    show_page(
        &mut panels,
        navigation.is_settings_open().then_some(&SettingsPage(*tab)),
    );
}
