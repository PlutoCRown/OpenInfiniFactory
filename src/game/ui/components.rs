mod button;
mod icon;
mod layout;
mod panel;
mod scroll;
mod slider;
mod surface;
mod tab;
mod text;

#[cfg(test)]
pub use button::BUTTON_HOVER_BG;
pub use button::{
    BUTTON_BG, BUTTON_BORDER_X, BUTTON_PRESSED_BG, ButtonKind, ButtonSkin, DisabledButton,
    PreserveButtonTextColor, auto_width_button, button_border, button_pressed, full_width_button,
    hover_border, inset_border, menu_button, pressed_border, raised_border, styled_button,
    text_button, update_button_styles,
};
pub use icon::{UiIconAssets, create_ui_rules, spawn_ui_icon};
pub use layout::{
    flex_row, flex_row_auto, root_node, transparent_node, ui_logical_bounds, window_to_ui,
};
pub use panel::{
    INVENTORY_SLOT_GAP, INVENTORY_TRAY_PADDING, PANEL_INSET_BG, PanelOptions, STATUS_TEXT,
    absolute_text_bundle, compact_raised_panel, inventory_tray_row_bundle, panel_bundle,
    panel_bundle_auto, panel_content, panel_title_bar, panel_title_label, spawn_panel,
    spawn_panel_with_title, spawn_panel_with_title_marker,
};
pub use scroll::{
    HorizontalWheelScroll, horizontal_scroll, scroll_container, scroll_content, scroll_dragged,
};
pub use slider::{position_slider_thumb, slider_bundle, slider_fill, slider_knob};
#[cfg(test)]
pub use tab::TAB_PANEL_BG;
pub use tab::{tab_bar, tab_button, tab_content};
pub use text::{default_button_size, default_font_size, localized_text, text};

pub use surface::{
    CONTROL_TEXT, UiSurfacePlugin, input_surface, recessed_surface, update_input_surfaces,
};
