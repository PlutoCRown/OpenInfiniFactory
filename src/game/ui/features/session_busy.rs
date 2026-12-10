//! 主菜单和游玩相机分别挂载会话遮罩，切换期间共用封面和状态。
use crate::game::session::{SessionBusy, SessionBusyCover};
use crate::game::ui::components::{form::show_if, text};
use crate::shared::i18n::I18n;
use bevy::prelude::*;

/// 拦截忙碌期间的界面输入。
#[derive(Component)]
pub(crate) struct SessionBusyOverlay;

/// 展示载入前选中的存档封面。
#[derive(Component)]
pub(crate) struct SessionBusyCoverImage;

/// 显示当前正在加载或保存的提示。
#[derive(Component)]
pub(crate) struct SessionBusyLabel;

/// 遮罩、底图和灰幕均铺满父节点。
fn fullscreen() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(0),
        top: px(0),
        width: percent(100),
        height: percent(100),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    }
}

/// 按当前会话状态构建遮罩，避免新相机的首帧闪现空白文字。
pub fn spawn_session_busy_overlay(
    locale: &I18n,
    root: &mut ChildSpawnerCommands,
    busy: SessionBusy,
) {
    let label = busy
        .label_key()
        .map(|key| locale.t(key))
        .unwrap_or_default();
    root.spawn((
        Node {
            display: if busy.is_busy() {
                Display::Flex
            } else {
                Display::None
            },
            ..fullscreen()
        },
        BackgroundColor(Color::NONE),
        GlobalZIndex(100_000),
        SessionBusyOverlay,
        Pickable::default(),
        children![
            (
                Node {
                    display: Display::None,
                    ..fullscreen()
                },
                ImageNode::default(),
                SessionBusyCoverImage,
                Pickable::IGNORE
            ),
            (
                fullscreen(),
                BackgroundColor(Color::srgba(0.05, 0.07, 0.1, 0.55)),
                Pickable::IGNORE,
                children![(
                    text(label, 22.0, Color::WHITE),
                    TextLayout::no_wrap(),
                    SessionBusyLabel
                )]
            ),
        ],
    ));
}

/// 新挂载的遮罩也要同步已有封面，关闭后释放旧纹理。
pub(crate) fn update_session_busy_overlay(
    locale: Res<I18n>,
    busy: Res<SessionBusy>,
    cover: Res<SessionBusyCover>,
    mut overlays: Query<&mut Node, (With<SessionBusyOverlay>, Without<SessionBusyCoverImage>)>,
    mut images: Query<(&mut ImageNode, &mut Node), With<SessionBusyCoverImage>>,
    mut labels: Query<&mut Text, With<SessionBusyLabel>>,
) {
    if busy.is_changed() {
        for mut node in &mut overlays {
            show_if(&mut node, busy.is_busy());
        }
    }
    let handle = cover.image.as_ref().filter(|_| busy.is_busy());
    for (mut image, mut node) in &mut images {
        if !image.is_added() && !busy.is_changed() && !cover.is_changed() {
            continue;
        }
        show_if(&mut node, handle.is_some());
        image.image = handle.cloned().unwrap_or_default();
        image.image_mode = NodeImageMode::Stretch;
    }
    if (busy.is_changed() || locale.is_changed())
        && let Some(key) = busy.label_key()
    {
        for mut label in &mut labels {
            locale.t(key).clone_into(&mut label.0);
        }
    }
}
