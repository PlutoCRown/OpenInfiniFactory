pub mod access;
pub(crate) mod components;
pub mod core;
pub mod features;
mod layout;
mod menu_button;
mod screens;
mod systems;
pub(crate) mod types;
mod widgets;

use bevy::prelude::*;

pub use access::{i18n, ui};
pub use layout::{setup_menu_ui, setup_playing_ui_system};
pub use systems::{
    PanelCloseDeps, apply_ui_font, dismiss_dropdowns_on_outside_click, load_ui_font, load_ui_icons,
    panel_close_clicked, panel_drag_ended, panel_drag_started, panel_dragged,
    update_hud_visibility, update_localized_ui, update_panel_visibility, update_status_ui,
    update_ui_layers,
};
pub use types::*;

use crate::game::ui::core::confirm_dialog::{
    PendingConfirmHandler, emit_confirm_dialog_actions, update_confirm_dialog_ui,
};
use crate::game::ui::core::host::UiAction;
use crate::game::ui::core::text_prompt::{
    PendingTextPromptHandler, emit_text_prompt_actions, update_text_prompt_ui,
};
use components::{
    button_pressed, horizontal_scroll, scroll_dragged, update_button_styles, update_input_surfaces,
};
use core::UiMountState;
use features::UiFeaturesPlugin;
use menu_button::register_menu_button_clicks;

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(components::UiSurfacePlugin)
            .add_message::<UiAction>()
            .insert_resource(UiNavigation::default())
            .insert_resource(UiMountState::default())
            .insert_resource(crate::game::ui::core::host::UiHost::default())
            .insert_resource(crate::game::ui::core::text_prompt::TextPromptState::default())
            .insert_resource(crate::game::ui::core::confirm_dialog::ConfirmDialogState::default())
            .insert_non_send(PendingConfirmHandler::default())
            .insert_non_send(PendingTextPromptHandler::default())
            .insert_resource(CarriedItem::default())
            .insert_resource(FreeInventoryTab::default())
            .insert_resource(PanelDragState::default())
            .add_plugins(UiFeaturesPlugin);
        register_menu_button_clicks(app);
        app.add_observer(bevy::ui_widgets::slider_self_update)
            .add_systems(
                Startup,
                (
                    crate::game::cameras::spawn_ui_camera,
                    load_ui_font,
                    load_ui_icons,
                    setup_menu_ui,
                )
                    .chain()
                    .in_set(crate::game::schedule::GameStartupSet::Presentation),
            )
            .add_observer(panel_close_clicked)
            .add_observer(dismiss_dropdowns_on_outside_click)
            .add_observer(panel_drag_started)
            .add_observer(panel_dragged)
            .add_observer(panel_drag_ended)
            .add_observer(
                |event: On<PointerCancel>, mut drag: ResMut<PanelDragState>| {
                    if drag.pointer == Some(event.pointer.id) {
                        drag.clear();
                    }
                },
            )
            .add_observer(button_pressed)
            .add_observer(scroll_dragged)
            .add_observer(horizontal_scroll)
            .add_observer(emit_confirm_dialog_actions)
            .add_observer(emit_text_prompt_actions)
            .add_systems(
                Update,
                features::session_busy::update_session_busy_overlay
                    .in_set(crate::game::schedule::GameSet::UiFeat),
            )
            .add_systems(
                Update,
                (
                    update_status_ui,
                    systems::nametag::sync_aim_nametag
                        .run_if(in_state(crate::game::state::GameMode::Playing)),
                )
                    .in_set(crate::game::schedule::GameSet::UiStatus),
            )
            .add_systems(
                Update,
                update_hud_visibility.in_set(crate::game::schedule::GameSet::UiChrome),
            )
            .add_systems(
                Update,
                (update_panel_visibility, update_ui_layers)
                    .chain()
                    .in_set(crate::game::schedule::GameSet::UiChrome),
            )
            .add_systems(
                Update,
                (
                    update_localized_ui,
                    update_text_prompt_ui,
                    update_confirm_dialog_ui,
                    update_button_styles,
                    update_input_surfaces,
                    apply_ui_font,
                )
                    .in_set(crate::game::schedule::GameSet::UiChrome),
            );
    }
}
