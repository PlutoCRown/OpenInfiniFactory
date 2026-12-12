use crate::shared::i18n::I18n;
use bevy::prelude::*;

use super::components::{absolute_text_bundle, overlay_node, root_node};
use super::screens::{
    spawn_carried_label, spawn_hotbar, spawn_inventory_panel, spawn_item_tooltip,
};
use super::types::{HudPart, PlayingUiRoot, StatusText};
use crate::game::cameras::{GameplayViewBackdrop, GameplayViewImage};
use crate::game::session::SessionBusy;
use crate::game::state::{BuilderMode, SolutionState};
use crate::game::ui::core::host::{PlayingUiRootEntity, UiRootEntity, mount_view};
use crate::game::ui::features::session_busy::spawn_session_busy_overlay;
use crate::game::ui::features::virtual_remote::spawn_virtual_remote;
use crate::shared::touch_profile::TouchProfile;

/// 启动时只建空菜单根；主菜单/存档列表/对话框按需挂载
pub fn setup_menu_ui(world: &mut World) {
    let mut commands = world.commands();
    let root = commands.spawn(root_node()).id();
    commands
        .spawn((root_node(), Pickable::IGNORE, GlobalZIndex(30_000)))
        .with_children(spawn_item_tooltip);
    commands.insert_resource(UiRootEntity(root));
}

/// 读取进入世界时的显示资源，背包随游玩根一起挂载和销毁。
pub fn setup_playing_ui_system(
    mut commands: Commands,
    locale: Res<I18n>,
    view: Res<GameplayViewImage>,
    touch: Res<TouchProfile>,
    mode: Res<BuilderMode>,
    solution: Res<SolutionState>,
    busy: Res<SessionBusy>,
) {
    let root = commands
        .spawn((root_node(), PlayingUiRoot))
        .with_children(|root| {
            root.spawn((
                root_node(),
                ImageNode::new(view.0.clone()),
                GameplayViewBackdrop,
                Pickable::IGNORE,
            ));
            spawn_status_overlays(root, &touch);
            spawn_hotbar(root);
            spawn_carried_label(root);
            super::systems::nametag::spawn_aim_nametag(root);
            spawn_session_busy_overlay(&locale, root, *busy);
            spawn_virtual_remote(root, &touch, false);
        })
        .id();
    commands.insert_resource(PlayingUiRootEntity(root));
    mount_view(&mut commands, root, |parent| {
        spawn_inventory_panel(&locale, parent, *mode, solution.entry)
    });
}

/// 准星显示尺寸。
const CROSSHAIR_SIZE: f32 = 28.0;

/// 在视口中心显示不拦截输入的准星。
fn spawn_crosshair(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..overlay_node()
        },
        HudPart::Crosshair,
        // 高于 3D 底图，低于热栏(5) / 面板，避免被后挂载的全屏透明层盖住
        GlobalZIndex(1),
        Pickable::IGNORE,
    ))
    .with_children(|overlay| {
        overlay.spawn((
            Node {
                width: Val::Px(CROSSHAIR_SIZE),
                height: Val::Px(CROSSHAIR_SIZE),
                ..default()
            },
            super::components::UiIcon::Crosshair,
            ImageNode {
                color: Color::srgba(1.0, 1.0, 1.0, 0.85),
                ..default()
            },
            Pickable::IGNORE,
        ));
    });
}

/// 触控模式只保留准星和模拟提示，桌面模式额外显示左上角调试信息。
fn spawn_status_overlays(root: &mut ChildSpawnerCommands, touch: &TouchProfile) {
    // 与斜杠调试面板 DEBUG_FONT_SIZE(16) 同像素；text 管线会再 ×1.5
    const STATUS_FONT: f32 = 16.0 / 1.5;
    spawn_crosshair(root);
    let edge = Some(Val::Px(18.0));
    for (kind, left, right) in [
        (StatusText::Gameplay, edge, None),
        (StatusText::SimulationOverlay, None, edge),
    ] {
        if touch.enabled && matches!(kind, StatusText::Gameplay) {
            continue;
        }
        root.spawn((
            absolute_text_bundle("", STATUS_FONT, Color::WHITE, left, right, left, right),
            TextLayout::no_wrap(),
            kind,
            HudPart::Status,
        ));
    }
}
