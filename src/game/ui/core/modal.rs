//! 共用弹窗的生命周期、消息正文与点击校验。
use bevy::ecs::query::{QueryData, ROQueryItem};
use bevy::prelude::*;

use super::{
    confirm_dialog::ConfirmResult,
    host::{PlayingUiRootEntity, UiRootEntity},
    runtime::{UiModal, UiNavigation},
    text_input::primary_click,
    text_prompt::TextPromptInput,
};
use crate::game::ui::components::{
    DisabledButton, ModalDialog, STATUS_TEXT, panel_bundle_auto, text,
};
use bevy::platform::cell::SyncCell;
use bevy::text::EditableText;
use bevy::ui_widgets::ScrollArea;

/// 按钮携带弹窗实体及其代际，旧实例的点击不能提交新弹窗。
#[derive(Component, Clone, Copy)]
pub(crate) struct DialogButton(pub Entity, pub ConfirmResult);

/// 确认框与命名框互斥，一次只保留一个回调。
#[derive(Resource, Default)]
pub(crate) struct DialogState(Option<Dialog>);

/// 确认框与命名框各自保留强类型回调签名。
pub(crate) enum DialogComplete {
    Confirm(SyncCell<Box<dyn FnOnce(ConfirmResult, bool, &mut World) + Send>>),
    Text(SyncCell<Box<dyn FnOnce(ConfirmResult, String, &mut World) + Send>>),
}

/// 当前实例拥有其选择和一次性回调，替换实例时一起丢弃。
struct Dialog {
    root: Entity,
    page: UiModal,
    choice: Option<ConfirmResult>,
    checked: bool,
    complete: DialogComplete,
}

impl DialogState {
    /// 面板返回操作优先取消当前弹窗。
    pub(crate) fn cancel(&mut self) {
        if let Some(dialog) = &mut self.0 {
            dialog.choice = Some(ConfirmResult::Cancelled);
        }
    }

    /// 复选项只作用于尚未提交的当前弹窗。
    pub(super) fn set_checked(&mut self, owner: Entity, checked: bool) -> bool {
        let Some(dialog) = self
            .0
            .as_mut()
            .filter(|d| d.root == owner && d.choice.is_none())
        else {
            return false;
        };
        dialog.checked = checked;
        true
    }

    /// 只接受本实例的第一次按钮或键盘操作。
    pub(super) fn choose(&mut self, owner: Entity, result: ConfirmResult) {
        if let Some(dialog) = &mut self.0
            && dialog.root == owner
        {
            dialog.choice.get_or_insert(result);
        }
    }
}

/// 按当前导航挂载弹窗，先移除旧实例，避免重用待提交的按钮。
pub(crate) fn open_dialog(
    commands: &mut Commands,
    page: UiModal,
    build: impl FnOnce(&mut Commands, Entity) + Send + 'static,
    complete: DialogComplete,
) {
    commands.queue(move |world: &mut World| {
        let Some(parent) = world
            .get_resource::<PlayingUiRootEntity>()
            .map(|r| r.0)
            .or_else(|| world.get_resource::<UiRootEntity>().map(|r| r.0))
        else {
            return;
        };
        let root = world
            .commands()
            .spawn((panel_bundle_auto(), GlobalZIndex(30_000), ChildOf(parent)))
            .id();
        let dialog = Dialog {
            root,
            page,
            choice: None,
            checked: false,
            complete,
        };
        if let Some(old) = world.resource_mut::<DialogState>().0.replace(dialog) {
            world.commands().entity(old.root).try_despawn();
        }
        world.resource_mut::<UiNavigation>().open_modal(page);
        build(&mut world.commands(), root);
    });
}

/// 确认和输入共用点击过滤，通关页保留其异步存档流程。
pub(crate) fn dialog_clicked(
    mut click: On<PointerClick>,
    buttons: Query<&DialogButton, Without<DisabledButton>>,
    mut state: ResMut<DialogState>,
) {
    if let Some(&DialogButton(owner, result)) = modal_click(&mut click, &buttons) {
        state.choose(owner, result);
    }
}

/// 先关闭窗口再交付结果，允许回调直接打开下一层弹窗。
pub(crate) fn dispatch_dialog_actions(
    mut state: ResMut<DialogState>,
    mut nav: ResMut<UiNavigation>,
    inputs: Query<(&TextPromptInput, &EditableText)>,
    mut commands: Commands,
) {
    let Some(dialog) = &state.0 else { return };
    let current = nav.modal() == Some(dialog.page);
    if current && dialog.choice.is_none() {
        return;
    }
    let dialog = state.0.take().unwrap();
    commands.entity(dialog.root).try_despawn();
    if current && let Some(choice) = dialog.choice {
        nav.close_modal();
        match dialog.complete {
            DialogComplete::Confirm(cb) => {
                commands.queue(move |world: &mut World| {
                    SyncCell::to_inner(cb)(choice, dialog.checked, world)
                });
            }
            DialogComplete::Text(cb) => {
                let value = inputs
                    .iter()
                    .find(|(owner, _)| owner.0 == dialog.root)
                    .map(|(_, input)| input.value().to_string())
                    .unwrap_or_default();
                commands
                    .queue(move |world: &mut World| SyncCell::to_inner(cb)(choice, value, world));
            }
        }
    }
}

/// 三种弹窗只处理本窗口未禁用按钮的主键点击。
pub(crate) fn modal_click<'a, 's, D: QueryData>(
    click: &mut On<PointerClick>,
    buttons: &'a Query<'_, 's, D, Without<DisabledButton>>,
) -> Option<ROQueryItem<'a, 's, D>> {
    if !primary_click(click) {
        return None;
    }
    let action = buttons.get(click.entity).ok()?;
    click.propagate(false);
    Some(action)
}

/// 确认页和通关页共用正文与按钮行，保留确认页长文滚动和按钮靠右换行。
pub(crate) fn show_message<A: Bundle>(
    commands: &mut Commands,
    entity: Entity,
    modal: ModalDialog,
    message: String,
    extra: impl FnOnce(&mut ChildSpawnerCommands),
    buttons: impl IntoIterator<Item = (A, String, bool)>,
) {
    let message_node = Node {
        max_width: px(520),
        ..default()
    };
    let scrollable = modal.align_end;
    commands
        .entity(entity)
        .despawn_related::<Children>()
        .with_children(|panel| {
            modal.render(
                panel,
                34.0,
                |body| {
                    let label = (
                        text(message, 15.0, STATUS_TEXT),
                        TextLayout::justify(Justify::Left),
                    );
                    if scrollable {
                        // 让正文按换行后的实际高度排版，只收缩外层滚动区。
                        body.spawn((
                            Node {
                                flex_direction: FlexDirection::Column,
                                min_height: Val::ZERO,
                                overflow: Overflow::scroll_y(),
                                ..message_node
                            },
                            ScrollArea,
                        ))
                        .with_child((
                            label,
                            Node {
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                    } else {
                        body.spawn((label, message_node));
                    }
                    extra(body);
                },
                buttons,
            );
        });
}
