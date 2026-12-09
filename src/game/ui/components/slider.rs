use bevy::prelude::*;
use bevy::ui_widgets::{Slider, SliderRange, SliderThumb, SliderValue, TrackClick};

use super::text::default_button_size;

/// 原生滑条已填充部分。
#[derive(Component)]
pub struct SliderFill;
/// 原生滑条滑块。
#[derive(Component)]
pub struct SliderKnob;
/// 便于抓取的滑块宽度，不改变原生 Slider 的取值方式。
const THUMB_WIDTH: f32 = 18.0;

/// 凹槽轨道只使用 Slider，不再同时承担普通按钮的悬停外观。
pub fn slider_bundle(action: impl Component + Copy, initial_value: f32) -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(default_button_size(24.0)),
            align_items: AlignItems::Center,
            ..default()
        },
        children![(
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                height: Val::Px(4.0),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(183, 196, 190)),
            Pickable::IGNORE
        )],
        Slider {
            track_click: TrackClick::Snap,
            ..default()
        },
        SliderValue(initial_value.clamp(0.0, 100.0)),
        SliderRange::new(0.0, 100.0),
        action,
    )
}

/// 墨色填充表示当前位置到轨道起点的距离。
pub fn slider_fill(percent: f32) -> impl Bundle {
    (
        Node {
            width: Val::Percent(percent.clamp(0.0, 100.0)),
            height: Val::Px(4.0),
            border_radius: BorderRadius::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(super::surface::CONTROL_TEXT),
        SliderFill,
        Pickable::IGNORE,
    )
}

/// 按滑块自身宽度修正位置，使最小值和最大值时也完整留在轨道内。
pub fn position_slider_thumb(node: &mut Node, percent: f32) {
    let percent = percent.clamp(0.0, 100.0);
    let left = Val::Percent(percent);
    let margin = Val::Px(-THUMB_WIDTH * percent / 100.0);
    if node.left != left {
        node.left = left;
    }
    if node.margin.left != margin {
        node.margin.left = margin;
    }
}

/// 立体灰色滑块通过薄边、柔光和投影与凹槽区分。
pub fn slider_knob(percent: f32) -> impl Bundle {
    let mut node = Node {
        position_type: PositionType::Absolute,
        height: Val::Px(THUMB_WIDTH),
        width: Val::Px(THUMB_WIDTH),
        border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    position_slider_thumb(&mut node, percent);
    (
        node,
        BackgroundColor(Color::WHITE),
        BorderColor::all(Color::srgb(0.25, 0.23, 0.21)),
        SliderKnob,
        SliderThumb,
        Pickable::IGNORE,
    )
}
