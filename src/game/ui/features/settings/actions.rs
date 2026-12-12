use crate::shared::i18n::I18n;
use bevy::picking::pointer::PointerButton;
use bevy::picking::prelude::PointerRelease;
use bevy::prelude::*;
use bevy::ui_widgets::{Slider, SliderRange, ValueChange};

#[cfg(not(target_arch = "wasm32"))]
use crate::debug_http::start_debug_http_server;
use crate::game::ui::core::runtime::UiNavigation;

use crate::game::ui::core::confirm_dialog::{ConfirmProps, ConfirmResult};
use crate::shared::config::{
    GameConfig, chord_from_input, input_from_buttons, open_config_folder, save_config,
};
use crate::shared::touch_profile::TouchProfile;

use super::types::{
    ActiveSettingsSlider, Choice, OpenSettingsDropdown, PendingKeyBind, SettingsAction,
    SettingsField, SettingsTab, SwitchField,
};

/// 恢复默认值后同步触控缩放和表单交互状态。
fn on_reset_defaults(result: ConfirmResult, world: &mut World) {
    if result != ConfirmResult::Confirmed {
        return;
    }
    let config = GameConfig::default().normalized();
    let scale = world
        .resource::<TouchProfile>()
        .effective_ui_scale(config.ui_scale);
    world.resource_mut::<UiScale>().0 = scale;
    world.resource_mut::<ActiveSettingsSlider>().0 = None;
    world.resource_mut::<OpenSettingsDropdown>().0 = None;
    world.resource_mut::<PendingKeyBind>().0 = None;
    *world.resource_mut::<GameConfig>() = config;
    save_config(world.resource::<GameConfig>());
}

/// 游戏菜单退出时撤销待处理操作，键位绑定成功后统一落盘。
pub fn settings_menu_actions(
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut config: ResMut<GameConfig>,
    mut open_dropdown: ResMut<OpenSettingsDropdown>,
    mut pending_key_bind: ResMut<PendingKeyBind>,
    mut active_slider: ResMut<ActiveSettingsSlider>,
    ui_navigation: Res<UiNavigation>,
) {
    if !ui_navigation.is_settings_open() {
        pending_key_bind.set_if_neq(default());
        open_dropdown.set_if_neq(default());
        active_slider.set_if_neq(default());
        return;
    }
    let Some(action) = pending_key_bind.0 else {
        return;
    };
    if action.is_chord() {
        let Some(chord) = chord_from_input(&keys) else {
            return;
        };
        config.set_chord(action, chord);
    } else {
        let Some(input) = input_from_buttons(&keys, &mouse_buttons) else {
            return;
        };
        if !config.bypass_change_detection().set_input(action, input) {
            return;
        }
        config.set_changed();
    }
    save_config(&config);
    pending_key_bind.0 = None;
}

/// 滑动结束和单击轨道松开共用提交路径，避免同一次操作写入两次。
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct SliderEdit<'w> {
    active: ResMut<'w, ActiveSettingsSlider>,
    ui_scale: ResMut<'w, UiScale>,
    config: ResMut<'w, GameConfig>,
    touch: Res<'w, TouchProfile>,
}

impl SliderEdit<'_> {
    /// 实时字段立即写入，影响布局和物理的字段仅在确认后生效。
    fn apply(&mut self, commit: bool) {
        let Some((field, progress)) = self.active.0 else {
            return;
        };
        if commit || field.live() {
            let value = field.slider().apply(&mut self.config, progress);
            if field == SettingsField::UiScale {
                self.ui_scale.0 = self.touch.effective_ui_scale(value);
            }
        }
        if commit {
            save_config(&self.config);
            self.active.0 = None;
        }
    }
}

/// 使用原生滑条的取值范围换算当前预览进度。
pub(super) fn settings_slider_changed(
    change: On<ValueChange<f32>>,
    sliders: Query<(&SettingsField, &SliderRange)>,
    mut edit: SliderEdit,
) {
    if let Ok((field, range)) = sliders.get(change.source) {
        edit.active.0 = Some((*field, range.thumb_position(change.value).clamp(0., 1.)));
        edit.apply(change.is_final);
    }
}

/// 单击轨道没有最终值事件，松开主键时补交尚存的预览。
pub(super) fn settings_slider_released(
    release: On<PointerRelease>,
    sliders: Query<(), With<Slider>>,
    mut edit: SliderEdit,
) {
    if release.button == PointerButton::Primary && sliders.contains(release.entity) {
        edit.apply(true);
    }
}

/// 根据动作更新配置、打开对应页面或等待按键输入。
pub(super) fn dispatch_settings_actions(
    locale: Res<I18n>,
    mut actions: MessageReader<SettingsAction>,
    mut config: ResMut<GameConfig>,
    mut settings_tab: ResMut<SettingsTab>,
    mut open_dropdown: ResMut<OpenSettingsDropdown>,
    mut pending_key_bind: ResMut<PendingKeyBind>,
    mut commands: Commands,
) {
    for &action in actions.read() {
        use SettingsAction::*;
        match action {
            Tab(tab) => {
                *settings_tab = tab;
                open_dropdown.0 = None;
            }
            ToggleDropdown(dropdown) => {
                open_dropdown.0 = (open_dropdown.0 != Some(dropdown)).then_some(dropdown);
            }
            Bind(key) => pending_key_bind.0 = Some(key),
            OpenVirtualLayout => {
                commands
                    .queue(crate::game::ui::features::virtual_remote::open_virtual_layout_editor);
            }
            ResetDefaults => {
                let props = ConfirmProps::new(
                    &locale,
                    "confirm.reset_defaults",
                    "button.confirm_reset_defaults",
                    None,
                );
                props.open(&mut commands, on_reset_defaults);
            }
            OpenFolder => open_config_folder(),
            StartDebugHttp => {
                #[cfg(not(target_arch = "wasm32"))]
                commands.queue(start_debug_http_server(
                    crate::shared::launch::DEFAULT_DEBUG_HTTP_PORT,
                ));
            }
            Choose(choice) => {
                choice.apply(&mut config);
                open_dropdown.0 = None;
                save_config(&config);
            }
        }
    }
}

/// 将原生分段和开关的变更送入现有设置提交与保存流程。
pub(super) fn settings_choice_changed(
    change: On<ValueChange<bool>>,
    navigation: Res<UiNavigation>,
    segments: Query<&Choice>,
    switches: Query<&SwitchField>,
    mut actions: MessageWriter<SettingsAction>,
) {
    if !navigation.is_settings_open() || navigation.modal().is_some() {
        return;
    }
    let choice = if let Ok(&field) = switches.get(change.source) {
        Choice::Switch(field, change.value)
    } else if let Ok(&choice) = segments.get(change.source)
        && change.value
    {
        choice
    } else {
        return;
    };
    actions.write(SettingsAction::Choose(choice));
}
