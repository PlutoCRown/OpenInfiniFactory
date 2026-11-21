use bevy::ecs::system::SystemParam;
use bevy::platform::cell::SyncCell;
use bevy::prelude::*;

use crate::game::state::UiPanelId;
use crate::game::ui::core::confirm_dialog::{
    ConfirmDialogState, ConfirmProps, ConfirmResult, spawn_confirm_dialog,
};
use crate::game::ui::core::runtime::{UiModal, UiNavigation};
use crate::game::ui::core::text_prompt::{
    TextPromptProps, TextPromptResult, TextPromptState, spawn_text_prompt,
};
#[derive(Resource, Clone, Copy)]
pub struct UiRootEntity(pub Entity);

#[derive(Resource, Clone, Copy)]
pub struct PlayingUiRootEntity(pub Entity);

#[derive(Component)]
pub struct UiHostMountRoot;

/// 标记动作来自哪个面板或弹窗实例。
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct UiInstanceId(u64);

impl UiInstanceId {
    pub const START_MENU: Self = Self(u64::MAX);
    pub const SAVE_LIST: Self = Self(u64::MAX - 1);
    pub const SETTINGS: Self = Self(u64::MAX - 2);
    pub const SAVE_SETTINGS: Self = Self(u64::MAX - 3);
    pub const INVENTORY: Self = Self(u64::MAX - 4);
    pub const PAUSE_MENU: Self = Self(u64::MAX - 5);
}

#[derive(Clone, Debug, Eq, Message, PartialEq)]
pub struct UiAction<T: Send + Sync + 'static = UiActionKind> {
    pub instance: UiInstanceId,
    pub kind: T,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UiActionKind {
    ConfirmDialog(super::confirm_dialog::ConfirmButtonId),
    TextPromptSubmit { value: String },
    TextPromptCancel,
}

/// 已挂载面板的身份和实体。
struct MountedPanel {
    panel: UiPanelId,
    entity: Option<Entity>,
}

/// 模态框实例独占的一次性完成回调。
enum ModalHandler {
    Confirm(SyncCell<Box<dyn FnOnce(ConfirmResult, &mut World) + Send>>),
    TextPrompt(SyncCell<Box<dyn FnOnce(TextPromptResult, &mut World) + Send>>),
}

/// 一次挂载对应一个实例，替换时连同回调一起释放。
struct MountedModal {
    id: UiInstanceId,
    entity: Option<Entity>,
    handler: ModalHandler,
}

/// 面板挂载策略由功能层提供，宿主只保存实例和实体。
pub struct PanelMount {
    pub panel: UiPanelId,
    pub replaces: fn(UiPanelId) -> bool,
}

#[derive(Resource, Default)]
pub struct UiHost {
    next_instance: u64,
    panels: Vec<MountedPanel>,
    modal: Option<MountedModal>,
}

#[derive(SystemParam)]
pub(crate) struct UiHostCommands<'w> {
    pub host: ResMut<'w, UiHost>,
    pub navigation: ResMut<'w, UiNavigation>,
    pub confirm_dialog: ResMut<'w, ConfirmDialogState>,
    pub text_prompt: ResMut<'w, TextPromptState>,
    pub playing_ui_root: Option<Res<'w, PlayingUiRootEntity>>,
    pub ui_root: Option<Res<'w, UiRootEntity>>,
}

impl UiHostCommands<'_> {
    /// 用功能层构建回调挂载面板，宿主不接收页面业务资源。
    pub fn mount_panel(
        &mut self,
        commands: &mut Commands,
        root: Option<Entity>,
        mount: PanelMount,
        navigate: impl FnOnce(&mut UiNavigation),
        build: impl FnOnce(&mut ChildSpawnerCommands),
    ) {
        self.host
            .mount_panel(commands, root, &mut self.navigation, mount, navigate, build)
    }

    fn active_root(&self) -> Option<Entity> {
        self.playing_ui_root
            .as_ref()
            .map(|root| root.0)
            .or_else(|| self.ui_root.as_ref().map(|root| root.0))
    }

    pub fn unmount_panel(&mut self, panel: UiPanelId, commands: &mut Commands) {
        self.host
            .unmount_panel(panel, &mut self.navigation, Some(commands));
    }

    pub fn open_confirm_then(
        &mut self,
        commands: &mut Commands,
        props: ConfirmProps,
        on_complete: impl FnOnce(ConfirmResult, &mut World) + Send + 'static,
    ) -> UiInstanceId {
        *self.text_prompt = Default::default();
        self.confirm_dialog.reset_for_open(props);
        self.navigation.open_modal(UiModal::Confirm);
        let parent = self.active_root();
        self.host.replace_modal(
            commands,
            parent,
            spawn_confirm_dialog,
            ModalHandler::Confirm(SyncCell::new(Box::new(on_complete))),
        )
    }

    pub fn open_text_prompt_then(
        &mut self,
        commands: &mut Commands,
        props: TextPromptProps,
        on_complete: impl FnOnce(TextPromptResult, &mut World) + Send + 'static,
    ) -> UiInstanceId {
        *self.confirm_dialog = Default::default();
        self.text_prompt.reset_for_open(props);
        self.navigation.open_modal(UiModal::TextPrompt);
        let parent = self.active_root();
        self.host.replace_modal(
            commands,
            parent,
            spawn_text_prompt,
            ModalHandler::TextPrompt(SyncCell::new(Box::new(on_complete))),
        )
    }
}

impl UiHost {
    /// 通用面板挂载：替换指定实例，功能层负责导航意图和子树内容。
    pub fn mount_panel(
        &mut self,
        commands: &mut Commands,
        root: Option<Entity>,
        navigation: &mut UiNavigation,
        mount: PanelMount,
        navigate: impl FnOnce(&mut UiNavigation),
        build: impl FnOnce(&mut ChildSpawnerCommands),
    ) {
        let replaced: Vec<_> = self
            .panels
            .iter()
            .filter_map(|view| (mount.replaces)(view.panel).then_some(view.panel))
            .collect();
        for panel in replaced {
            self.unmount_panel(panel, navigation, Some(commands));
        }
        navigate(navigation);
        let entity = root.map(|root| {
            let container = commands
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    UiHostMountRoot,
                    Pickable::IGNORE,
                ))
                .with_children(build)
                .id();
            commands.entity(root).add_child(container);
            container
        });
        self.panels.push(MountedPanel {
            panel: mount.panel,
            entity,
        });
    }

    /// 返回当前文本框身份，供输入事件标记来源。
    pub fn active_text_prompt_instance(&self) -> Option<UiInstanceId> {
        self.modal
            .as_ref()
            .filter(|m| matches!(m.handler, ModalHandler::TextPrompt(_)))
            .map(|m| m.id)
    }

    /// 销毁前一个模态实例，挂载新实体并保存它的回调。
    fn replace_modal(
        &mut self,
        commands: &mut Commands,
        root: Option<Entity>,
        spawn: fn(&mut ChildSpawnerCommands, UiInstanceId) -> Entity,
        handler: ModalHandler,
    ) -> UiInstanceId {
        if let Some(entity) = self.modal.take().and_then(|old| old.entity) {
            commands.entity(entity).try_despawn();
        }
        let id = self.next_id();
        let mut entity = None;
        if let Some(root) = root {
            commands
                .entity(root)
                .with_children(|parent| entity = Some(spawn(parent, id)));
        }
        self.modal = Some(MountedModal {
            id,
            entity,
            handler,
        });
        id
    }

    pub fn unmount_panel(
        &mut self,
        panel: UiPanelId,
        runtime: &mut UiNavigation,
        commands: Option<&mut Commands>,
    ) {
        if let Some(index) = self
            .panels
            .iter()
            .position(|mounted| mounted.panel == panel)
        {
            let mounted = self.panels.remove(index);
            if let (Some(commands), Some(entity)) = (commands, mounted.entity) {
                commands.entity(entity).despawn();
            }
        }
        runtime.close_panel(panel);
    }

    /// 卸掉所有已挂载面板（退出 Playing 时用，可不传 commands）
    pub fn unmount_all_panels(
        &mut self,
        runtime: &mut UiNavigation,
        mut commands: Option<&mut Commands>,
    ) {
        for mounted in self.panels.drain(..) {
            if let (Some(commands), Some(entity)) = (commands.as_deref_mut(), mounted.entity) {
                commands.entity(entity).despawn();
            }
        }
        runtime.close_all_panels();
    }

    fn next_id(&mut self) -> UiInstanceId {
        let id = UiInstanceId(self.next_instance);
        self.next_instance = self.next_instance.wrapping_add(1);
        id
    }
}

/// 只派发当前模态框的结果，并在退出或替换导航后清理旧状态。
pub fn dispatch_ui_host_completions(
    mut host: ResMut<UiHost>,
    mut navigation: ResMut<UiNavigation>,
    mut confirm: ResMut<ConfirmDialogState>,
    mut prompt: ResMut<TextPromptState>,
    mut commands: Commands,
) {
    let Some(active) = host.modal.as_ref() else {
        return;
    };
    let (page, open) = match active.handler {
        ModalHandler::Confirm(_) => (UiModal::Confirm, confirm.is_open()),
        ModalHandler::TextPrompt(_) => (UiModal::TextPrompt, prompt.is_open()),
    };
    let current = navigation.modal() == Some(page);
    if current && open {
        return;
    }
    let active = host.modal.take().unwrap();
    if let Some(entity) = active.entity {
        commands.entity(entity).try_despawn();
    }
    if current {
        navigation.close_modal();
        match active.handler {
            ModalHandler::Confirm(handler) => {
                if let Some(result) = confirm.take_result() {
                    commands
                        .queue(move |world: &mut World| SyncCell::to_inner(handler)(result, world));
                }
            }
            ModalHandler::TextPrompt(handler) => {
                if let Some(result) = prompt.take_result() {
                    commands
                        .queue(move |world: &mut World| SyncCell::to_inner(handler)(result, world));
                }
            }
        }
    }
    *confirm = Default::default();
    *prompt = Default::default();
}

pub fn dispatch_ui_action(
    host: Res<UiHost>,
    mut actions: MessageReader<UiAction>,
    mut confirm_dialog: ResMut<ConfirmDialogState>,
    mut text_prompt: ResMut<TextPromptState>,
) {
    for action in actions.read() {
        if host.modal.as_ref().map(|m| m.id) != Some(action.instance) {
            continue;
        }
        match &action.kind {
            UiActionKind::ConfirmDialog(button) => confirm_dialog.resolve(*button),
            UiActionKind::TextPromptSubmit { value } => {
                text_prompt.value.clone_from(value);
                text_prompt.submit();
            }
            UiActionKind::TextPromptCancel => text_prompt.cancel(),
        }
    }
}

/// 确认框与文本框替换后，旧消息失效且当前回调最多执行一次。
#[test]
fn replaced_modal_ignores_queued_actions() {
    use super::confirm_dialog::ConfirmButtonId;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    for last_confirm in [true, false] {
        let mut app = App::new();
        app.init_resource::<UiHost>()
            .init_resource::<UiNavigation>()
            .init_resource::<ConfirmDialogState>()
            .init_resource::<TextPromptState>()
            .add_message::<UiAction>()
            .add_systems(
                Update,
                (dispatch_ui_action, dispatch_ui_host_completions).chain(),
            );
        let calls = Arc::new(AtomicUsize::new(0));
        let mut ids = Vec::new();
        for (i, is_confirm) in [!last_confirm, last_confirm].into_iter().enumerate() {
            let calls = calls.clone();
            let access = crate::game::ui::ui;
            let mut commands = app.world_mut().commands();
            if is_confirm {
                access.open_confirm_then(
                    &mut commands,
                    ConfirmProps {
                        title: default(),
                        message: default(),
                        confirm_text: default(),
                        cancel_text: default(),
                        extra: None,
                    },
                    move |_, _| {
                        assert_eq!(i, 1);
                        calls.fetch_add(1, Ordering::Relaxed);
                    },
                );
            } else {
                access.open_text_prompt_then(
                    &mut commands,
                    TextPromptProps {
                        title: default(),
                        default_value: default(),
                        save_text: default(),
                        cancel_text: default(),
                        max_characters: None,
                    },
                    move |_, _| {
                        assert_eq!(i, 1);
                        calls.fetch_add(1, Ordering::Relaxed);
                    },
                );
            }
            app.world_mut().flush();
            ids.push(app.world().resource::<UiHost>().modal.as_ref().unwrap().id);
        }
        assert_eq!(
            app.world().resource::<ConfirmDialogState>().is_open(),
            last_confirm
        );
        assert_eq!(
            app.world().resource::<TextPromptState>().is_open(),
            !last_confirm
        );
        let action = |confirm| {
            if confirm {
                UiActionKind::ConfirmDialog(ConfirmButtonId::Cancel)
            } else {
                UiActionKind::TextPromptCancel
            }
        };
        app.world_mut().write_message(UiAction {
            instance: ids[0],
            kind: action(!last_confirm),
        });
        app.update();
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        for _ in 0..2 {
            app.world_mut().write_message(UiAction {
                instance: ids[1],
                kind: action(last_confirm),
            });
        }
        app.update();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert!(app.world().resource::<UiNavigation>().modal().is_none());
    }
}
