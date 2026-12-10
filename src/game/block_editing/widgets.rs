use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use super::spec::{Action, Field, Slot};

use crate::game::ui::components::{
    BUTTON_BG, CONTROL_TEXT, FaceColor, default_button_size, hover_border, inset_border,
    localized_text, menu_button, slot_button, slot_icon, styled_button, text, transparent_node,
};
use crate::game::ui::core::DropdownSurface;

/// 材料图标凹槽：面板当前格与悬浮选项共用，靠 Hovered 刷 hover，不挂 HoverButton
#[derive(Component, Clone, Copy)]
pub struct MaterialIconSlot;

/// 凹槽不可点选（如验收器该面不可附着）：悬停不变亮，由业务刷暗色
#[derive(Component, Clone, Copy)]
pub struct MaterialIconSlotBlocked;

/// 按字段生成步进器或切换按钮，控件布局与字段值分开。
pub(super) fn spawn_stepper(row: &mut ChildSpawnerCommands, field: Field, numbered: bool) {
    let button = |row: &mut ChildSpawnerCommands, forward, label| {
        row.spawn((menu_button(36.0), Action::Step(field, forward)))
            .with_children(|button| {
                button.spawn(localized_text(label, 14.0, Color::WHITE));
            });
    };
    let mode = matches!(field, Field::Mode);
    button(
        row,
        false,
        if mode {
            "button.generator_mode"
        } else {
            "button.period_down"
        },
    );
    if numbered {
        row.spawn((
            text("", 24.0, CONTROL_TEXT),
            TextLayout::justify(Justify::Center),
            Node {
                width: Val::Px(42.0),
                ..default()
            },
            field,
        ));
    } else {
        row.spawn((text("", 18.0, CONTROL_TEXT), field));
    }
    if !mode {
        button(row, true, "button.period_up");
    }
}

/// 普通属性带帮助提示，告示牌居中，图案行固定高度。
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Row {
    Property,
    Centered,
    Pattern,
}

impl Row {
    /// 保持各类属性名与控件的对齐方式，允许长标签换行。
    pub fn spawn(
        self,
        panel: &mut ChildSpawnerCommands,
        label: &'static str,
        tag: impl Bundle,
        controls: impl FnOnce(&mut ChildSpawnerCommands),
    ) {
        let mut style = Node {
            width: Val::Percent(100.0),
            column_gap: Val::Px(10.0),
            align_items: AlignItems::Center,
            ..default()
        };
        let mut caption = Node::default();
        let height = Val::Px(default_button_size(40.0));
        if self == Self::Pattern {
            style.height = height;
            caption.width = Val::Px(110.0);
        } else {
            style.min_height = height;
            style.flex_wrap = FlexWrap::Wrap;
            style.row_gap = Val::Px(4.0);
            if self == Self::Centered {
                style.justify_content = JustifyContent::Center;
            } else {
                caption.min_width = Val::Px(110.0);
            }
        }
        panel
            .spawn((transparent_node(style), tag))
            .with_children(|row| {
                row.spawn((localized_text(label, 16.0, CONTROL_TEXT), caption));
                if self == Self::Property {
                    crate::game::ui::components::spawn_help(row, label);
                }
                controls(row);
            });
    }
}

/// 使用带箭头的按钮展开文本选项列表。
pub(super) fn spawn_text_dropdown_toggle(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Node {
                width: Val::Px(230.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                position_type: PositionType::Relative,
                ..default()
            },
            BackgroundColor(Color::NONE),
            ZIndex(300),
        ))
        .with_children(|container| {
            container
                .spawn((
                    styled_button(
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(default_button_size(34.0)),
                            padding: UiRect::horizontal(Val::Px(12.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            ..default()
                        },
                        Color::srgb(0.38, 0.39, 0.40),
                        BUTTON_BG,
                    ),
                    Slot::Pair,
                    DropdownSurface,
                ))
                .with_children(|button| {
                    button.spawn((text("", 14.0, Color::WHITE), Field::Pair));
                    button.spawn(text("⌄", 12.0, Color::srgb(0.72, 0.80, 0.84)));
                });
        });
}

/// 当前槽与菜单选项使用同一图标按钮，悬停提示由绑定值提供。
pub(super) fn spawn_icon(
    parent: &mut ChildSpawnerCommands,
    marker: impl Bundle,
    tip: Option<crate::game::ui::types::HoverTooltip>,
) {
    let mut button = parent.spawn((slot_button(54.0), MaterialIconSlot, marker));
    if let Some(tip) = tip {
        button.insert(tip);
    }
    button.with_child(slot_icon());
}

/// 更新格子子节点上的图标贴图
pub fn update_slot_icon(
    children: &Children,
    icon: Option<Handle<Image>>,
    icon_query: &mut Query<&mut ImageNode>,
) {
    for child in children.iter() {
        if let Ok(mut image) = icon_query.get_mut(child) {
            *image = icon.map(ImageNode::new).unwrap_or_default();
            break;
        }
    }
}

/// 材料凹槽悬停：亮一点背景 + hover 边框，移出恢复凹槽；Blocked 保持暗色
pub fn update_material_slot_hover(
    mut slots: Query<
        (
            &Hovered,
            Has<MaterialIconSlotBlocked>,
            &mut FaceColor,
            &mut BorderColor,
        ),
        With<MaterialIconSlot>,
    >,
) {
    for (interaction, blocked, mut background, mut border) in &mut slots {
        let hovered = !blocked && interaction.get();
        let color = if blocked {
            Color::srgb(0.14, 0.14, 0.14)
        } else if hovered {
            Color::srgb_u8(207, 221, 216)
        } else {
            Color::srgb_u8(226, 232, 229)
        };
        background.set_if_neq(color.into());
        border.set_if_neq(if hovered {
            hover_border()
        } else {
            inset_border()
        });
    }
}

/// 图标网格和动态配对列表共用浮层边框、初始显隐及层级。
pub(crate) fn dropdown_list(columns: bool) -> impl Bundle {
    let mut node = Node {
        display: Display::None,
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        top: Val::Px(0.0),
        padding: UiRect::all(Val::Px(8.0)),
        ..default()
    };
    if columns {
        // 一行 5 格：5×槽宽 + 4×间距 + 两侧 padding
        node.width = Val::Px(5.0 * default_button_size(54.0) + 4.0 * 4.0 + 16.0);
        node.flex_wrap = FlexWrap::Wrap;
        node.row_gap = Val::Px(4.0);
        node.column_gap = Val::Px(4.0);
    } else {
        node.width = Val::Px(230.0);
        node.flex_direction = FlexDirection::Column;
        node.row_gap = Val::Px(3.0);
    }
    (
        node,
        crate::game::ui::components::CutSurface::Panel,
        FaceColor(Color::srgb_u8(250, 250, 246)),
        BorderColor::all(Color::srgb_u8(100, 113, 112)),
        Visibility::Hidden,
        GlobalZIndex(20_000),
        DropdownSurface,
    )
}

/// 构建告示和传送块共用的可点击名称与编辑按钮。
pub(super) fn spawn_name_field(
    row: &mut ChildSpawnerCommands,
    field: crate::game::ui::core::text_input::NameField,
    label: Field,
    placeholder: &'static str,
    font_size: f32,
) {
    use crate::game::ui::components::{button_border, raised_border, spawn_edit_icon};
    row.spawn((
        Node {
            min_width: Val::Px(160.0),
            column_gap: Val::Px(8.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        field,
        Action::Name(label),
        Pickable::default(),
    ))
    .with_children(|field| {
        field.spawn((
            Pickable::IGNORE,
            text(placeholder, font_size, CONTROL_TEXT),
            label,
        ));
        let size = Val::Px(default_button_size(36.0));
        field
            .spawn((
                styled_button(
                    Node {
                        width: size,
                        height: size,
                        border: button_border(),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        flex_shrink: 0.0,
                        ..default()
                    },
                    raised_border(),
                    BUTTON_BG,
                ),
                Action::Name(label),
            ))
            .with_children(|button| {
                spawn_edit_icon(button, 16.0);
            });
    });
}
