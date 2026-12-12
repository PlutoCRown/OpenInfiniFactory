//! 分段选择器和开关使用 Bevy 原生单选与复选交互。
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Checked;
use bevy::ui_widgets::{Checkbox, RadioButton, RadioGroup};

use super::{BUTTON_HOVER_BG, CONTROL_TEXT, recessed_surface, text};

/// 选中态与开关开启态共用的深青色。
const ACTIVE: Color = Color::srgb_u8(32, 103, 95);

/// 每个分段保留原生单选行为，样式只作用于该组件。
#[derive(Component)]
#[require(RadioButton, Hovered)]
pub struct Segment;

/// 开关使用原生复选事件，业务层写回选中状态。
#[derive(Component)]
#[require(Checkbox, Hovered)]
pub struct Switch;

/// 分段选择器的公共槽，每个选项均分可用宽度。
pub fn segmented() -> impl Bundle {
    (
        RadioGroup,
        recessed_surface(
            Node {
                width: percent(100),
                height: px(44),
                padding: UiRect::all(px(3)),
                column_gap: px(2),
                border_radius: BorderRadius::all(px(7)),
                ..default()
            },
            Color::srgb_u8(228, 234, 231),
        ),
    )
}

/// 单个分段的整块区域响应选择，文字不独立拦截指针。
pub fn segment(label: String) -> impl Bundle {
    segment_label(text(label, 13., CONTROL_TEXT))
}

/// 用本地化文案创建能随语言切换刷新的分段。
pub fn localized_segment(key: &'static str) -> impl Bundle {
    segment_label(super::localized_text(key, 13., CONTROL_TEXT))
}

/// 普通文字和本地化文字共用同一套分段布局。
fn segment_label(label: impl Bundle) -> impl Bundle {
    (
        Segment,
        Node {
            flex_basis: Val::ZERO,
            flex_grow: 1.,
            min_width: Val::ZERO,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(4)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(Color::NONE),
        children![(label, TextLayout::no_wrap(), Pickable::IGNORE)],
    )
}

/// 圆形滑块靠轨道两端对齐，用位置和颜色共同表示开关状态。
pub fn switch() -> impl Bundle {
    (
        Switch,
        Node {
            width: px(62),
            height: px(34),
            padding: UiRect::all(px(4)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::NONE),
        children![(
            Node {
                width: px(26),
                height: px(26),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(Color::WHITE),
            Pickable::IGNORE,
        )],
    )
}

/// 根据原生选中和悬停状态同步分段文字、底色与开关滑块。
pub fn update_choice_styles(
    mut controls: Query<
        (
            Has<Checked>,
            &Hovered,
            Has<Switch>,
            &Children,
            &mut Node,
            &mut BackgroundColor,
        ),
        Or<(With<Segment>, With<Switch>)>,
    >,
    mut labels: Query<&mut TextColor>,
) {
    for (checked, hover, toggle, children, mut node, mut color) in &mut controls {
        let fill = match (checked, hover.get(), toggle) {
            (true, true, _) => Color::srgb_u8(39, 122, 112),
            (true, false, _) => ACTIVE,
            (false, true, true) => Color::srgb_u8(91, 108, 110),
            (false, false, true) => Color::srgb_u8(125, 140, 140),
            (false, true, false) => BUTTON_HOVER_BG,
            (false, false, false) => Color::NONE,
        };
        color.set_if_neq(BackgroundColor(fill));
        if toggle {
            let align = if checked {
                JustifyContent::FlexEnd
            } else {
                JustifyContent::FlexStart
            };
            if node.justify_content != align {
                node.justify_content = align;
            }
        } else if let Ok(mut label) = labels.get_mut(children[0]) {
            label.set_if_neq(TextColor(if checked { Color::WHITE } else { CONTROL_TEXT }));
        }
    }
}
