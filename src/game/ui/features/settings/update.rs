use crate::shared::i18n::I18n;
use bevy::prelude::*;
use bevy::ui_widgets::SliderValue;
use bevy::window::PrimaryWindow;

use crate::game::ui::components::{ButtonSkin, window_to_ui};
use crate::game::ui::core::{DropdownSurface, UiNavigation};

use crate::shared::config::{ActionKeyName, ConfigChord, ConfigInput, GameConfig};

use super::types::{
    ActiveSettingsSlider, Choice, OpenSettingsDropdown, PendingKeyBind, SettingsAction,
    SettingsDropdownList, SettingsField, SettingsTab, SettingsText, SwitchField, TouchMarginMask,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::debug_http::DebugHttpBridge;

/// 组合键按当前平台和语言显示修饰键。
pub fn localized_chord_display(locale: &I18n, chord: ConfigChord) -> String {
    use crate::shared::config::primary_modifier_label;

    let mut parts = Vec::new();
    if chord.primary_modifier {
        parts.push(primary_modifier_label());
    }
    if chord.shift {
        parts.push(locale.t("input.modifier_shift"));
    }
    if chord.alt {
        parts.push(locale.t("input.modifier_alt"));
    }
    parts.push(chord.key.name());
    parts.join("+")
}

/// 生成鼠标、单键或组合键的显示文案。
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

/// 仅在对应资源或绑定变化时重算设置文本。
pub fn update_settings_text_ui(
    locale: Res<I18n>,
    config: Res<GameConfig>,
    pending_key_bind: Res<PendingKeyBind>,
    #[cfg(not(target_arch = "wasm32"))] bridge: Option<Res<DebugHttpBridge>>,
    active_slider: Res<ActiveSettingsSlider>,
    #[cfg(not(target_arch = "wasm32"))] mut last_port: Local<Option<u16>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut last_size: Local<Option<UVec2>>,
    mut settings_texts: Query<(Ref<SettingsText>, &mut Text)>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let port = bridge.as_ref().map(|bridge| bridge.port);
    #[cfg(not(target_arch = "wasm32"))]
    let bridge_changed = std::mem::replace(&mut *last_port, port) != port;
    #[cfg(target_arch = "wasm32")]
    let bridge_changed = false;

    let size = windows.single().ok().map(|w| w.resolution.physical_size());
    let resized = std::mem::replace(&mut *last_size, size) != size;
    let dirty = locale.is_changed()
        || config.is_changed()
        || pending_key_bind.is_changed()
        || bridge_changed;
    for (binding, mut text) in &mut settings_texts {
        if !dirty
            && !binding.is_added()
            && !(resized
                && matches!(
                    *binding,
                    SettingsText::Value(
                        SettingsField::RenderScale | SettingsField::VirtualControlsMargin
                    )
                ))
            && !(active_slider.is_changed() && matches!(*binding, SettingsText::Value(_)))
        {
            continue;
        }
        let next = match *binding {
            SettingsText::Switch(field) => {
                Choice::Switch(field, field.enabled(&config)).label(&locale)
            }
            SettingsText::Value(field) => {
                field.display(&config, active_slider.preview(field), size)
            }
            SettingsText::Dropdown(group) => group.trigger_label(&locale, &config),
            SettingsText::KeyBinding(key) => {
                let suffix = if pending_key_bind.0 == Some(key) {
                    "...".to_string()
                } else {
                    localized_binding_display(&locale, &config, key)
                };
                format!("{}: {suffix}", locale.t(key.label_key()))
            }
            #[cfg(not(target_arch = "wasm32"))]
            SettingsText::DebugHttp => match port {
                Some(port) => locale.fmt(
                    "settings.debug_http_running",
                    &[("port", &port.to_string())],
                ),
                None => locale.t("button.start_debug_http").to_owned(),
            },
            #[cfg(target_arch = "wasm32")]
            SettingsText::DebugHttp => String::new(),
        };
        text.set_if_neq(Text::new(next));
    }
}

/// 将滑条值绑定到交互预览或已提交配置。
pub fn update_settings_sliders_ui(
    config: Res<GameConfig>,
    active: Res<ActiveSettingsSlider>,
    mut commands: Commands,
    sliders: Query<(Entity, &SettingsField, Ref<SliderValue>)>,
) {
    for (entity, &field, value) in &sliders {
        if !value.is_added() && !config.is_changed() && !active.is_changed() {
            continue;
        }
        let next = active
            .preview(field)
            .map(|p| p * 100.0)
            .unwrap_or_else(|| field.slider().percent(&config));
        if (value.0 - next).abs() > 0.01 {
            commands.entity(entity).insert(SliderValue(next));
        }
    }
}

/// 仅在按住边距滑条时显示两侧蒙版，释放或取消触摸后立即隐藏。
pub(super) fn update_touch_margin_masks(
    config: Res<GameConfig>,
    tab: Res<SettingsTab>,
    pressed: Query<&SettingsField, With<bevy::ui::Pressed>>,
    mut masks: Query<&mut Node, With<TouchMarginMask>>,
) {
    let visible = *tab == SettingsTab::KeyBindings
        && pressed
            .iter()
            .any(|field| *field == SettingsField::VirtualControlsMargin);
    for mut mask in &mut masks {
        crate::game::ui::components::show_if(&mut mask, visible);
        let width = percent(config.virtual_controls_margin * 100.0);
        if visible && mask.width != width {
            mask.width = width;
        }
    }
}

/// 下拉层在布局完成后定位，未取得有效尺寸时保持隐藏。
pub fn update_settings_dropdowns_ui(
    open_dropdown: Res<OpenSettingsDropdown>,
    ui_scale: Res<UiScale>,
    windows: Query<Ref<Window>, With<PrimaryWindow>>,
    mut dropdown_lists: Query<(
        Ref<SettingsDropdownList>,
        &mut Node,
        &mut Visibility,
        &ComputedNode,
    )>,
    triggers: Query<(&ComputedNode, &UiGlobalTransform)>,
) {
    let dirty = open_dropdown.is_changed()
        || ui_scale.is_changed()
        || windows.iter().any(|w| w.is_changed());
    let viewport = windows
        .single()
        .ok()
        .map(|window| window_to_ui(window.size(), &ui_scale))
        .unwrap_or(Vec2::ZERO);
    for (list, mut style, mut visibility, list_node) in &mut dropdown_lists {
        let open = open_dropdown.0 == Some(list.dropdown);
        if !(dirty || list.is_added() || open && *visibility == Visibility::Hidden) {
            continue;
        }
        DropdownSurface::sync(
            open,
            &mut style,
            &mut visibility,
            list_node,
            triggers.get(list.trigger).ok(),
            viewport,
            true,
        );
    }
}

/// 设置页只声明选中状态，外观统一交给公共按钮组件。
pub fn update_settings_tabs_ui(
    navigation: Res<UiNavigation>,
    tab: Res<SettingsTab>,
    mut buttons: Query<(Ref<SettingsAction>, &mut ButtonSkin)>,
) {
    if !navigation.is_settings_open() {
        return;
    }
    let dirty = tab.is_changed() || navigation.is_changed();
    for (action, mut skin) in &mut buttons {
        if !dirty && !action.is_added() {
            continue;
        }
        let selected = match *action {
            SettingsAction::Tab(page) => page == *tab,
            _ => continue,
        };
        if skin.selected != selected {
            skin.selected = selected;
        }
    }
}

/// 首次挂载、切换选项或恢复默认时，让原生控件与实际配置一致。
pub fn sync_settings_choices(
    config: Res<GameConfig>,
    mut commands: Commands,
    segments: Query<(Entity, Ref<Choice>, Has<bevy::ui::Checked>)>,
    switches: Query<(Entity, Ref<SwitchField>, Has<bevy::ui::Checked>)>,
) {
    let mut sync = |entity: Entity, checked: bool, selected: bool| {
        if checked != selected {
            if selected {
                commands.entity(entity).insert(bevy::ui::Checked);
            } else {
                commands.entity(entity).remove::<bevy::ui::Checked>();
            }
        }
    };
    for (entity, choice, checked) in &segments {
        if config.is_changed() || choice.is_added() {
            sync(entity, checked, choice.selected(&config));
        }
    }
    for (entity, field, checked) in &switches {
        if config.is_changed() || field.is_added() {
            sync(entity, checked, field.enabled(&config));
        }
    }
}
