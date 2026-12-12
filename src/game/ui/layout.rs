use crate::shared::i18n::I18n;
use bevy::prelude::*;

use super::components::{absolute_text_bundle, compact_raised_panel, overlay_node, root_node};
use super::screens::{
    spawn_carried_label, spawn_hotbar, spawn_inventory_panel, spawn_item_tooltip,
};
use super::types::{GameplayDebugText, HudPart, PlayingUiRoot};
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

/// 触控模式由左上角虚拟按键控制模拟，仅桌面端创建调试文字和模拟卡片。
fn spawn_status_overlays(root: &mut ChildSpawnerCommands, touch: &TouchProfile) {
    spawn_crosshair(root);
    if touch.enabled {
        return;
    }
    let edge = Some(px(18));
    root.spawn((
        absolute_text_bundle("", 16.0 / 1.5, Color::WHITE, edge, None, edge, None),
        TextLayout::no_wrap(),
        GameplayDebugText,
        HudPart::DebugStatus,
    ));
    root.spawn((
        compact_raised_panel(Node {
            position_type: PositionType::Absolute,
            right: px(16),
            bottom: px(16),
            padding: UiRect::axes(px(14), px(11)),
            flex_direction: FlexDirection::Column,
            row_gap: px(9),
            ..default()
        }),
        HudPart::Simulation,
        super::systems::SimulationPanel,
        Pickable::IGNORE,
    ));
}
