use crate::shared::i18n::I18n;
use bevy::prelude::*;

use super::components::{absolute_text_bundle, root_node};
use super::screens::{
    spawn_carried_label, spawn_hotbar, spawn_inventory_panel, spawn_item_tooltip,
};
use super::types::{
    Crosshair, InGameHudVisibility, PlayingUiRoot, StatusText, StatusTextKind, UiRoot,
};
use crate::game::cameras::{GameplayViewBackdrop, GameplayViewImage};
use crate::game::session::SessionBusy;
use crate::game::state::{BuilderMode, SolutionState, WorldEntryMode};
use crate::game::ui::access::ui_icons;
use crate::game::ui::core::UiMountState;
use crate::game::ui::core::host::{PlayingUiRootEntity, UiHostMountRoot, UiRootEntity};
use crate::game::ui::features::session_busy::spawn_session_busy_overlay;
use crate::game::ui::features::virtual_remote::spawn_virtual_remote;
use crate::shared::touch_profile::TouchProfile;

/// 启动时只建空菜单根；主菜单/存档列表/对话框按需挂载
pub fn setup_menu_ui(world: &mut World) {
    let mut commands = world.commands();
    let root = commands.spawn((root_node(), UiRoot)).id();
    commands
        .spawn((root_node(), Pickable::IGNORE, GlobalZIndex(30_000)))
        .with_children(spawn_item_tooltip);
    commands.insert_resource(UiRootEntity(root));
}

fn spawn_gameplay_view_backdrop(root: &mut ChildSpawnerCommands, image: Handle<Image>) {
    root.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            position_type: PositionType::Absolute,
            ..default()
        },
        ImageNode::new(image),
        GameplayViewBackdrop,
        Pickable::IGNORE,
    ));
}

pub fn setup_playing_ui_system(world: &mut World) {
    let locale = &world.resource::<I18n>().clone();
    let _ui_scope = crate::game::ui::access::enter_ui_world(world);
    let Some(view) = world.get_resource::<GameplayViewImage>() else {
        return;
    };
    let image = view.0.clone();
    let touch = world
        .get_resource::<TouchProfile>()
        .copied()
        .unwrap_or(TouchProfile { enabled: false });
    let builder_mode = world
        .get_resource::<BuilderMode>()
        .copied()
        .unwrap_or(BuilderMode::Edit);
    let entry = world
        .get_resource::<SolutionState>()
        .map(|state| state.entry)
        .unwrap_or(WorldEntryMode::EditPuzzle);
    let busy = world
        .get_resource::<SessionBusy>()
        .copied()
        .unwrap_or_default();
    let mut commands = world.commands();
    let inventory = setup_playing_ui(
        locale,
        &mut commands,
        image,
        touch,
        builder_mode,
        entry,
        busy,
    );
    drop(commands);
    world.resource_mut::<UiMountState>().inventory = Some(inventory);
}

/// 返回背包挂载根实体（常驻，用 Display 显隐）
pub fn setup_playing_ui(
    locale: &I18n,
    commands: &mut Commands,
    view_image: Handle<Image>,
    touch: TouchProfile,
    builder_mode: BuilderMode,
    entry: WorldEntryMode,
    busy: SessionBusy,
) -> Entity {
    let mut inventory_mount = None;
    let root = commands
        .spawn((root_node(), PlayingUiRoot))
        .with_children(|root| {
            spawn_gameplay_view_backdrop(root, view_image);
            spawn_status_overlays(root);
            spawn_hotbar(root);
            spawn_carried_label(root);
            super::systems::nametag::spawn_aim_nametag(root);
            spawn_session_busy_overlay(locale, root, busy);
            spawn_virtual_remote(root, &touch, false);
            inventory_mount = Some(
                root.spawn((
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
                .with_children(|container| {
                    spawn_inventory_panel(locale, container, builder_mode, entry, touch);
                })
                .id(),
            );
        })
        .id();
    commands.insert_resource(PlayingUiRootEntity(root));
    inventory_mount.expect("inventory mount")
}

const CROSSHAIR_SIZE: f32 = 28.0;

fn spawn_crosshair(root: &mut ChildSpawnerCommands) {
    let image = ui_icons().crosshair;

    root.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            position_type: PositionType::Absolute,
            display: Display::Flex,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        Crosshair,
        InGameHudVisibility,
        // 高于 3D 底图，低于热栏(5) / 面板，避免被后挂载的全屏透明层盖住
        GlobalZIndex(1),
        Pickable {
            should_block_lower: false,
            is_hoverable: false,
        },
    ))
    .with_children(|overlay| {
        overlay.spawn((
            Node {
                width: Val::Px(CROSSHAIR_SIZE),
                height: Val::Px(CROSSHAIR_SIZE),
                ..default()
            },
            ImageNode {
                image,
                color: Color::srgba(1.0, 1.0, 1.0, 0.85),
                ..default()
            },
            Pickable::IGNORE,
        ));
    });
}

fn spawn_status_overlays(root: &mut ChildSpawnerCommands) {
    // 与斜杠调试面板 DEBUG_FONT_SIZE(16) 同像素；text 管线会再 ×1.5
    const STATUS_FONT: f32 = 16.0 / 1.5;
    spawn_crosshair(root);
    root.spawn((
        absolute_text_bundle(
            "",
            STATUS_FONT,
            Color::WHITE,
            Some(Val::Px(18.0)),
            None,
            Some(Val::Px(18.0)),
            None,
        ),
        TextLayout::no_wrap(),
        StatusText(StatusTextKind::Gameplay),
        InGameHudVisibility,
    ));
    root.spawn((
        absolute_text_bundle(
            "",
            STATUS_FONT,
            Color::WHITE,
            None,
            Some(Val::Px(18.0)),
            None,
            Some(Val::Px(18.0)),
        ),
        TextLayout::no_wrap(),
        StatusText(StatusTextKind::SimulationOverlay),
        InGameHudVisibility,
    ));
}
