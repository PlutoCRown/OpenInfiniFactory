use bevy::prelude::*;

use super::button::{BUTTON_BG, ButtonSkin, raised_border, text_button};

/// 常态页签透明，让选中下划线承担导航反馈。
pub const TAB_PANEL_BG: Color = Color::NONE;

/// 选中页签底部的短下划线。
#[derive(Component)]
pub struct TabJoin;

/// 页签紧邻排列，轨道留出左右与顶部边距。
pub fn tab_bar() -> impl Bundle {
    Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::FlexEnd,
        padding: UiRect {
            left: Val::Px(16.0),
            right: Val::Px(16.0),
            top: Val::Px(12.0),
            ..default()
        },
        flex_shrink: 0.0,
        ..default()
    }
}

/// 页签使用原生按钮交互，底部标记独立于标签布局。
pub fn tab_button(style: Node) -> impl Bundle {
    (
        text_button(style, raised_border(), BUTTON_BG),
        ButtonSkin {
            tab: true,
            ..default()
        },
        ZIndex(1),
        children![(
            TabJoin,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::ZERO,
                left: Val::Px(4.0),
                right: Val::Px(4.0),
                height: Val::Px(3.0),
                ..default()
            },
            BackgroundColor(super::surface::CONTROL_TEXT),
            Visibility::Hidden,
            Pickable::IGNORE,
        )],
    )
}

/// 页签内容区使用细线分隔并保留阅读边距。
pub fn tab_content() -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            min_height: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(Val::Px(1.0)),
            padding: UiRect::all(Val::Px(12.0)),
            ..default()
        },
        BackgroundColor(TAB_PANEL_BG),
        BorderColor::all(Color::srgb_u8(193, 201, 199)),
    )
}
