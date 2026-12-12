use super::modal::{DialogButton, DialogComplete, DialogState, open_dialog, show_message};
use super::panel::PanelVisibility;
use crate::game::ui::components::{
    ButtonKind, ButtonSkin, CONTROL_TEXT, ModalDialog, inset_border, text,
};
use crate::shared::i18n::I18n;
use bevy::platform::cell::SyncCell;
use bevy::prelude::*;
use bevy::ui::Checked;
use bevy::ui_widgets::{Checkbox, ValueChange};

/// 每个确认框至多有一个附加选项，由调用方决定该选项的业务含义。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmResult {
    Confirmed,
    Cancelled,
    Extra,
}

/// 勾选时替换提示和主按钮，实际选择随弹窗结果一并提交。
#[derive(Clone)]
pub struct ConfirmOption {
    pub label: String,
    pub message: String,
    pub confirm: String,
}

/// 确认框显示的正文和按钮。
#[derive(Clone)]
pub struct ConfirmProps {
    title: String,
    pub message: String,
    confirm: String,
    cancel: String,
    extra: Option<String>,
}

impl ConfirmProps {
    /// 所有确认框使用相同的标题和取消操作。
    pub fn new(
        locale: &I18n,
        message: &'static str,
        confirm: &'static str,
        extra: Option<&'static str>,
    ) -> Self {
        let label = |key| locale.t(key).to_owned();
        Self {
            title: label("confirm.title"),
            message: label(message),
            confirm: label(confirm),
            cancel: label("button.cancel"),
            extra: extra.map(label),
        }
    }

    /// 结果只交给发起本次确认的操作。
    pub fn open(
        self,
        commands: &mut Commands,
        complete: impl FnOnce(ConfirmResult, &mut World) + Send + 'static,
    ) {
        self.open_with_option(commands, None, move |result, _, world| {
            complete(result, world)
        });
    }

    /// 可选的复选框每次打开都从未勾选开始。
    pub fn open_with_option(
        self,
        commands: &mut Commands,
        option: Option<ConfirmOption>,
        complete: impl FnOnce(ConfirmResult, bool, &mut World) + Send + 'static,
    ) {
        open_dialog(
            commands,
            super::UiModal::Confirm,
            move |commands, root| self.spawn(commands, root, option, false),
            DialogComplete::Confirm(SyncCell::new(Box::new(complete))),
        );
    }

    /// 确认操作靠右排列，附加按钮位于确认和取消之间。
    fn spawn(
        self,
        commands: &mut Commands,
        root: Entity,
        option: Option<ConfirmOption>,
        checked: bool,
    ) {
        use ConfirmResult::*;
        commands.entity(root).insert(PanelVisibility::ConfirmDialog);
        let active = option.as_ref().filter(|_| checked);
        let message = active.map_or(&self.message, |o| &o.message).clone();
        let confirm = active.map_or(&self.confirm, |o| &o.confirm).clone();
        let buttons = [
            Some((Confirmed, confirm)),
            self.extra.clone().map(|text| (Extra, text)),
            Some((Cancelled, self.cancel.clone())),
        ];
        let option_is_destructive = option.is_some() && !checked;
        let title = self.title.clone();
        show_message(
            commands,
            root,
            ModalDialog {
                title: &title,
                align_end: true,
            },
            message,
            |body| {
                let Some(option) = option else { return };
                let mut row = body.spawn(confirm_checkbox(&option.label, checked));
                if checked {
                    row.insert(Checked);
                }
                row.observe(
                    move |event: On<ValueChange<bool>>,
                          mut state: ResMut<DialogState>,
                          mut commands: Commands| {
                        if state.set_checked(root, event.value) {
                            self.clone().spawn(
                                &mut commands,
                                root,
                                Some(option.clone()),
                                event.value,
                            );
                        }
                    },
                );
            },
            buttons.into_iter().flatten().map(|(choice, label)| {
                let kind = if choice == Confirmed && option_is_destructive {
                    ButtonKind::Destructive
                } else if choice == Confirmed {
                    ButtonKind::Positive
                } else {
                    ButtonKind::Standard
                };
                (
                    (DialogButton(root, choice), ButtonSkin { kind, ..default() }),
                    label,
                    false,
                )
            }),
        );
    }
}

/// 整行响应复选，使用边框画勾以兼容不含勾号字形的字体。
fn confirm_checkbox(label: &str, checked: bool) -> impl Bundle + use<> {
    let fill = if checked {
        Color::srgb_u8(32, 103, 95)
    } else {
        Color::WHITE
    };
    (
        Checkbox,
        Node {
            align_self: AlignSelf::Center,
            align_items: AlignItems::Center,
            column_gap: px(9),
            min_height: px(32),
            flex_shrink: 0.,
            ..default()
        },
        children![
            (
                Node {
                    width: px(21),
                    height: px(21),
                    flex_shrink: 0.,
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(3)),
                    ..default()
                },
                inset_border(),
                BackgroundColor(fill),
                Pickable::IGNORE,
                children![(
                    Node {
                        display: if checked {
                            Display::Flex
                        } else {
                            Display::None
                        },
                        left: px(6),
                        top: px(2),
                        width: px(7),
                        height: px(12),
                        border: UiRect {
                            right: px(2),
                            bottom: px(2),
                            ..default()
                        },
                        ..default()
                    },
                    UiTransform::from_rotation(Rot2::degrees(45.)),
                    BorderColor::all(Color::WHITE),
                    Pickable::IGNORE,
                )],
            ),
            (text(label.to_owned(), 15., CONTROL_TEXT), Pickable::IGNORE),
        ],
    )
}
