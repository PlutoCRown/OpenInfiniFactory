use super::UiModal;
use super::confirm_dialog::ConfirmResult::{Cancelled, Confirmed};
use super::modal::{DialogButton, DialogComplete, DialogState, open_dialog};
use bevy::platform::cell::SyncCell;
use crate::game::ui::components::{
    ModalDialog, default_button_size, form::single_line_input, input_surface,
};
use crate::shared::i18n::I18n;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input_focus::AutoFocus;
use bevy::prelude::*;
use bevy::text::EditableText;

/// 输入框绑定所属弹窗，键盘和鼠标沿用同一实例校验。
#[derive(Component)]
pub(crate) struct TextPromptInput(pub(super) Entity);

/// 存档命名与导出共用单行编辑器，只提交非空名称。
pub(crate) fn request_name(
    locale: &I18n,
    commands: &mut Commands,
    title: &'static str,
    default_name: &str,
    submit: impl FnOnce(&mut World, String) + Send + 'static,
) {
    let title = locale.t(title).to_owned();
    let cancel = locale.t("button.cancel").to_owned();
    let confirm = locale.t("button.confirm").to_owned();
    let initial: String = default_name.chars().take(24).collect();
    open_dialog(
        commands,
        UiModal::TextPrompt,
        move |commands, root| {
            commands.entity(root).with_children(|panel| {
                ModalDialog {
                    title: &title,
                    align_end: false,
                }
                .render(
                    panel,
                    34.,
                    |content| {
                        content
                            .spawn(input_surface(Node {
                                width: px(475),
                                max_width: percent(100),
                                min_height: px(default_button_size(38.)),
                                padding: UiRect::axes(px(12), px(6)),
                                border: UiRect::all(px(1)),
                                align_items: AlignItems::Center,
                                overflow: Overflow::clip(),
                                ..default()
                            }))
                            .with_child((
                                single_line_input(initial, 16., default()),
                                AutoFocus,
                                TextPromptInput(root),
                            ));
                    },
                    [
                        (DialogButton(root, Cancelled), cancel, false),
                        (DialogButton(root, Confirmed), confirm, false),
                    ],
                );
            });
        },
        DialogComplete::Text(SyncCell::new(Box::new(move |choice, value, world| {
            let name = value.trim();
            if choice == Confirmed && !name.is_empty() {
                submit(world, name.to_owned());
            }
        }))),
    );
}

/// 输入法组合时保留按键给候选词，确认优先于同帧取消。
pub(crate) fn text_prompt_hotkeys(
    mut state: ResMut<DialogState>,
    mut keyboard: MessageReader<KeyboardInput>,
    inputs: Query<(&TextPromptInput, &EditableText)>,
) {
    let Ok((owner, input)) = inputs.single() else {
        keyboard.clear();
        return;
    };
    if input.is_composing() {
        keyboard.clear();
        return;
    }
    let mut choice = None;
    for event in keyboard.read().filter(|e| e.state == ButtonState::Pressed) {
        match event.logical_key {
            Key::Enter => choice = Some(Confirmed),
            Key::Escape if choice.is_none() => choice = Some(Cancelled),
            _ => {}
        }
    }
    if let Some(result) = choice {
        state.choose(owner.0, result);
    }
}

/// Android 的默认隐藏只处理隐式键盘，关闭命名框时还需收起显式键盘。
#[cfg(target_os = "android")]
pub(crate) fn dismiss_keyboard(
    mut closed: RemovedComponents<TextPromptInput>,
    nav: Res<super::UiNavigation>,
) {
    if closed.read().next().is_some()
        && !nav.prompt_open()
        && let Some(app) = bevy::android::ANDROID_APP.get()
    {
        app.hide_soft_input(false);
    }
}
