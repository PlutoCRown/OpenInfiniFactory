pub(crate) mod components;
pub mod core;
pub mod features;
mod layout;
mod screens;
mod systems;
pub(crate) mod types;

use bevy::prelude::*;

pub use layout::{setup_menu_ui, setup_playing_ui_system};
pub use systems::{
    PanelCloseDeps, apply_ui_font, dismiss_dropdowns_on_outside_click, load_ui_assets,
    panel_close_clicked, panel_drag_ended, panel_drag_started, panel_dragged,
    update_hud_visibility, update_localized_ui, update_panel_visibility, update_status_ui,
};
pub use types::*;

use components::{
    button_pressed, horizontal_scroll, scroll_dragged, update_button_styles, update_input_surfaces,
};
use core::UiMountState;
use core::modal::{DialogState, dialog_clicked};
use features::UiFeaturesPlugin;

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(components::UiSurfacePlugin)
            .init_resource::<DialogState>()
            .insert_resource(UiNavigation::default())
            .insert_resource(UiMountState::default())
            .insert_resource(CarriedItem::default())
            .insert_resource(FreeInventoryTab::default())
            .insert_resource(PanelDragState::default())
            .add_plugins(UiFeaturesPlugin);
        core::text_input::register_inline_edit(app);
        #[cfg(target_os = "android")]
        app.add_systems(PostUpdate, core::text_prompt::dismiss_keyboard);
        app.add_observer(bevy::ui_widgets::slider_self_update)
            .add_systems(
                Startup,
                (
                    crate::game::cameras::spawn_ui_camera,
                    load_ui_assets,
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
                    if drag.panel_for(event.pointer.id).is_some() {
                        drag.0 = None;
                    }
                },
            )
            .add_observer(button_pressed)
            .add_observer(scroll_dragged)
            .add_observer(horizontal_scroll)
            .add_observer(dialog_clicked)
            .add_systems(
                Update,
                features::session_busy::update_session_busy_overlay
                    .in_set(crate::game::schedule::GameSet::UiFeat),
            )
            .add_systems(
                Update,
                (
                    update_status_ui,
                    systems::update_simulation_panel,
                    systems::nametag::sync_aim_nametag
                        .run_if(in_state(crate::game::state::GameMode::Playing)),
                )
                    .in_set(crate::game::schedule::GameSet::UiStatus),
            )
            .add_systems(
                Update,
                (
                    update_hud_visibility,
                    update_panel_visibility,
                    update_localized_ui,
                    update_button_styles,
                    components::update_choice_styles,
                    update_input_surfaces,
                    apply_ui_font,
                )
                    .in_set(crate::game::schedule::GameSet::UiChrome),
            );
    }
}
