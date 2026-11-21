use bevy::input::touch::Touches;
use bevy::picking::hover::{HoverMap, Hovered};
use bevy::picking::pointer::PointerId;
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use bevy::window::PrimaryWindow;

use crate::game::state::{BuilderMode, PlacementState, SolutionState, WorldEntryMode};
use crate::game::ui::access::{UiContext, i18n};
use crate::game::ui::components::{
    ButtonSkin, default_button_size, hover_border, inset_border, window_to_ui,
};
use crate::game::ui::core::UiNavigation;
use crate::game::ui::features::inventory::InventoryTabButton;
use crate::game::ui::types::{
    AreaKind, CarriedItem, CarriedItemPreview, FreeInventoryTab, HoverTooltip, InventoryItem,
    InventoryItems, InventorySlot, ItemTooltip, ItemTooltipDescription, ItemTooltipName, SlotArea,
};
use crate::game::ui::widgets::{short_item_name, slot_color};
use crate::game::world::rendering::BlockIconAssets;
use crate::shared::touch_profile::TouchProfile;

use super::types::{InventoryTitleText, TouchInventoryState};

/// 背包槽位上次绘制的最小状态，用于定向更新交互样式。
#[derive(Default)]
pub(super) struct InventorySlotRenderState {
    initialized: bool,
    selected: usize,
    had_block_icons: bool,
    slot_count: usize,
    hovered: Option<Entity>,
    touch_selected: Option<usize>,
}

fn builder_mode_key(mode: BuilderMode) -> &'static str {
    match mode {
        BuilderMode::Edit => "mode.edit",
        BuilderMode::Play => "mode.play",
    }
}

pub(super) fn update_inventory_title(
    ui_context: UiContext,
    builder_mode: Res<BuilderMode>,
    solution_state: Res<SolutionState>,
    mut titles: Query<&mut Text, With<InventoryTitleText>>,
    added: Query<(), Added<InventoryTitleText>>,
) {
    let locale_changed = ui_context.locale_changed();
    let _ui_scope = ui_context.enter();
    if !builder_mode.is_changed()
        && !solution_state.is_changed()
        && !locale_changed
        && added.is_empty()
    {
        return;
    }
    let mode = i18n.t(match solution_state.entry {
        WorldEntryMode::Free => "save.kind.free",
        _ => builder_mode_key(*builder_mode),
    });
    for mut text in &mut titles {
        text.0 = i18n.fmt("inventory.title", &[("mode", mode.as_str())]);
    }
}

/// Free 背包声明页签选中状态，交互外观由公共页签组件更新。
pub(super) fn update_inventory_tabs(
    free_tab: Res<FreeInventoryTab>,
    solution_state: Res<SolutionState>,
    mut tabs: Query<(&InventoryTabButton, &mut ButtonSkin)>,
    added: Query<(), Added<InventoryTabButton>>,
) {
    if solution_state.entry != WorldEntryMode::Free {
        return;
    }
    if !free_tab.is_changed() && added.is_empty() {
        return;
    }
    for (button, mut skin) in &mut tabs {
        skin.set_if_neq(ButtonSkin {
            tab: true,
            selected: button.0 == *free_tab,
            ..default()
        });
    }
}

/// 物品格内容与选中/悬停样式：只在相关状态变化时刷新，不跟鼠标每帧重绘
pub(super) fn update_inventory_slots(
    ui_context: UiContext,
    placement: Res<PlacementState>,
    inventory: Res<InventoryItems>,
    touch: Res<TouchProfile>,
    touch_inventory: Res<TouchInventoryState>,
    block_icons: Option<Res<BlockIconAssets>>,
    mut commands: Commands,
    mut render_state: Local<InventorySlotRenderState>,
    interaction_changes: Query<
        (Entity, &Hovered),
        (Changed<Hovered>, With<InventorySlot>, With<Button>),
    >,
    mut slot_query: Query<
        (
            Entity,
            &InventorySlot,
            &Hovered,
            &Children,
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
            Option<&HoverTooltip>,
        ),
        (With<Button>, Without<ItemTooltip>),
    >,
    mut slot_texts: Query<
        &mut Text,
        (
            Without<CarriedItemPreview>,
            Without<ItemTooltipName>,
            Without<ItemTooltipDescription>,
        ),
    >,
    mut icons: Query<&mut ImageNode>,
) {
    let locale_changed = ui_context.locale_changed();
    let _ui_scope = ui_context.enter();
    let icons_ready = block_icons.is_some();
    let icons_became_ready = icons_ready && !render_state.had_block_icons;
    render_state.had_block_icons = icons_ready;
    let icons_changed = block_icons.as_ref().is_some_and(|icons| icons.is_changed());
    // PlacementState.target 几乎每帧变化，只跟踪快捷栏选中下标
    let selected_changed = !render_state.initialized || placement.selected != render_state.selected;
    let inventory_changed = !render_state.initialized || inventory.is_changed();
    let slot_count = slot_query.iter().len();
    // 背包按需挂载后 Slot 实体会增减，必须重新灌内容
    let slots_changed = !render_state.initialized || slot_count != render_state.slot_count;

    let mut hovered_entity = render_state.hovered;
    for (entity, interaction) in &interaction_changes {
        if interaction.get() {
            hovered_entity = Some(entity);
        } else if hovered_entity == Some(entity) {
            hovered_entity = None;
        }
    }
    let hover_changed = !render_state.initialized || hovered_entity != render_state.hovered;
    let touch_selected = touch_inventory.selected_backpack.map(|(index, _)| index);
    let touch_selected_changed =
        !render_state.initialized || touch_selected != render_state.touch_selected;

    if !inventory_changed
        && !selected_changed
        && !hover_changed
        && !icons_changed
        && !icons_became_ready
        && !slots_changed
        && !touch_selected_changed
        && !locale_changed
    {
        return;
    }
    let previous_hovered = render_state.hovered;
    let previous_selected = render_state.selected;
    let previous_touch_selected = render_state.touch_selected;
    render_state.initialized = true;
    render_state.selected = placement.selected;
    render_state.hovered = hovered_entity;
    render_state.slot_count = slot_count;
    render_state.touch_selected = touch_selected;

    let refresh_content =
        inventory_changed || icons_changed || icons_became_ready || slots_changed || locale_changed;

    for (entity, slot, interaction, children, mut node, mut background, mut border, tip) in
        &mut slot_query
    {
        let item = match slot.area {
            SlotArea::Hotbar => inventory.hotbar[slot.index],
            SlotArea::Backpack => inventory.backpack[slot.index],
        };
        let next = if slot.area == SlotArea::Backpack && item.is_none() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != next {
            node.display = next;
        }

        let refresh_style = refresh_content
            || Some(entity) == hovered_entity
            || Some(entity) == previous_hovered
            || (selected_changed
                && slot.area == SlotArea::Hotbar
                && (slot.index == placement.selected || slot.index == previous_selected))
            || (touch_selected_changed
                && slot.area == SlotArea::Backpack
                && (Some(slot.index) == touch_selected
                    || Some(slot.index) == previous_touch_selected));
        if !refresh_style && !refresh_content {
            continue;
        }

        let icon_handle = item.and_then(|item| match item {
            InventoryItem::Block(kind) => block_icons.as_deref().and_then(|icons| icons.get(kind)),
            InventoryItem::Area(AreaKind::Selection) => {
                block_icons.as_deref().and_then(|icons| icons.selection())
            }
            InventoryItem::LightPanel => {
                block_icons.as_deref().and_then(|icons| icons.light_panel())
            }
        });
        let has_icon = icon_handle.is_some();
        let hovered = interaction.get();
        let selected_hotbar = slot.area == SlotArea::Hotbar && slot.index == placement.selected;
        let selected_touch =
            touch.enabled && slot.area == SlotArea::Backpack && touch_selected == Some(slot.index);

        let next_background = slot_background(item, has_icon, hovered);
        let next_border = slot_border(selected_hotbar || selected_touch, hovered);
        background.set_if_neq(next_background);
        border.set_if_neq(next_border);

        let next_tip = item.map(|item| HoverTooltip {
            name_key: item.name_key(),
            description_key: item.description_key(),
        });
        match (tip.copied(), next_tip) {
            (Some(old), Some(new)) if old != new => {
                commands.entity(entity).insert(new);
            }
            (None, Some(new)) => {
                commands.entity(entity).insert(new);
            }
            (Some(_), None) => {
                commands.entity(entity).remove::<HoverTooltip>();
            }
            _ => {}
        }

        if !refresh_content {
            continue;
        }
        for child in children.iter() {
            if let Ok(mut text) = slot_texts.get_mut(child) {
                text.0 = if has_icon {
                    String::new()
                } else {
                    item.map(|kind| i18n.t(short_item_name(kind)))
                        .unwrap_or_default()
                };
            }
            if let Ok(mut image) = icons.get_mut(child) {
                *image = icon_handle.clone().map(ImageNode::new).unwrap_or_default();
            }
        }
    }
}

/// 通用悬停提示：任意挂了 HoverTooltip 的按钮；手持物品时隐藏
pub(super) fn update_item_tooltip(
    locale: Res<crate::shared::i18n::I18n>,
    carried: Res<CarriedItem>,
    touch: Res<TouchProfile>,
    ui_navigation: Res<UiNavigation>,
    ui_scale: Res<UiScale>,
    touch_inventory: Res<TouchInventoryState>,
    hover: Res<HoverMap>,
    targets: Query<&HoverTooltip>,
    parents: Query<&ChildOf>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut tooltip: Query<(&mut Node, &mut Visibility), (With<ItemTooltip>, Without<Button>)>,
    mut tooltip_name: Query<&mut Text, (With<ItemTooltipName>, Without<ItemTooltipDescription>)>,
    mut tooltip_desc: Query<&mut Text, (With<ItemTooltipDescription>, Without<ItemTooltipName>)>,
) {
    let Ok((mut node, mut visibility)) = tooltip.single_mut() else {
        return;
    };
    let tip = if touch.enabled {
        touch_inventory
            .selected_backpack
            .filter(|_| ui_navigation.is_inventory_open() && !touch_inventory.dragging)
            .map(|(_, item)| {
                (
                    HoverTooltip {
                        name_key: item.name_key(),
                        description_key: item.description_key(),
                    },
                    UiRect {
                        left: Val::Auto,
                        top: Val::Auto,
                        right: Val::Px(16.0),
                        bottom: Val::Px(84.0),
                    },
                )
            })
    } else if carried.item().is_none() {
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
        hit.zip(windows.single().ok().and_then(Window::cursor_position))
            .map(|(tip, cursor)| {
                let cursor = window_to_ui(cursor, &ui_scale);
                (
                    tip,
                    UiRect {
                        left: Val::Px(cursor.x + 16.0),
                        top: Val::Px(cursor.y + 16.0),
                        right: Val::Auto,
                        bottom: Val::Auto,
                    },
                )
            })
    } else {
        None
    };
    let Some((tip, position)) = tip else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    visibility.set_if_neq(Visibility::Visible);
    if (node.display, node.left, node.top, node.right, node.bottom)
        != (
            Display::Flex,
            position.left,
            position.top,
            position.right,
            position.bottom,
        )
    {
        node.display = Display::Flex;
        node.left = position.left;
        node.top = position.top;
        node.right = position.right;
        node.bottom = position.bottom;
    }
    for (text, key) in [
        (tooltip_name.single_mut(), tip.name_key),
        (tooltip_desc.single_mut(), tip.description_key),
    ] {
        let label = locale.t(key);
        if let Ok(mut text) = text
            && text.0 != label
        {
            label.clone_into(&mut text.0);
        }
    }
}

/// 手持物品预览：纯 Icon 居中跟光标，图标只在手持变化时更新
pub(super) fn update_carried_item_ui(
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

    let Some(item) = carried.item() else {
        if style.display != Display::None {
            style.display = Display::None;
            *image = ImageNode::default();
        }
        return;
    };

    let cursor = if touch.enabled {
        touch_inventory
            .drag_pointer_id
            .and_then(|pointer| pointer.get_touch_id())
            .and_then(|id| {
                touches
                    .get_pressed(id)
                    .map(|touch| touch.position() - touch_inventory.drag_grab_offset)
            })
            .or(touch_inventory.drag_pointer)
    } else {
        windows.single().ok().and_then(Window::cursor_position)
    };
    let Some(cursor) = cursor else {
        if style.display != Display::None {
            style.display = Display::None;
        }
        return;
    };

    // 图标中心对准光标，避免偏右下显得「不跟手」
    let cursor = window_to_ui(cursor, &ui_scale);
    let half = default_button_size(46.0) * 0.5;
    let next = Node {
        display: Display::Flex,
        left: Val::Px(cursor.x - half),
        top: Val::Px(cursor.y - half),
        ..style.clone()
    };
    style.set_if_neq(next);

    if !carried.is_changed() && !block_icons.as_ref().is_some_and(|icons| icons.is_changed()) {
        return;
    }

    let icon_handle = match item {
        InventoryItem::Block(kind) => block_icons.as_deref().and_then(|icons| icons.get(kind)),
        InventoryItem::Area(AreaKind::Selection) => {
            block_icons.as_deref().and_then(|icons| icons.selection())
        }
        InventoryItem::LightPanel => block_icons.as_deref().and_then(|icons| icons.light_panel()),
    };
    *image = icon_handle
        .map(|handle| ImageNode::new(handle.clone()))
        .unwrap_or_default();
}

fn slot_background(item: Option<InventoryItem>, has_icon: bool, hovered: bool) -> BackgroundColor {
    let base_color = item
        .map(slot_color)
        .unwrap_or(Color::srgb(0.255, 0.251, 0.251));
    if has_icon && hovered {
        Color::srgb(0.32, 0.31, 0.31).into()
    } else if has_icon {
        Color::srgb(0.255, 0.251, 0.251).into()
    } else if hovered && item.is_none() {
        Color::srgb(0.32, 0.31, 0.31).into()
    } else if hovered {
        base_color.with_alpha(1.0).into()
    } else {
        base_color.into()
    }
}

fn slot_border(selected_hotbar: bool, hovered: bool) -> BorderColor {
    if selected_hotbar {
        BorderColor {
            top: Color::srgb(1.0, 0.94, 0.80),
            left: Color::srgb(1.0, 0.94, 0.80),
            right: Color::srgb(0.36, 0.25, 0.12),
            bottom: Color::srgb(0.36, 0.25, 0.12),
        }
    } else if hovered {
        hover_border()
    } else {
        inset_border()
    }
}

/// 验证提示跟随当前命中，控件变化不依赖离开事件。
#[cfg(test)]
mod tooltip_tests {
    use super::*;
    use crate::shared::i18n::{I18n, Language};
    use bevy::picking::backend::HitData;

    /// 命中子控件时使用父按钮的提示，父按钮移除提示或销毁后立即隐藏。
    #[test]
    fn removed_tooltip_does_not_survive_its_owner() {
        let mut app = App::new();
        app.insert_resource(I18n::new(Language::English))
            .insert_resource(TouchProfile { enabled: false })
            .init_resource::<CarriedItem>()
            .init_resource::<UiNavigation>()
            .init_resource::<UiScale>()
            .init_resource::<TouchInventoryState>()
            .init_resource::<HoverMap>()
            .add_systems(Update, update_item_tooltip);
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::splat(10.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        let tooltip = app
            .world_mut()
            .spawn((ItemTooltip, Node::default(), Visibility::Hidden))
            .id();
        let name = app
            .world_mut()
            .spawn((ItemTooltipName, Text::default()))
            .id();
        let tip = HoverTooltip {
            name_key: "button.resume",
            description_key: "button.cancel",
        };
        let owner = app.world_mut().spawn(tip).id();
        let child = app.world_mut().spawn(ChildOf(owner)).id();
        app.world_mut()
            .resource_mut::<HoverMap>()
            .entry(PointerId::Mouse)
            .or_default()
            .insert(child, HitData::new(Entity::PLACEHOLDER, 0.0, None, None));
        app.update();
        assert_eq!(
            app.world().get::<Text>(name).unwrap().0,
            app.world().resource::<I18n>().t(tip.name_key)
        );
        assert_eq!(
            app.world().get::<Visibility>(tooltip),
            Some(&Visibility::Visible)
        );
        app.world_mut().entity_mut(owner).remove::<HoverTooltip>();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(tooltip),
            Some(&Visibility::Hidden)
        );
        app.world_mut().entity_mut(owner).insert(tip);
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(tooltip),
            Some(&Visibility::Visible)
        );
        app.world_mut().despawn(owner);
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(tooltip),
            Some(&Visibility::Hidden)
        );
    }
}
