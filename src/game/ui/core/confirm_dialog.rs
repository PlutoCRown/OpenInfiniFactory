use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use crate::game::ui::components::{
    STATUS_TEXT, auto_width_button, panel_bundle_auto, panel_content, panel_title_bar,
    panel_title_label, text,
};
use crate::game::ui::core::host::{UiAction, UiActionKind, UiInstanceId};
use crate::game::ui::core::panel::PanelVisibility;
use crate::game::ui::core::text_input::primary_click;

#[derive(Component)]
pub struct ConfirmTitleText;

#[derive(Component)]
pub struct ConfirmMessageText;

/// Which physical button was pressed — not a business outcome.
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfirmButtonId {
    Confirm,
    Extra,
    Cancel,
}

#[derive(Clone)]
pub struct ConfirmExtraButton {
    pub text: String,
    pub tag: u32,
}

#[derive(Clone)]
pub struct ConfirmProps {
    pub title: String,
    pub message: String,
    pub confirm_text: String,
    pub cancel_text: String,
    pub extra: Option<ConfirmExtraButton>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmResult {
    Confirmed,
    Cancelled,
    Extra(u32),
}

#[derive(Resource, Default)]
pub struct ConfirmDialogState {
    open: bool,
    pub title: String,
    pub message: String,
    pub confirm_text: String,
    pub cancel_text: String,
    pub extra: Option<ConfirmExtraButton>,
    result: Option<ConfirmResult>,
}

impl ConfirmDialogState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn reset_for_open(&mut self, spec: ConfirmProps) {
        self.open = true;
        self.title = spec.title;
        self.message = spec.message;
        self.confirm_text = spec.confirm_text;
        self.cancel_text = spec.cancel_text;
        self.extra = spec.extra;
        self.result = None;
    }

    pub fn resolve(&mut self, button: ConfirmButtonId) {
        if !self.open {
            return;
        }
        self.result = Some(match button {
            ConfirmButtonId::Confirm => ConfirmResult::Confirmed,
            ConfirmButtonId::Cancel => ConfirmResult::Cancelled,
            ConfirmButtonId::Extra => {
                ConfirmResult::Extra(self.extra.as_ref().map(|extra| extra.tag).unwrap_or(0))
            }
        });
        self.open = false;
    }

    pub fn take_result(&mut self) -> Option<ConfirmResult> {
        self.result.take()
    }
}

/// 按需生成确认对话框实体
pub fn spawn_confirm_dialog(root: &mut ChildSpawnerCommands, instance: UiInstanceId) -> Entity {
    root.spawn((
        panel_bundle_auto(),
        GlobalZIndex(0),
        PanelVisibility::ConfirmDialog,
        children![
            (
                panel_title_bar(),
                children![(panel_title_label(""), ConfirmTitleText)]
            ),
            (
                panel_content(),
                children![
                    (
                        text("", 15.0, STATUS_TEXT),
                        TextLayout::justify(Justify::Center),
                        Node {
                            width: Val::Auto,
                            max_width: Val::Px(520.0),
                            min_height: Val::ZERO,
                            overflow: Overflow::scroll_y(),
                            align_self: AlignSelf::Center,
                            ..default()
                        },
                        ConfirmMessageText,
                    ),
                    (
                        Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::FlexEnd,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(8.0),
                            ..default()
                        },
                        children![
                            (
                                auto_width_button(34.0),
                                instance,
                                ConfirmButtonId::Confirm,
                                crate::game::ui::components::ButtonSkin {
                                    kind: crate::game::ui::components::ButtonKind::Positive,
                                    ..default()
                                },
                                children![(text("", 15.0, Color::WHITE), TextLayout::no_wrap())]
                            ),
                            (
                                auto_width_button(34.0),
                                instance,
                                ConfirmButtonId::Extra,
                                children![(text("", 15.0, Color::WHITE), TextLayout::no_wrap())]
                            ),
                            (
                                auto_width_button(34.0),
                                instance,
                                ConfirmButtonId::Cancel,
                                children![(text("", 15.0, Color::WHITE), TextLayout::no_wrap())]
                            ),
                        ]
                    ),
                ]
            ),
        ],
    ))
    .id()
}

pub fn emit_confirm_dialog_actions(
    mut click: On<PointerClick>,
    mut actions: MessageWriter<UiAction>,
    buttons: Query<(&ConfirmButtonId, &UiInstanceId)>,
) {
    if !primary_click(&mut click) {
        return;
    }
    let Ok((&button, &instance)) = buttons.get(click.entity) else {
        return;
    };
    click.propagate(false);
    actions.write(UiAction {
        instance,
        kind: UiActionKind::ConfirmDialog(button),
    });
}

pub fn update_confirm_dialog_ui(
    dialog: Res<ConfirmDialogState>,
    mut texts: ParamSet<(
        Query<&mut Text, With<ConfirmTitleText>>,
        Query<&mut Text, With<ConfirmMessageText>>,
        Query<&mut Text, (Without<ConfirmTitleText>, Without<ConfirmMessageText>)>,
    )>,
    mut action_buttons: Query<(&ConfirmButtonId, &mut Node, &Children), With<Button>>,
) {
    if !dialog.is_open() {
        return;
    }
    if !dialog.is_changed() {
        return;
    }

    for mut text in &mut texts.p0() {
        text.0 = dialog.title.clone();
    }
    for mut text in &mut texts.p1() {
        text.0 = dialog.message.clone();
    }

    let mut button_labels = Vec::new();
    for (button, mut node, children) in &mut action_buttons {
        let (visible, label) = match button {
            ConfirmButtonId::Confirm => (true, dialog.confirm_text.clone()),
            ConfirmButtonId::Cancel => (!dialog.cancel_text.is_empty(), dialog.cancel_text.clone()),
            ConfirmButtonId::Extra => dialog
                .extra
                .as_ref()
                .map(|extra| (true, extra.text.clone()))
                .unwrap_or((false, String::new())),
        };
        let next = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != next {
            node.display = next;
        }
        button_labels.push((children.iter().collect::<Vec<_>>(), label));
    }
    for (children, label) in button_labels {
        for child in children {
            if let Ok(mut text) = texts.p2().get_mut(child) {
                if text.0 != label {
                    text.0 = label.clone();
                }
            }
        }
    }
}
