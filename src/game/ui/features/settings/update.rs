use crate::shared::i18n::I18n;
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use bevy::ui_widgets::{Slider, SliderValue};
use bevy::window::PrimaryWindow;

use crate::game::ui::components::{ButtonSkin, position_slider_thumb, ui_logical_bounds};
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

pub fn localized_chord_display(locale: &I18n, chord: ConfigChord) -> String {
    use crate::shared::config::primary_modifier_label;

    let mut parts = Vec::new();
    if chord.primary_modifier {
        parts.push(primary_modifier_label().to_string());
    }
    if chord.shift {
        parts.push(locale.t("input.modifier_shift").to_owned());
    }
    if chord.alt {
        parts.push(locale.t("input.modifier_alt").to_owned());
    }
    parts.push(chord.key.name().to_string());
    parts.join("+")
}

pub fn localized_binding_display(
    locale: &I18n,
    config: &GameConfig,
    action: ActionKeyName,
) -> String {
    if action.is_chord() {
        return localized_chord_display(locale, config.chord(action));
    }
    match config.input(action) {
        ConfigInput::MouseLeft => locale.t("input.mouse_left").to_owned(),
        ConfigInput::MouseRight => locale.t("input.mouse_right").to_owned(),
        ConfigInput::MouseMiddle => locale.t("input.mouse_middle").to_owned(),
        ConfigInput::Key(key) => key.name().to_string(),
    }
}

pub fn update_settings_text_ui(
    locale: Res<I18n>,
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

    let dirty = locale.is_changed()
        || !*primed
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
                    .unwrap_or_else(|| localized_binding_display(&locale, &config, button.0));
                format!("{}: {suffix}", locale.t(button.0.label_key()).to_owned())
            }
            SettingsTextKind::DebugHttp => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    if let Some(bridge) = bridge.as_ref() {
                        let port = bridge.port.to_string();
                        locale.fmt("settings.debug_http_running", &[("port", port.as_str())])
                    } else {
                        locale.t("button.start_debug_http").to_owned()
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
        position_slider_thumb(&mut style, percent);
    }
}

pub fn update_settings_dropdowns_ui(
    locale: Res<I18n>,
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
    if !ui_navigation.is_settings_open() {
        *primed = false;
        return;
    }

    let labels_dirty =
        locale.is_changed() || !*primed || config.is_changed() || !added_labels.is_empty();
    let values_dirty = locale.is_changed()
        || !*primed
        || config.is_changed()
        || active_slider.is_changed()
        || !added_values.is_empty();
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
            let next = label.0.trigger_label(&locale, &config);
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

/// 设置页只声明选中状态，外观统一交给公共按钮组件。
pub fn update_settings_tabs_ui(
    navigation: Res<UiNavigation>,
    tab: Res<SettingsTab>,
    config: Res<GameConfig>,
    mut buttons: Query<(&SettingsAction, &mut ButtonSkin)>,
) {
    if !navigation.is_settings_open() {
        return;
    }
    for (action, mut skin) in &mut buttons {
        skin.set_if_neq(ButtonSkin {
            tab: action.is_tab(),
            selected: action.tab_selected(*tab) || action.radio_selected(&config),
            ..default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::state::UiPanelId;
    use crate::game::ui::components::{
        BUTTON_PRESSED_BG, TAB_PANEL_BG, hover_border, menu_button, tab_button,
        update_button_styles,
    };
    use crate::game::ui::core::UiPanelContext;
    use bevy::picking::hover::Hovered;
    use bevy::ui::Pressed;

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
                (update_settings_tabs_ui, update_button_styles).chain(),
            );
        let selected = app
            .world_mut()
            .spawn((tab_button(Node::default()), SettingsAction::TabGameplay))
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
            app.world()
                .get::<crate::game::ui::components::FaceColor>(normal)
                .unwrap()
                .0,
            BUTTON_PRESSED_BG
        );
        for entity in [selected, normal] {
            app.world_mut().entity_mut(entity).remove::<Pressed>();
        }
        app.update();
        assert!(app.world().get::<ButtonSkin>(selected).unwrap().selected);
        assert_eq!(
            app.world()
                .get::<crate::game::ui::components::FaceColor>(selected)
                .unwrap()
                .0,
            TAB_PANEL_BG
        );
        assert_eq!(
            app.world().get::<BorderColor>(selected).unwrap().bottom,
            TAB_PANEL_BG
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
        let join = app.world().get::<Children>(selected).unwrap()[0];
        assert_eq!(
            app.world().get::<Visibility>(join),
            Some(&Visibility::Inherited)
        );
        assert!(app.world().get::<BoxShadow>(selected).unwrap().0.is_empty());
        *app.world_mut().resource_mut::<SettingsTab>() = SettingsTab::Graphics;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(join),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            *app.world().get::<BorderColor>(selected).unwrap(),
            BorderColor::all(Color::NONE)
        );
    }
}
