use crate::shared::i18n::I18n;
use bevy::prelude::*;

use super::super::components::form::{INVENTORY_SLOT_SIZE, spawn_slot};
use super::super::components::{
    CONTROL_TEXT, INVENTORY_SLOT_GAP, INVENTORY_TRAY_PADDING, PANEL_INSET_BG, PanelOptions,
    STATUS_TEXT, compact_raised_panel, default_button_size, hidden_overlay, inventory_tray_node,
    inventory_tray_row_bundle, localized_text, recessed_surface, scroll_container, scroll_content,
    spawn_panel_with_title, tab_bar, tab_button, tab_content, text, weighted_text,
};
use super::super::types::{
    BACKPACK_SLOTS, CarriedItemPreview, HOTBAR_SLOTS, HudPart, ItemTooltip, ItemTooltipDescription,
    ItemTooltipName, PanelCloseButton, PanelVisibility, SlotArea,
};
use crate::game::state::{BuilderMode, WorldEntryMode};

use crate::game::ui::features::inventory::{
    InventoryTabButton, InventoryTitleText, ItemInspection, inventory_title,
};
use crate::game::ui::types::FreeInventoryTab;
use crate::shared::touch_profile::TouchProfile;

/// 每侧有两层 8 像素内边距和内外边框，页签框另占 6 像素。
fn inventory_panel_width(cols: usize, tabbed: bool) -> Val {
    let edge = INVENTORY_TRAY_PADDING + 2.0 * 8.0 + 3.0 + 4.0 + if tabbed { 6.0 } else { 0.0 };
    let slot = default_button_size(INVENTORY_SLOT_SIZE);
    px(cols as f32 * slot + (cols - 1) as f32 * INVENTORY_SLOT_GAP + 2.0 * edge)
}

/// 底部快捷栏位于视角层和虚拟按键之间，允许触屏直接选取。
pub fn spawn_hotbar(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::Center,
            ..default()
        },
        Pickable::IGNORE,
        HudPart::Hotbar,
    ))
    .with_children(|anchor| {
        crate::game::ui::features::gameplay_toast::spawn_gameplay_toast(anchor);
        // 高于视角层(0)、低于虚拟按键(10)，触屏才能点到快捷栏
        anchor
            .spawn((
                compact_raised_panel(Node {
                    padding: UiRect::all(Val::Px(3.0)),
                    ..default()
                }),
                GlobalZIndex(5),
                HudPart::Tray,
            ))
            .with_children(|outer| {
                outer
                    .spawn(inventory_tray_row_bundle())
                    .with_children(spawn_hotbar_slots);
            });
    });
}

/// 屏幕快捷栏与面板快捷栏共享同一组槽位。
fn spawn_hotbar_slots(bar: &mut ChildSpawnerCommands) {
    for index in 0..HOTBAR_SLOTS {
        spawn_slot(bar, SlotArea::Hotbar, index);
    }
}

/// 触控端每行九格，桌面端十格，自由模式额外挂载分类页签。
pub fn spawn_inventory_panel(
    locale: &I18n,
    root: &mut ChildSpawnerCommands,
    builder_mode: BuilderMode,
    entry: WorldEntryMode,
    touch: TouchProfile,
) {
    let tabbed = entry == WorldEntryMode::Free;
    let cols = if touch.enabled { HOTBAR_SLOTS } else { 10 };
    let mut options = PanelOptions::new(inventory_panel_width(cols, tabbed), "inventory.title")
        .start_hidden()
        .closable();
    options.flat_content = tabbed;
    spawn_panel_with_title(
        root,
        options,
        PanelVisibility::Inventory,
        inventory_title(locale, entry, builder_mode),
        InventoryTitleText,
        PanelCloseButton,
        |panel| {
            panel.spawn(scroll_container()).with_children(|scroll| {
                scroll.spawn(scroll_content(0.0)).with_children(|body| {
                    if tabbed {
                        body.spawn(Node {
                            width: percent(100),
                            flex_direction: FlexDirection::Column,
                            ..default()
                        })
                        .with_children(|tabs| spawn_free_inventory(tabs, locale));
                    } else {
                        body.spawn(inventory_grid_node())
                            .with_children(spawn_inventory_grid);
                    }
                    body.spawn((
                        text("", 12.0, CONTROL_TEXT),
                        ItemInspection,
                        Pickable::IGNORE,
                    ));
                    body.spawn(localized_text("inventory.hotbar", 14.0, CONTROL_TEXT));
                    body.spawn(inventory_grid_node())
                        .with_children(spawn_hotbar_slots);
                    body.spawn(localized_text("inventory.help", 11.0, STATUS_TEXT));
                });
            });
        },
    );
}

/// 自由模式切换物品目录时复用同一个网格。
fn spawn_free_inventory(body: &mut ChildSpawnerCommands, locale: &I18n) {
    body.spawn(tab_bar()).with_children(|tabs| {
        for (tab, key) in [
            (FreeInventoryTab::Edit, "mode.edit"),
            (FreeInventoryTab::Play, "mode.play"),
            (FreeInventoryTab::Material, "inventory.tab.material"),
        ] {
            let style = Node {
                height: px(default_button_size(36.0)),
                ..default()
            };
            tabs.spawn((tab_button(style), InventoryTabButton(tab)))
                .with_child(weighted_text(
                    locale.t(key),
                    13.,
                    Color::WHITE,
                    FontWeight::SEMIBOLD,
                ));
        }
    });
    body.spawn(tab_content()).with_children(|frame| {
        frame
            .spawn(recessed_surface(inventory_grid_node(), PANEL_INSET_BG))
            .with_children(spawn_inventory_grid);
    });
}

/// 背包网格沿用固定槽位间距，页签模式额外由灰框包住凹槽。
fn inventory_grid_node() -> Node {
    Node {
        width: Val::Percent(100.0),
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(INVENTORY_SLOT_GAP),
        ..inventory_tray_node()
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
            width: px(size),
            height: px(size),
            ..hidden_overlay()
        },
        ImageNode::default(),
        BackgroundColor(Color::NONE),
        ZIndex(10_000),
        GlobalZIndex(10_000),
        Pickable::IGNORE,
        CarriedItemPreview,
    ));
}

/// 名称和描述共用换行宽度，悬浮层不参与指针拾取。
pub fn spawn_item_tooltip(root: &mut ChildSpawnerCommands) {
    // 约十余汉字宽，超出换行
    const MAX_WIDTH: f32 = 252.0;
    root.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            max_width: Val::Px(MAX_WIDTH),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..hidden_overlay()
        },
        BorderColor::all(Color::srgba(0.72, 0.82, 0.88, 0.75)),
        BackgroundColor(Color::srgba(0.05, 0.06, 0.07, 0.92)),
        GlobalZIndex(30_000),
        Visibility::Hidden,
        Pickable::IGNORE,
        ItemTooltip,
    ))
    .with_children(|tooltip| {
        let label = |size, color| {
            (
                text("", size, color),
                Pickable::IGNORE,
                Node {
                    max_width: percent(100),
                    ..default()
                },
            )
        };
        tooltip.spawn((label(14.0, Color::WHITE), ItemTooltipName));
        tooltip.spawn((
            label(12.0, Color::srgb(0.62, 0.62, 0.60)),
            ItemTooltipDescription,
        ));
    });
}
