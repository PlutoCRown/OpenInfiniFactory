use crate::shared::i18n::I18n;
use bevy::prelude::*;

use super::super::components::{
    INVENTORY_SLOT_GAP, INVENTORY_TRAY_PADDING, PANEL_INSET_BG, PanelOptions, compact_raised_panel,
    default_button_size, default_font_size, inventory_tray_row_bundle, recessed_surface,
    spawn_panel_with_title, tab_bar, tab_button, tab_content, text,
};
use super::super::types::{
    BACKPACK_SLOTS, CarriedItemPreview, GameplayHudVisibility, HOTBAR_SLOTS, InGameHudStyle,
    ItemTooltip, ItemTooltipDescription, ItemTooltipName, PanelCloseButton, PanelVisibility,
    SlotArea,
};
use super::super::widgets::spawn_slot;
use crate::game::state::{BuilderMode, WorldEntryMode};

use crate::game::ui::features::inventory::{InventoryTabButton, InventoryTitleText};
use crate::game::ui::types::FreeInventoryTab;
use crate::shared::touch_profile::TouchProfile;

/// 桌面背包一行格数；触控端改用九列，正好排满二十七格
const DESKTOP_BACKPACK_COLS: usize = 10;
/// 与 spawn_slot 一致
const SLOT_BASE: f32 = 54.0;
/// 与 panel_content / panel_window 一致
const PANEL_PAD: f32 = 8.0;
const PANEL_BORDER: f32 = 4.0;
const PANEL_BODY_BORDER: f32 = 3.0;

/// 使一行刚好放下指定数量的格子（含 gap、内外边距与边框）
fn inventory_panel_width(cols: usize) -> f32 {
    let slot = default_button_size(SLOT_BASE);
    let gaps = (cols.saturating_sub(1) as f32) * INVENTORY_SLOT_GAP;
    cols as f32 * slot
        + gaps
        + INVENTORY_TRAY_PADDING * 2.0
        + PANEL_PAD * 2.0
        + PANEL_BODY_BORDER * 2.0
        + PANEL_PAD * 2.0
        + PANEL_BORDER * 2.0
}

pub fn spawn_hotbar(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Percent(100.0),
            display: Display::Flex,
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::Center,
            padding: UiRect::bottom(Val::Px(0.0)),
            ..default()
        },
        Pickable::IGNORE,
        InGameHudStyle,
        GameplayHudVisibility,
    ))
    .with_children(|anchor| {
        crate::game::ui::features::gameplay_toast::spawn_gameplay_toast(anchor);
        // 高于视角层(0)、低于虚拟按键(10)，触屏才能点到快捷栏
        anchor
            .spawn((
                compact_raised_panel(Node {
                    border: UiRect::all(Val::Px(3.0)),
                    padding: UiRect::all(Val::Px(3.0)),
                    ..default()
                }),
                GlobalZIndex(5),
                crate::game::ui::features::inventory::HudHotbar,
            ))
            .with_children(|outer| {
                outer
                    .spawn(inventory_tray_row_bundle())
                    .with_children(|bar| {
                        for index in 0..HOTBAR_SLOTS {
                            spawn_slot(bar, SlotArea::Hotbar, index);
                        }
                    });
            });
    });
}

pub fn spawn_inventory_panel(
    locale: &I18n,
    root: &mut ChildSpawnerCommands,
    builder_mode: BuilderMode,
    entry: WorldEntryMode,
    touch: TouchProfile,
) {
    let title = {
        let mode = locale
            .t(match (entry, builder_mode) {
                (WorldEntryMode::Free, _) => "save.kind.free",
                (_, BuilderMode::Edit) => "mode.edit",
                (_, BuilderMode::Play) => "mode.play",
            })
            .to_owned();
        locale.fmt("inventory.title", &[("mode", mode.as_str())])
    };
    let backpack_cols = if touch.enabled {
        HOTBAR_SLOTS
    } else {
        DESKTOP_BACKPACK_COLS
    };
    let mut options = PanelOptions::new(
        Val::Px(
            inventory_panel_width(backpack_cols)
                + if entry == WorldEntryMode::Free {
                    12.0
                } else {
                    0.0
                },
        ),
        "inventory.title",
    )
    .start_hidden()
    .closable();
    if entry == WorldEntryMode::Free {
        // 页签内容框比通用凹槽稍宽，补足边缘以保留原有槽位列数。
        options = options.flat_content();
    }
    spawn_panel_with_title(
        root,
        options,
        PanelVisibility::Inventory,
        title,
        InventoryTitleText,
        PanelCloseButton,
        |panel| {
            panel
                .spawn(crate::game::ui::components::scroll_container())
                .with_children(|scroll| {
                    scroll
                        .spawn(crate::game::ui::components::scroll_content(0.0))
                        .with_children(|panel| {
                            if entry == WorldEntryMode::Free {
                                panel
                                    .spawn(Node {
                                        width: Val::Percent(100.0),
                                        flex_direction: FlexDirection::Column,
                                        ..default()
                                    })
                                    .with_children(|body| {
                                        body.spawn(tab_bar()).with_children(|tabs| {
                                            for (tab, key) in [
                                                (FreeInventoryTab::Edit, "mode.edit"),
                                                (FreeInventoryTab::Play, "mode.play"),
                                                (
                                                    FreeInventoryTab::Material,
                                                    "inventory.tab.material",
                                                ),
                                            ] {
                                                tabs.spawn((
                                                    tab_button(Node {
                                                        height: Val::Px(default_button_size(36.0)),
                                                        ..default()
                                                    }),
                                                    InventoryTabButton(tab),
                                                ))
                                                .with_children(|button| {
                                                    button
                                                        .spawn(text(
                                                            locale.t(key).to_owned(),
                                                            13.0,
                                                            Color::WHITE,
                                                        ))
                                                        .insert(TextFont {
                                                            font_size: default_font_size(13.0),
                                                            weight: FontWeight::SEMIBOLD,
                                                            ..default()
                                                        });
                                                });
                                            }
                                        });
                                        body.spawn(tab_content()).with_children(|frame| {
                                            frame
                                                .spawn(recessed_surface(
                                                    inventory_grid_node(),
                                                    PANEL_INSET_BG,
                                                ))
                                                .with_children(spawn_inventory_grid);
                                        });
                                    });
                            } else {
                                panel
                                    .spawn(inventory_grid_node())
                                    .with_children(spawn_inventory_grid);
                            }
                            panel.spawn((
                                text("", 12.0, crate::game::ui::components::CONTROL_TEXT),
                                crate::game::ui::features::inventory::ItemInspection,
                                Pickable::IGNORE,
                            ));
                            panel.spawn(crate::game::ui::components::localized_text(
                                "inventory.hotbar",
                                14.0,
                                crate::game::ui::components::CONTROL_TEXT,
                            ));
                            panel.spawn(inventory_grid_node()).with_children(|bar| {
                                for index in 0..HOTBAR_SLOTS {
                                    spawn_slot(bar, SlotArea::Hotbar, index);
                                }
                            });
                            panel.spawn(crate::game::ui::components::localized_text(
                                "inventory.help",
                                11.0,
                                crate::game::ui::components::STATUS_TEXT,
                            ));
                        });
                });
        },
    );
}

/// 背包网格沿用固定槽位间距，页签模式额外由灰框包住凹槽。
fn inventory_grid_node() -> Node {
    Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        row_gap: Val::Px(INVENTORY_SLOT_GAP),
        column_gap: Val::Px(INVENTORY_SLOT_GAP),
        padding: UiRect::all(Val::Px(INVENTORY_TRAY_PADDING)),
        ..default()
    }
}

/// 向背包内容区挂载所有可交互的物品槽。
fn spawn_inventory_grid(grid: &mut ChildSpawnerCommands) {
    for index in 0..BACKPACK_SLOTS {
        spawn_slot(grid, SlotArea::Backpack, index);
    }
}

/// 手持物品预览：纯 Icon，居中跟在光标下
pub fn spawn_carried_label(root: &mut ChildSpawnerCommands) {
    let size = default_button_size(46.0);
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Px(size),
            height: Val::Px(size),
            display: Display::None,
            ..default()
        },
        ImageNode::default(),
        BackgroundColor(Color::NONE),
        ZIndex(10_000),
        GlobalZIndex(10_000),
        Pickable::IGNORE,
        CarriedItemPreview,
    ));
}

pub fn spawn_item_tooltip(root: &mut ChildSpawnerCommands) {
    // 约十余汉字宽，超出换行
    const MAX_WIDTH: f32 = 252.0;
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            display: Display::None,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            max_width: Val::Px(MAX_WIDTH),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BorderColor::all(Color::srgba(0.72, 0.82, 0.88, 0.75)),
        BackgroundColor(Color::srgba(0.05, 0.06, 0.07, 0.92)),
        GlobalZIndex(30_000),
        Visibility::Hidden,
        Pickable::IGNORE,
        ItemTooltip,
    ))
    .with_children(|tooltip| {
        tooltip.spawn((
            text("", 14.0, Color::WHITE),
            ItemTooltipName,
            Pickable::IGNORE,
            Node {
                max_width: Val::Percent(100.0),
                ..default()
            },
        ));
        tooltip.spawn((
            text("", 12.0, Color::srgb(0.62, 0.62, 0.60)),
            ItemTooltipDescription,
            Pickable::IGNORE,
            Node {
                max_width: Val::Percent(100.0),
                ..default()
            },
        ));
    });
}
