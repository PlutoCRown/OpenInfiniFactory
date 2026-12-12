use crate::shared::i18n::I18n;
use bevy::prelude::*;

use super::super::components::form::{INVENTORY_SLOT_SIZE, spawn_slot};
use super::super::components::{
    INVENTORY_SLOT_GAP, INVENTORY_TRAY_PADDING, PanelOptions, compact_raised_panel,
    default_button_size, hidden_overlay, inventory_tray_row_bundle, scroll_container,
    scroll_content, spawn_panel_with_title, tab_bar, tab_button, text, weighted_text,
};
use super::super::types::{
    BACKPACK_SLOTS, CarriedItemPreview, HOTBAR_SLOTS, HudPart, ItemTooltip, ItemTooltipDescription,
    ItemTooltipName, PanelCloseButton, PanelVisibility, SlotArea,
};
use crate::game::state::{BuilderMode, WorldEntryMode};

use crate::game::ui::features::inventory::{
    InventoryTabButton, InventoryTitleText, inventory_title,
};
use crate::game::ui::types::FreeInventoryTab;

/// 面板外边距和滚动区留白左右对称，两组网格共用九列。
fn inventory_panel_width() -> Val {
    let slot = default_button_size(INVENTORY_SLOT_SIZE);
    let grid = HOTBAR_SLOTS as f32 * slot + (HOTBAR_SLOTS - 1) as f32 * INVENTORY_SLOT_GAP;
    px(grid + 2.0 * (8.0 + INVENTORY_TRAY_PADDING))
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
        spawn_slot(
            bar,
            SlotArea::Hotbar,
            index,
            px(default_button_size(INVENTORY_SLOT_SIZE)),
        );
    }
}

/// 背包和快捷栏共用列宽，自由模式在上方提供分类页签。
pub fn spawn_inventory_panel(
    locale: &I18n,
    root: &mut ChildSpawnerCommands,
    builder_mode: BuilderMode,
    entry: WorldEntryMode,
) {
    let tabbed = entry == WorldEntryMode::Free;
    let options = PanelOptions::new(inventory_panel_width(), "inventory.title")
        .start_hidden()
        .closable()
        .flat_content();
    spawn_panel_with_title(
        root,
        options,
        PanelVisibility::Inventory,
        inventory_title(locale, entry, builder_mode),
        InventoryTitleText,
        PanelCloseButton,
        |panel| {
            panel.spawn(scroll_container()).with_children(|scroll| {
                scroll
                    .spawn(scroll_content(INVENTORY_TRAY_PADDING))
                    .with_children(|body| {
                        if tabbed {
                            spawn_inventory_tabs(body, locale);
                        }
                        spawn_inventory_grid(body, SlotArea::Backpack, BACKPACK_SLOTS);
                        spawn_inventory_grid(body, SlotArea::Hotbar, HOTBAR_SLOTS);
                    });
            });
        },
    );
}

/// 自由模式切换物品目录时复用同一个网格。
fn spawn_inventory_tabs(body: &mut ChildSpawnerCommands, locale: &I18n) {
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
}

/// 窄屏下九列等比缩小，快捷栏与背包之间只用留白分隔。
fn spawn_inventory_grid(body: &mut ChildSpawnerCommands, area: SlotArea, count: usize) {
    body.spawn(Node {
        display: Display::Grid,
        width: percent(100),
        grid_template_columns: vec![RepeatedGridTrack::flex(HOTBAR_SLOTS as u16, 1.0)],
        column_gap: px(INVENTORY_SLOT_GAP),
        row_gap: px(INVENTORY_SLOT_GAP),
        flex_shrink: 0.,
        margin: if area == SlotArea::Hotbar {
            UiRect::vertical(px(8))
        } else {
            default()
        },
        ..default()
    })
    .with_children(|grid| {
        for index in 0..count {
            spawn_slot(grid, area, index, percent(100));
        }
    });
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
