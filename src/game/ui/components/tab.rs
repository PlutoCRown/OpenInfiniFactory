use bevy::prelude::*;

use super::button::{BUTTON_BG, ButtonSkin, raised_border, text_button};

/// 页签选中面与下方内容框共享同一灰色，形成连续的实体表面。
pub const TAB_PANEL_BG: Color = Color::srgb_u8(65, 64, 64);

/// 选中页签跨过内容框顶边的连接片，不参与布局或鼠标命中。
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

/// 页签保留原生按钮交互，上圆角、连续底面和连接片使用独立外观。
pub fn tab_button(style: Node) -> impl Bundle {
    (
        text_button(
            Node {
                border_radius: BorderRadius {
                    top_left: Val::Px(5.0).into(),
                    top_right: Val::Px(5.0).into(),
                    ..default()
                },
                ..style
            },
            raised_border(),
            BUTTON_BG,
        ),
        ButtonSkin {
            tab: true,
            ..default()
        },
        ZIndex(1),
        children![(
            TabJoin,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(100.0),
                left: Val::Px(-1.0),
                right: Val::Px(-1.0),
                height: Val::Px(13.0),
                ..default()
            },
            BackgroundColor(TAB_PANEL_BG),
            Visibility::Hidden,
            Pickable::IGNORE,
        )],
    )
}

/// 页签下方的凸起灰色框包住独立凹槽，顶边由选中页签的连接片覆盖。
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
        BorderColor {
            top: Color::srgb_u8(104, 102, 101),
            left: Color::srgb_u8(78, 76, 75),
            right: Color::srgb_u8(38, 34, 32),
            bottom: Color::srgb_u8(24, 22, 21),
        },
    )
}
