use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use bevy::ui_widgets::{Slider, SliderValue};
use bevy::window::PrimaryWindow;

use crate::game::ui::access::UiContext;
use crate::game::ui::components::{
    BUTTON_BG, BUTTON_HOVER_BG, BUTTON_PRESSED_BG, hover_border, pressed_border, raised_border,
    ui_logical_bounds,
};
use crate::game::ui::core::runtime::UiNavigation;
use crate::game::ui::types::KeyBindingButton;
use crate::shared::config::{ActionKeyName, ConfigChord, ConfigInput, GameConfig};

use super::types::{
    ActiveSettingsSlider, OpenSettingsDropdown, PendingKeyBind, SettingsAction,
    SettingsDropdownLabel, SettingsDropdownList, SettingsSliderFill, SettingsSliderKnob,
    SettingsTab, SettingsText, SettingsTextKind, SettingsValueText,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::debug_http::DebugHttpBridge;

pub fn localized_chord_display(chord: ConfigChord) -> String {
    use crate::game::ui::access::i18n;
    use crate::shared::config::primary_modifier_label;

    let mut parts = Vec::new();
    if chord.primary_modifier {
        parts.push(primary_modifier_label().to_string());
    }
    if chord.shift {
        parts.push(i18n.t("input.modifier_shift"));
    }
    if chord.alt {
        parts.push(i18n.t("input.modifier_alt"));
    }
    parts.push(chord.key.name().to_string());
    parts.join("+")
}

pub fn localized_binding_display(config: &GameConfig, action: ActionKeyName) -> String {
    use crate::game::ui::access::i18n;

    if action.is_chord() {
        return localized_chord_display(config.chord(action));
    }
    match config.input(action) {
        ConfigInput::MouseLeft => i18n.t("input.mouse_left"),
        ConfigInput::MouseRight => i18n.t("input.mouse_right"),
        ConfigInput::MouseMiddle => i18n.t("input.mouse_middle"),
        ConfigInput::Key(key) => key.name().to_string(),
    }
}

pub fn update_settings_text_ui(
    ui_context: UiContext,
    ui_navigation: Res<UiNavigation>,
    config: Res<GameConfig>,
    pending_key_bind: Res<PendingKeyBind>,
    #[cfg(not(target_arch = "wasm32"))] bridge: Option<Res<DebugHttpBridge>>,
    mut primed: Local<bool>,
    mut last_bridge: Local<bool>,
    mut settings_texts: Query<(&SettingsText, Option<&ChildOf>, &mut Text)>,
    added: Query<(), Added<SettingsText>>,
    key_buttons: Query<&KeyBindingButton>,
) {
    let _ui_scope = ui_context.enter();
    use crate::game::ui::access::i18n;

    if !ui_navigation.is_settings_open() {
        *primed = false;
        return;
    }

    #[cfg(not(target_arch = "wasm32"))]
    let bridge_running = bridge.is_some();
    #[cfg(target_arch = "wasm32")]
    let bridge_running = false;
    #[cfg(not(target_arch = "wasm32"))]
    let bridge_changed =
        bridge_running != *last_bridge || bridge.as_ref().is_some_and(|b| b.is_changed());
    #[cfg(target_arch = "wasm32")]
    let bridge_changed = false;
    *last_bridge = bridge_running;

    let dirty = !*primed
        || config.is_changed()
        || pending_key_bind.is_changed()
        || bridge_changed
        || !added.is_empty();
    if !dirty {
        return;
    }
    *primed = true;

    for (settings_text, parent, mut text) in &mut settings_texts {
        let next = match settings_text.0 {
            SettingsTextKind::KeyBinding => {
                let Some(parent) = parent else {
                    continue;
                };
                let Ok(button) = key_buttons.get(parent.parent()) else {
                    continue;
                };
                let suffix = pending_key_bind
                    .0
                    .filter(|pending| *pending == button.0)
                    .map(|_| "...".to_string())
                    .unwrap_or_else(|| localized_binding_display(&config, button.0));
                format!("{}: {suffix}", i18n.t(button.0.label_key()))
            }
            SettingsTextKind::DebugHttp => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    if let Some(bridge) = bridge.as_ref() {
                        let port = bridge.port.to_string();
                        i18n.fmt("settings.debug_http_running", &[("port", port.as_str())])
                    } else {
                        i18n.t("button.start_debug_http")
                    }
                }
                #[cfg(target_arch = "wasm32")]
                {
                    String::new()
                }
            }
        };
        if text.0 != next {
            text.0 = next;
        }
    }
}

pub fn update_settings_sliders_ui(
    ui_navigation: Res<UiNavigation>,
    settings: Res<GameConfig>,
    active_slider: Res<ActiveSettingsSlider>,
    mut primed: Local<bool>,
    mut slider_fills: Query<
        (&SettingsSliderFill, &mut Node),
        (Without<SettingsSliderKnob>, Without<SettingsDropdownList>),
    >,
    mut slider_knobs: Query<
        (&SettingsSliderKnob, &mut Node),
        (Without<SettingsSliderFill>, Without<SettingsDropdownList>),
    >,
    slider_values: Query<(Entity, &SettingsAction, &SliderValue), With<Slider>>,
    added: Query<(), Added<SettingsSliderFill>>,
    mut commands: Commands,
) {
    if !ui_navigation.is_settings_open() {
        *primed = false;
        return;
    }
    let dirty =
        !*primed || settings.is_changed() || active_slider.is_changed() || !added.is_empty();
    if !dirty {
        return;
    }
    *primed = true;

    for (entity, action, value) in &slider_values {
        if let SettingsAction::Field(field) = *action {
            let next_value = active_slider
                .preview(field)
                .map(|percent| percent * 100.0)
                .unwrap_or_else(|| field.percent(&settings));
            if (value.0 - next_value).abs() > 0.01 {
                commands.entity(entity).insert(SliderValue(next_value));
            }
        }
    }

    for (fill, mut style) in &mut slider_fills {
        let percent = active_slider
            .preview(fill.0)
            .map(|percent| percent * 100.0)
            .unwrap_or_else(|| fill.0.percent(&settings));
        let next = Val::Percent(percent);
        if style.width != next {
            style.width = next;
        }
    }

    for (knob, mut style) in &mut slider_knobs {
        let percent = active_slider
            .preview(knob.0)
            .map(|percent| percent * 100.0)
            .unwrap_or_else(|| knob.0.percent(&settings));
        let next = Val::Percent(percent);
        if style.left != next {
            style.left = next;
        }
    }
}

pub fn update_settings_dropdowns_ui(
    ui_context: UiContext,
    ui_navigation: Res<UiNavigation>,
    config: Res<GameConfig>,
    active_slider: Res<ActiveSettingsSlider>,
    open_dropdown: Res<OpenSettingsDropdown>,
    ui_scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    changed_windows: Query<(), (With<PrimaryWindow>, Changed<Window>)>,
    mut primed: Local<bool>,
    mut texts: ParamSet<(
        Query<
            (&SettingsDropdownLabel, &mut Text),
            (Without<SettingsText>, Without<SettingsValueText>),
        >,
        Query<
            (&SettingsValueText, &mut Text),
            (Without<SettingsText>, Without<SettingsDropdownLabel>),
        >,
    )>,
    mut dropdown_lists: Query<
        (
            &SettingsDropdownList,
            &mut Node,
            &mut Visibility,
            &ComputedNode,
        ),
        (Without<SettingsSliderFill>, Without<SettingsSliderKnob>),
    >,
    triggers: Query<(&SettingsAction, &ComputedNode, &UiGlobalTransform), With<Button>>,
    added_labels: Query<(), Added<SettingsDropdownLabel>>,
    added_values: Query<(), Added<SettingsValueText>>,
) {
    let _ui_scope = ui_context.enter();
    if !ui_navigation.is_settings_open() {
        *primed = false;
        return;
    }

    let labels_dirty = !*primed || config.is_changed() || !added_labels.is_empty();
    let values_dirty =
        !*primed || config.is_changed() || active_slider.is_changed() || !added_values.is_empty();
    let placement_pending = dropdown_lists.iter().any(|(list, _, visibility, _)| {
        open_dropdown.0 == Some(list.0) && *visibility == Visibility::Hidden
    });
    let lists_dirty =
        !*primed || open_dropdown.is_changed() || !changed_windows.is_empty() || placement_pending;
    if !labels_dirty && !values_dirty && !lists_dirty {
        return;
    }
    *primed = true;

    if labels_dirty {
        for (label, mut text) in &mut texts.p0() {
            let next = label.0.trigger_label(&config);
            if text.0 != next {
                text.0 = next;
            }
        }
    }

    if values_dirty {
        for (value, mut text) in &mut texts.p1() {
            let next = value.0.display(&config, active_slider.preview(value.0));
            if text.0 != next {
                text.0 = next;
            }
        }
    }

    if !lists_dirty {
        return;
    }

    let viewport = windows
        .single()
        .ok()
        .map(|window| Vec2::new(window.width(), window.height()) / ui_scale.0.max(0.01))
        .unwrap_or(Vec2::ZERO);
    for (list, mut style, mut visibility, list_node) in &mut dropdown_lists {
        let open = open_dropdown.0 == Some(list.0);
        let was_closed = style.display == Display::None;
        let next = if open { Display::Flex } else { Display::None };
        if style.display != next {
            style.display = next;
        }
        if !open {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        if was_closed || list_node.is_empty() || list_node.size().y <= 1.0 {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        if let Some((left, top, width)) = dropdown_position(
            SettingsAction::ToggleDropdown(list.0),
            &triggers,
            list_node,
            viewport,
        ) {
            style.left = Val::Px(left);
            style.top = Val::Px(top);
            style.width = Val::Px(width);
            visibility.set_if_neq(Visibility::Visible);
        }
    }
}

fn dropdown_position(
    target: SettingsAction,
    triggers: &Query<(&SettingsAction, &ComputedNode, &UiGlobalTransform), With<Button>>,
    list_node: &ComputedNode,
    viewport: Vec2,
) -> Option<(f32, f32, f32)> {
    let (_, trigger_node, transform) = triggers
        .iter()
        .find(|(action, node, _)| **action == target && !node.is_empty())?;
    let trigger = ui_logical_bounds(trigger_node, transform);
    let list_size = list_node.size() * list_node.inverse_scale_factor();
    let trigger_width = (trigger.max.x - trigger.min.x).max(120.0);
    let below = trigger.max.y + 8.0;
    let above = trigger.min.y - list_size.y - 8.0;
    let top = if below + list_size.y <= viewport.y - 12.0 || above < 12.0 {
        below
    } else {
        above.max(12.0)
    };
    let top = top.clamp(12.0, (viewport.y - list_size.y - 12.0).max(12.0));
    let left = trigger
        .min
        .x
        .clamp(12.0, (viewport.x - trigger_width - 12.0).max(12.0));
    Some((left, top, trigger_width))
}

/// 设置按钮根据业务选择和内置悬停状态定向更新。
pub fn update_settings_tabs_ui(
    ui_navigation: Res<UiNavigation>,
    settings_tab: Res<SettingsTab>,
    config: Res<GameConfig>,
    mut tab_buttons: Query<
        (
            &SettingsAction,
            Ref<Hovered>,
            Has<Pressed>,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<Button>,
    >,
) {
    if !ui_navigation.is_settings_open() {
        return;
    }
    let full_refresh =
        settings_tab.is_changed() || config.is_changed() || ui_navigation.is_changed();
    for (action, hovered, pressed, mut background, mut border) in &mut tab_buttons {
        if !full_refresh
            && !hovered.is_changed()
            && !background.is_changed()
            && !border.is_changed()
        {
            continue;
        }
        let selected = action.tab_selected(*settings_tab) || action.radio_selected(&config);
        let (next_background, next_border) = if selected {
            (BUTTON_BG, pressed_border())
        } else if pressed {
            (BUTTON_PRESSED_BG, pressed_border())
        } else if hovered.get() {
            (BUTTON_HOVER_BG, hover_border())
        } else {
            (BUTTON_BG, raised_border())
        };
        background.set_if_neq(next_background.into());
        border.set_if_neq(next_border);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::state::UiPanelId;
    use crate::game::ui::components::{menu_button, update_button_styles};
    use crate::game::ui::core::UiPanelContext;

    /// 松开原生按钮后，选中页签保持选中边框，普通按钮恢复悬停外观。
    #[test]
    fn release_preserves_selected_tab_style() {
        let mut app = App::new();
        let mut navigation = UiNavigation::default();
        navigation.open(UiPanelId::Settings, UiPanelContext::SettingsFromStartMenu);
        app.insert_resource(navigation)
            .init_resource::<SettingsTab>()
            .init_resource::<GameConfig>()
            .add_systems(
                Update,
                (update_button_styles, update_settings_tabs_ui).chain(),
            );
        let selected = app
            .world_mut()
            .spawn((menu_button(34.0), SettingsAction::TabGameplay))
            .insert(Hovered(true))
            .id();
        let normal = app
            .world_mut()
            .spawn((menu_button(34.0), SettingsAction::ResetDefaults))
            .insert(Hovered(true))
            .id();
        app.update();
        for entity in [selected, normal] {
            app.world_mut().entity_mut(entity).insert(Pressed);
        }
        app.update();
        assert_eq!(
            app.world().get::<BackgroundColor>(normal).unwrap().0,
            BUTTON_PRESSED_BG
        );
        for entity in [selected, normal] {
            app.world_mut().entity_mut(entity).remove::<Pressed>();
        }
        app.update();
        assert_eq!(
            *app.world().get::<BorderColor>(selected).unwrap(),
            pressed_border()
        );
        assert_eq!(
            *app.world().get::<BorderColor>(normal).unwrap(),
            hover_border()
        );
        app.world_mut().clear_trackers();
        app.update();
        assert!(
            !app.world()
                .entity(selected)
                .get_ref::<BorderColor>()
                .unwrap()
                .is_changed()
        );
    }
}
