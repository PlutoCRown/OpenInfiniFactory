use super::modal::{DialogButton, DialogComplete, open_dialog, show_message};
use bevy::platform::cell::SyncCell;
use super::panel::PanelVisibility;
use crate::game::ui::components::{ButtonKind, ButtonSkin, ModalDialog};
use crate::shared::i18n::I18n;
use bevy::prelude::*;

/// 每个确认框至多有一个附加选项，由调用方决定该选项的业务含义。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmResult {
    Confirmed,
    Cancelled,
    Extra,
}

/// 确认框显示的正文和按钮。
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
        open_dialog(
            commands,
            super::UiModal::Confirm,
            move |commands, root| self.spawn(commands, root),
            DialogComplete::Confirm(SyncCell::new(Box::new(complete))),
        );
    }

    /// 确认操作靠右排列，附加按钮位于确认和取消之间。
    fn spawn(self, commands: &mut Commands, root: Entity) {
        use ConfirmResult::*;
        commands.entity(root).insert(PanelVisibility::ConfirmDialog);
        let buttons = [
            Some((Confirmed, self.confirm)),
            self.extra.map(|text| (Extra, text)),
            Some((Cancelled, self.cancel)),
        ];
        show_message(
            commands,
            root,
            ModalDialog {
                title: &self.title,
                align_end: true,
            },
            self.message,
            buttons.into_iter().flatten().map(|(choice, label)| {
                let kind = if choice == Confirmed {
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
