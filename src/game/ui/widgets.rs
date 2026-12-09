use crate::shared::config::GameConfig;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use crate::game::blocks::BlockPresent;

use super::components::{
    BUTTON_BG, default_button_size, default_font_size, localized_text, menu_button, raised_border,
    slider_bundle, slider_fill, slider_knob, tab_button, text_button,
};
use super::types::{
    AreaKind, DropdownSurface, InventoryItem, InventorySlot, KeyBindingButton, SettingsAction,
    SettingsDropdown, SettingsDropdownLabel, SettingsDropdownList, SettingsField,
    SettingsSliderFill, SettingsSliderKnob, SettingsText, SettingsTextKind, SettingsValueText,
    SlotArea, UiActionLabel,
};

fn label_text(value: impl Into<String>, font_size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: default_font_size(font_size),
            ..default()
        },
        TextColor(color),
    )
}

fn plain_node(style: Node) -> impl Bundle {
    (style, BackgroundColor(Color::NONE))
}

pub(super) fn spawn_slot(parent: &mut ChildSpawnerCommands, area: SlotArea, index: usize) {
    // 凹槽物品格：不挂 HoverButton，避免移出后被全局按钮逻辑改成凸起边框
    parent
        .spawn((
            Button,
            bevy::picking::hover::Hovered::default(),
            crate::game::ui::components::slot_surface(Node {
                width: Val::Px(default_button_size(54.0)),
                height: Val::Px(default_button_size(54.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            }),
            InventorySlot { area, index },
        ))
        .with_children(|slot| {
            // 绝对定位 + 小边距，避免和文字抢 flex、并保持居中
            const ICON_INSET: f32 = 0.0;
            slot.spawn((
                ImageNode::default(),
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(ICON_INSET),
                    right: Val::Px(ICON_INSET),
                    top: Val::Px(ICON_INSET),
                    bottom: Val::Px(ICON_INSET),
                    ..default()
                },
            ));
            if area == SlotArea::Hotbar {
                slot.spawn((
                    label_text(
                        (index + 1).to_string(),
                        10.0,
                        crate::game::ui::components::CONTROL_TEXT,
                    ),
                    crate::game::ui::features::inventory::SlotNumber,
                    ZIndex(1),
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(5.0),
                        top: Val::Px(2.0),
                        ..default()
                    },
                ));
            }
            slot.spawn((
                label_text("", 12.0, crate::game::ui::components::CONTROL_TEXT),
                Pickable::IGNORE,
                TextLayout::justify(Justify::Center),
                Node {
                    margin: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
            ));
        });
}

pub(super) fn spawn_localized_settings_button(
    parent: &mut ChildSpawnerCommands,
    action: SettingsAction,
) {
    let is_binding = matches!(action, SettingsAction::Bind(_));
    let is_debug_http = matches!(action, SettingsAction::StartDebugHttp);
    let key = action.label_key();
    let width = if is_binding || matches!(action, SettingsAction::OpenVirtualLayout) {
        Val::Percent(100.0)
    } else {
        Val::Auto
    };
    let mut button = parent.spawn((
        text_button(
            Node {
                width,
                height: Val::Px(default_button_size(36.0)),
                flex_shrink: 0.0,
                ..default()
            },
            raised_border(),
            BUTTON_BG,
        ),
        action,
    ));
    if let SettingsAction::Bind(action) = action {
        button.insert(KeyBindingButton(action));
    }
    button.with_children(|button| {
        if is_binding {
            button.spawn((
                label_text("", 14.0, Color::WHITE),
                SettingsText(SettingsTextKind::KeyBinding),
            ));
        } else if is_debug_http {
            button.spawn((
                label_text("", 14.0, Color::WHITE),
                SettingsText(SettingsTextKind::DebugHttp),
            ));
        } else {
            button.spawn((
                localized_text(key, 14.0, Color::WHITE),
                TextLayout::no_wrap(),
            ));
        }
    });
}

/// 设置页签使用连续轨道和独立的选中连接面。
pub(super) fn spawn_settings_tab(parent: &mut ChildSpawnerCommands, action: SettingsAction) {
    let key = action.label_key();
    parent
        .spawn((
            tab_button(Node {
                width: Val::Px(default_button_size(150.0)),
                min_width: Val::Px(0.0),
                height: Val::Px(default_button_size(42.0)),
                ..default()
            }),
            action,
        ))
        .with_children(|tab| {
            tab.spawn(localized_text(key, 15.0, Color::WHITE))
                .insert(TextFont {
                    font_size: default_font_size(15.0),
                    weight: FontWeight::SEMIBOLD,
                    ..default()
                });
        });
}

pub(super) fn spawn_settings_slider(
    parent: &mut ChildSpawnerCommands,
    field: SettingsField,
    settings: &GameConfig,
) {
    let percent = field.percent(settings);
    parent
        .spawn(slider_bundle(SettingsAction::Field(field), percent))
        .with_children(|track| {
            track.spawn((slider_fill(percent), SettingsSliderFill(field)));
            track.spawn((slider_knob(percent), SettingsSliderKnob(field)));
        });
}

pub(super) fn spawn_settings_slider_value(parent: &mut ChildSpawnerCommands, field: SettingsField) {
    parent
        .spawn(plain_node(Node {
            position_type: PositionType::Absolute,
            right: Val::ZERO,
            top: Val::ZERO,
            height: Val::Px(default_button_size(40.0)),
            flex_shrink: 0.0,
            display: Display::Flex,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexEnd,
            ..default()
        }))
        .with_children(|cell| {
            cell.spawn((
                label_text("", 13.0, crate::game::ui::components::CONTROL_TEXT),
                TextLayout::justify(Justify::Right),
                SettingsValueText(field),
            ));
        });
}

const DROPDOWN_CHEVRON_COLOR: Color = crate::game::ui::components::CONTROL_TEXT;
/// 设置下拉约五字宽（含内边距与箭头）
const SETTINGS_DROPDOWN_MAX_WIDTH: f32 = 160.0;

pub(super) fn spawn_settings_dropdown(
    parent: &mut ChildSpawnerCommands,
    dropdown: SettingsDropdown,
) {
    parent
        .spawn((
            plain_node(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::Flex,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                position_type: PositionType::Relative,
                ..default()
            }),
            ZIndex(300),
        ))
        .with_children(|container| {
            container
                .spawn((
                    text_button(
                        Node {
                            width: Val::Percent(100.0),
                            max_width: Val::Px(SETTINGS_DROPDOWN_MAX_WIDTH),
                            height: Val::Px(default_button_size(36.0)),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        raised_border(),
                        BUTTON_BG,
                    ),
                    SettingsAction::ToggleDropdown(dropdown),
                    DropdownSurface,
                ))
                .with_children(|button| {
                    button
                        .spawn(plain_node(Node {
                            width: Val::Percent(100.0),
                            display: Display::Flex,
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: Val::Px(10.0),
                            overflow: Overflow::clip(),
                            ..default()
                        }))
                        .with_children(|row| {
                            row.spawn((
                                label_text("", 14.0, Color::WHITE),
                                SettingsDropdownLabel(dropdown),
                                Node {
                                    flex_grow: 1.0,
                                    flex_shrink: 1.0,
                                    min_width: Val::Px(0.0),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                            ));
                            spawn_dropdown_chevron(row);
                        });
                });
        });
}

/// 横向单选按钮组（内容宽，靠右对齐）
pub(super) fn spawn_settings_radio_group(
    parent: &mut ChildSpawnerCommands,
    options: impl IntoIterator<Item = (String, SettingsAction)>,
) {
    parent
        .spawn(plain_node(Node {
            width: Val::Percent(100.0),
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(4.0),
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(6.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexStart,
            ..default()
        }))
        .with_children(|row| {
            for (label, action) in options {
                row.spawn((
                    text_button(
                        Node {
                            height: Val::Px(default_button_size(36.0)),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        raised_border(),
                        BUTTON_BG,
                    ),
                    action,
                ))
                .with_children(|button| {
                    button.spawn((label_text(label, 14.0, Color::WHITE), TextLayout::no_wrap()));
                });
            }
        });
}

fn spawn_dropdown_chevron(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(plain_node(Node {
            width: Val::Px(12.0),
            height: Val::Px(8.0),
            flex_shrink: 0.0,
            position_type: PositionType::Relative,
            ..default()
        }))
        .with_children(|chevron| {
            chevron.spawn((
                dropdown_chevron_line(Val::Px(0.0), Val::Px(1.0), 45.0),
                Pickable::IGNORE,
            ));
            chevron.spawn((
                dropdown_chevron_line(Val::Auto, Val::Px(1.0), -45.0),
                Pickable::IGNORE,
            ));
        });
}

fn dropdown_chevron_line(anchor: Val, top: Val, degrees: f32) -> impl Bundle {
    let mut node = Node {
        position_type: PositionType::Absolute,
        top,
        width: Val::Px(7.0),
        height: Val::Px(2.0),
        ..default()
    };
    if matches!(anchor, Val::Auto) {
        node.right = Val::Px(0.0);
    } else {
        node.left = anchor;
    }

    (
        node,
        BackgroundColor(DROPDOWN_CHEVRON_COLOR),
        UiTransform::from_rotation(Rot2::degrees(degrees)),
    )
}

pub(super) fn spawn_settings_dropdown_list(
    parent: &mut ChildSpawnerCommands,
    dropdown: SettingsDropdown,
    options: impl IntoIterator<Item = (String, SettingsAction)>,
) {
    parent
        .spawn((
            dropdown_list_node(),
            GlobalZIndex(20_000),
            SettingsDropdownList(dropdown),
            DropdownSurface,
        ))
        .with_children(|list| {
            for (label, action) in options {
                spawn_dropdown_option(list, label, action);
            }
        });
}

fn dropdown_list_node() -> impl Bundle {
    (
        Node {
            width: Val::Px(260.0),
            display: Display::None,
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(5.0),
            padding: UiRect::all(Val::Px(8.0)),
            border: UiRect::ZERO,
            ..default()
        },
        crate::game::ui::components::CutSurface::Panel,
        crate::game::ui::components::FaceColor(Color::srgb_u8(250, 250, 246)),
        BorderColor::all(Color::srgb_u8(100, 113, 112)),
        Visibility::Hidden,
    )
}

fn spawn_dropdown_option<A>(parent: &mut ChildSpawnerCommands, label: String, action: A)
where
    A: Component + Copy,
{
    parent
        .spawn((menu_button(32.0), action))
        .with_children(|button| {
            button.spawn(label_text(label, 13.0, Color::WHITE));
        });
}

pub(super) fn slot_color(item: InventoryItem) -> Color {
    match item {
        InventoryItem::Area(AreaKind::Selection) => Color::srgb(0.22, 0.66, 0.62),
        InventoryItem::LightPanel => Color::srgb(0.92, 0.92, 0.95),
        InventoryItem::Block(kind) => kind.item_slot_color(),
    }
}

pub(super) fn short_item_name(item: InventoryItem) -> &'static str {
    match item {
        InventoryItem::Area(AreaKind::Selection) => "short.area.selection",
        InventoryItem::LightPanel => "short.item.light_panel",
        InventoryItem::Block(kind) => kind.short_name_key(),
    }
}
