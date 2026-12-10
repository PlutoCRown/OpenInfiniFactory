use bevy::input::touch::Touches;
use bevy::picking::hover::{HoverMap, Hovered};
use bevy::picking::pointer::PointerId;
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use bevy::window::PrimaryWindow;

use crate::game::state::{BuilderMode, PlacementState, SolutionState, WorldEntryMode};
use crate::game::ui::components::form::{short_item_name, show_if, slot_color};
use crate::game::ui::components::{
    ButtonSkin, CONTROL_TEXT, FaceColor, default_button_size, hover_border, inset_border,
    window_to_ui,
};
use crate::game::ui::core::UiNavigation;
use crate::game::ui::features::save_settings::SaveSettingsUiState;
use crate::game::ui::types::{
    CarriedItem, CarriedItemPreview, FreeInventoryTab, HoverTooltip, InventoryItem, InventoryItems,
    InventorySlot, ItemTooltip, ItemTooltipDescription, ItemTooltipName, SlotArea,
};
use crate::game::world::rendering::BlockIconAssets;
use crate::shared::i18n::I18n;
use crate::shared::touch_profile::TouchProfile;

use super::{
    InventoryTabButton, InventoryTitleText, SlotNumber, TouchInventoryState, inventory_title,
};

/// 仅在新建标题、切换语言或切换模式时同步标题。
pub(super) fn update_inventory_title(
    locale: Res<I18n>,
    builder_mode: Res<BuilderMode>,
    solution_state: Res<SolutionState>,
    mut titles: Query<(Ref<InventoryTitleText>, &mut Text)>,
) {
    let changed = builder_mode.is_changed() || solution_state.is_changed() || locale.is_changed();
    for (marker, mut text) in &mut titles {
        if changed || marker.is_added() {
            text.set_if_neq(Text::new(inventory_title(
                &locale,
                solution_state.entry,
                *builder_mode,
            )));
        }
    }
}

/// Free 背包声明页签选中状态，交互外观由公共页签组件更新。
pub(super) fn update_inventory_tabs(
    free_tab: Res<FreeInventoryTab>,
    solution_state: Res<SolutionState>,
    mut tabs: Query<(Ref<InventoryTabButton>, &mut ButtonSkin)>,
) {
    if solution_state.entry != WorldEntryMode::Free {
        return;
    }
    for (button, mut skin) in &mut tabs {
        if free_tab.is_changed() || button.is_added() {
            skin.set_if_neq(ButtonSkin {
                tab: true,
                selected: button.0 == *free_tab,
                ..default()
            });
        }
    }
}

/// 物品格内容与选中/悬停样式：只在相关状态变化时刷新，不跟鼠标每帧重绘
pub(super) fn update_inventory_slots(
    locale: Res<I18n>,
    placement: Res<PlacementState>,
    inventory: Res<InventoryItems>,
    block_icons: Option<Res<BlockIconAssets>>,
    mut commands: Commands,
    mut selected: Local<Option<usize>>,
    mut icons_ready: Local<bool>,
    mut slot_query: Query<
        (
            Entity,
            &InventorySlot,
            Ref<Hovered>,
            &Children,
            &mut FaceColor,
            &mut BorderColor,
            Option<&HoverTooltip>,
        ),
        (With<Button>, Without<ItemTooltip>),
    >,
    mut slot_texts: Query<&mut Text, Without<SlotNumber>>,
    mut icons: Query<&mut ImageNode>,
) {
    let refresh = locale.is_changed()
        || inventory.is_changed()
        || block_icons.as_ref().is_some_and(|icons| icons.is_changed())
        || *icons_ready != block_icons.is_some();
    *icons_ready = block_icons.is_some();
    let previous = selected.replace(placement.selected);
    for (entity, slot, interaction, children, mut background, mut border, tip) in &mut slot_query {
        // 每个槽位都处理自身的悬停变化，新增实体与同数量重挂也能更新。
        let refresh_content = refresh || interaction.is_added();
        let hotbar = slot.area == SlotArea::Hotbar;
        let selected = hotbar && slot.index == placement.selected;
        let was_selected = hotbar && previous == Some(slot.index);
        if !refresh_content && !interaction.is_changed() && selected == was_selected {
            continue;
        }
        let item = inventory.item(slot);
        let icon_handle = item.and_then(|item| item.icon(block_icons.as_deref()));
        let fallback = item.filter(|_| icon_handle.is_none());
        let hovered = interaction.get();
        background.set_if_neq(slot_background(fallback, hovered));
        border.set_if_neq(slot_border(selected, hovered));

        if !refresh_content {
            continue;
        }
        let next = item.map(InventoryItem::tooltip);
        if tip.copied() != next {
            if let Some(next) = next {
                commands.entity(entity).insert(next);
            } else {
                commands.entity(entity).remove::<HoverTooltip>();
            }
        }
        let handle = icon_handle.unwrap_or(bevy::image::TRANSPARENT_IMAGE_HANDLE);
        let label = fallback.map_or("", |kind| locale.t(short_item_name(kind)));
        for child in children.iter() {
            if let Ok(text) = slot_texts.get_mut(child) {
                set_label(text, label);
            }
            if let Ok(mut image) = icons.get_mut(child)
                && image.image != handle
            {
                image.image = handle.clone();
            }
        }
    }
}

/// 保留标签的字符串缓存，避免重复触发文字排版。
fn set_label(mut text: Mut<Text>, label: &str) {
    if text.0 != label {
        label.clone_into(&mut text.0);
    }
}

/// 通用悬停提示：任意挂了 HoverTooltip 的按钮；手持物品时隐藏
pub(super) fn update_item_tooltip(
    locale: Res<I18n>,
    carried: Res<CarriedItem>,
    touch: Res<TouchProfile>,
    ui_navigation: Res<UiNavigation>,
    ui_scale: Res<UiScale>,
    touch_inventory: Res<TouchInventoryState>,
    hover: Res<HoverMap>,
    targets: Query<&HoverTooltip>,
    scene: Option<Res<SaveSettingsUiState>>,
    parents: Query<&ChildOf>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut tooltip: Query<(&mut Node, &mut Visibility), (With<ItemTooltip>, Without<Button>)>,
    mut labels: Query<
        (&mut Text, Has<ItemTooltipName>),
        Or<(With<ItemTooltipName>, With<ItemTooltipDescription>)>,
    >,
) {
    let Ok((mut node, mut visibility)) = tooltip.single_mut() else {
        return;
    };
    let tip = if touch.enabled {
        touch_inventory
            .selected
            .filter(|_| ui_navigation.is_inventory_open() && touch_inventory.drag.is_none())
            .map(|item| {
                (
                    item.tooltip(),
                    UiRect::new(Val::Auto, px(16), Val::Auto, px(84)),
                )
            })
    } else if carried.item().is_none()
        && !(ui_navigation.is_save_settings_open()
            && scene.is_some_and(|s| s.held.is_some() || s.editing_filter))
    {
        let hit = hover.get(&PointerId::Mouse).and_then(|hits| {
            hits.iter()
                .filter_map(|(&entity, hit)| {
                    let tip = std::iter::once(entity)
                        .chain(parents.iter_ancestors(entity))
                        .find_map(|owner| targets.get(owner).ok())?;
                    Some((hit.depth, *tip))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, tip)| tip)
        });
        hit.and_then(|tip| {
            let window = windows.single().ok()?;
            let cursor = window_to_ui(window.cursor_position()?, &ui_scale);
            Some((
                tip,
                tooltip_position(cursor, window_to_ui(window.size(), &ui_scale)),
            ))
        })
    } else {
        None
    };
    show_if(&mut node, tip.is_some());
    let Some((tip, position)) = tip else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    visibility.set_if_neq(Visibility::Visible);
    place_overlay(&mut node, position);
    for (text, name) in &mut labels {
        let key = if name {
            tip.name_key
        } else {
            tip.description_key
        };
        set_label(text, locale.t(key));
    }
}

/// 鼠标附近预留十二像素，右侧或底部放不下时切到指针另一侧。
fn tooltip_position(cursor: Vec2, size: Vec2) -> UiRect {
    let remaining = size - cursor;
    let (left, right) = if remaining.x > 272.0 {
        (px(cursor.x + 12.0), Val::Auto)
    } else {
        (
            Val::Auto,
            px((remaining.x + 12.0).min((size.x - 260.0).max(0.0))),
        )
    };
    let (top, bottom) = if remaining.y > 180.0 {
        (px(cursor.y + 12.0), Val::Auto)
    } else {
        (Val::Auto, px(remaining.y + 12.0))
    };
    UiRect::new(left, right, top, bottom)
}

/// 指针未移动时避免让提示与手持图标触发布局更新。
fn place_overlay(node: &mut Mut<Node>, position: UiRect) {
    if UiRect::new(node.left, node.right, node.top, node.bottom) != position {
        node.left = position.left;
        node.right = position.right;
        node.top = position.top;
        node.bottom = position.bottom;
    }
}

/// 手持物品预览：纯 Icon 居中跟光标，图标只在手持变化时更新
pub(super) fn update_carried_item_ui(
    navigation: Res<UiNavigation>,
    scene: Option<Res<SaveSettingsUiState>>,
    carried: Res<CarriedItem>,
    touch: Res<TouchProfile>,
    touch_inventory: Res<TouchInventoryState>,
    touches: Res<Touches>,
    ui_scale: Res<UiScale>,
    block_icons: Option<Res<BlockIconAssets>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut preview: Query<(&mut Node, &mut ImageNode), With<CarriedItemPreview>>,
) {
    let Ok((mut style, mut image)) = preview.single_mut() else {
        return;
    };

    let item = if navigation.is_save_settings_open() {
        scene.as_ref().and_then(|s| s.held)
    } else {
        carried.item()
    };
    let Some(item) = item else {
        if style.display != Display::None {
            style.display = Display::None;
            *image = ImageNode::default();
        }
        return;
    };

    let cursor = if touch.enabled {
        touch_inventory
            .drag
            .and_then(|(pointer, offset)| {
                let touch = touches.get_pressed(pointer.get_touch_id()?)?;
                Some(touch.position() - offset)
            })
            .or(touch_inventory.pointer)
    } else {
        windows.single().ok().and_then(Window::cursor_position)
    };
    show_if(&mut style, cursor.is_some());
    let Some(cursor) = cursor else { return };
    let origin = window_to_ui(cursor, &ui_scale) - Vec2::splat(default_button_size(46.0) * 0.5);
    place_overlay(
        &mut style,
        UiRect::new(px(origin.x), Val::Auto, px(origin.y), Val::Auto),
    );
    let handle = item.icon(block_icons.as_deref()).unwrap_or_default();
    image
        .map_unchanged(|node| &mut node.image)
        .set_if_neq(handle);
}

/// 有图标时显示中性底色，纯文字物品使用各自的颜色。
fn slot_background(fallback: Option<InventoryItem>, hovered: bool) -> FaceColor {
    let color = match fallback {
        Some(item) if hovered => slot_color(item).with_alpha(1.0),
        Some(item) => slot_color(item),
        None if hovered => Color::srgb_u8(205, 221, 215),
        None => Color::srgb_u8(226, 232, 229),
    };
    color.into()
}

/// 选中描边优先于鼠标悬停反馈。
fn slot_border(selected_hotbar: bool, hovered: bool) -> BorderColor {
    if selected_hotbar {
        BorderColor::all(CONTROL_TEXT)
    } else if hovered {
        hover_border()
    } else {
        inset_border()
    }
}

/// 物品目录保留最近一次拾取的说明，放入快捷栏后仍可阅读。
pub(super) fn inspect_inventory_item(
    locale: Res<I18n>,
    carried: Res<CarriedItem>,
    placement: Res<PlacementState>,
    inventory: Res<InventoryItems>,
    mut last: Local<Option<InventoryItem>>,
    mut labels: Query<&mut Text, With<super::ItemInspection>>,
) {
    if let Some(item) = carried.item() {
        *last = Some(item);
    }
    let Some(item) = (*last).or(inventory.hotbar[placement.selected]) else {
        return;
    };
    let Ok(mut text) = labels.single_mut() else {
        return;
    };
    let name = locale.t(item.name_key());
    let desc = locale.t(item.description_key());
    if text.0.split_once('　') != Some((name, desc)) {
        text.0 = format!("{name}　{desc}");
    }
}
