//! 数据驱动教程：所有教程共用一个面板壳，只替换步骤 ViewModel。

use std::collections::HashMap;

use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;

use crate::game::ui::components::{
    DisabledButton, ModalDialog, STATUS_TEXT, panel_bundle_auto, text,
};
use crate::game::ui::core::host::PlayingUiRootEntity;
use crate::game::ui::core::modal::modal_click;
use crate::game::ui::core::{UiMountState, UiNavigation};
use crate::shared::i18n::I18n;

/// 教程步骤在屏幕或世界中的指向目标。
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum TutorialAnchor {
    #[default]
    Center,
    Ui(String),
    World(IVec3),
}

/// 教程步骤的展示数据；后续可直接由资源文件反序列化构造。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TutorialStep {
    pub title: String,
    pub body: String,
    pub anchor: TutorialAnchor,
}

/// 一组按顺序播放的教程步骤。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TutorialDefinition {
    pub id: String,
    pub steps: Vec<TutorialStep>,
}

/// 教程定义注册表；功能模块可在启动时注册自己的教程数据。
#[derive(Resource, Default)]
pub struct TutorialCatalog {
    definitions: HashMap<String, TutorialDefinition>,
}

impl TutorialCatalog {
    /// 注册或替换同名教程。
    pub fn register(&mut self, definition: TutorialDefinition) {
        self.definitions.insert(definition.id.clone(), definition);
    }

    /// 根据教程标识读取步骤。
    pub fn get(&self, id: &str) -> Option<&TutorialDefinition> {
        self.definitions.get(id)
    }
}

/// 教程导航意图；业务代码只发送意图，不直接操作 UI 实体。
#[derive(Component, Clone, Debug, Message)]
pub enum TutorialIntent {
    Open(String),
    Next,
    Previous,
    Close,
}

/// 教程面板和导航事件的注册入口。
pub struct TutorialPlugin;

impl Plugin for TutorialPlugin {
    /// 点击与外部请求共用教程事件，依次处理后按需更新窗口。
    fn build(&self, app: &mut App) {
        app.init_resource::<TutorialCatalog>()
            .add_message::<TutorialIntent>()
            .add_observer(
                |mut click: On<PointerClick>,
                 buttons: Query<&TutorialIntent, Without<DisabledButton>>,
                 mut intents: MessageWriter<TutorialIntent>| {
                    if let Some(action) = modal_click(&mut click, &buttons) {
                        intents.write(action.clone());
                    }
                },
            )
            .add_systems(
                Update,
                (reduce_tutorial_intents, reconcile_tutorial_panel)
                    .chain()
                    .in_set(crate::game::schedule::GameSet::Menus),
            );
    }
}

/// 仅打开非空教程，最后一步继续时关闭窗口。
fn reduce_tutorial_intents(
    mut intents: MessageReader<TutorialIntent>,
    catalog: Res<TutorialCatalog>,
    mut navigation: ResMut<UiNavigation>,
) {
    use TutorialIntent::*;
    for intent in intents.read() {
        match intent {
            Open(id) => {
                if catalog.get(id).is_some_and(|d| !d.steps.is_empty()) {
                    navigation.open_tutorial(id.clone());
                }
            }
            Close => navigation.close_tutorial(),
            Next | Previous => {
                let Some(session) = navigation.tutorial() else {
                    continue;
                };
                let index = session.step;
                if matches!(intent, Previous) {
                    navigation.set_tutorial_step(index.saturating_sub(1));
                } else if catalog
                    .get(&session.tutorial)
                    .is_some_and(|d| index + 1 < d.steps.len())
                {
                    navigation.set_tutorial_step(index + 1);
                } else {
                    navigation.close_tutorial();
                }
            }
        }
    }
}

/// 教程换页只替换面板内容，保留原有拖动位置和遮罩。
fn reconcile_tutorial_panel(
    navigation: Res<UiNavigation>,
    catalog: Res<TutorialCatalog>,
    i18n: Res<I18n>,
    root: Option<Res<PlayingUiRootEntity>>,
    mut mounts: ResMut<UiMountState>,
    mut commands: Commands,
) {
    let Some(session) = navigation.tutorial() else {
        if let Some((overlay, _)) = mounts.tutorial {
            commands.entity(overlay).try_despawn();
            mounts.tutorial = None;
        }
        return;
    };
    if mounts.tutorial.is_some()
        && !navigation.is_changed()
        && !catalog.is_changed()
        && !i18n.is_changed()
    {
        return;
    }
    let Some(root) = root else { return };
    let Some(definition) = catalog.get(&session.tutorial) else {
        return;
    };
    let Some(step) = definition.steps.get(session.step) else {
        return;
    };
    let count = definition.steps.len();
    let (_, panel) = *mounts.tutorial.get_or_insert_with(|| {
        let overlay = commands
            .spawn((
                Node {
                    width: percent(100),
                    height: percent(100),
                    position_type: PositionType::Absolute,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                GlobalZIndex(20_000),
                ChildOf(root.0),
            ))
            .id();
        let panel = commands.spawn((panel_bundle_auto(), ChildOf(overlay))).id();
        (overlay, panel)
    });
    let next = if session.step + 1 == count {
        "tutorial.finish"
    } else {
        "tutorial.next"
    };
    let buttons = [
        (session.step > 0).then_some((TutorialIntent::Previous, "tutorial.previous")),
        Some((TutorialIntent::Next, next)),
        Some((TutorialIntent::Close, "button.close")),
    ];
    commands
        .entity(panel)
        .despawn_related::<Children>()
        .with_children(|parent| {
            ModalDialog {
                title: &step.title,
                align_end: false,
            }
            .render(
                parent,
                36.0,
                |body| {
                    body.spawn((
                        text(step.body.clone(), 16.0, STATUS_TEXT),
                        TextLayout::justify(Justify::Left),
                        Node {
                            max_width: px(520),
                            ..default()
                        },
                    ));
                    body.spawn((
                        text(format!("{} / {count}", session.step + 1), 13.0, STATUS_TEXT),
                        TextLayout::justify(Justify::Center),
                    ));
                },
                buttons
                    .into_iter()
                    .flatten()
                    .map(|(intent, key)| (intent, i18n.t(key).to_owned(), false)),
            );
        });
}
