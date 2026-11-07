use bevy::prelude::*;
use bevy::ui_widgets::{Slider, SliderRange, SliderThumb, SliderValue, TrackClick};

use super::surface::{recessed_surface, surface_gradient, surface_shadow};
use super::text::default_button_size;

/// 原生滑条已填充部分。
#[derive(Component)]
pub struct SliderFill;
/// 原生滑条滑块。
#[derive(Component)]
pub struct SliderKnob;
/// 便于抓取的滑块宽度，不改变原生 Slider 的取值方式。
const THUMB_WIDTH: f32 = 14.0;

/// 凹槽轨道只使用 Slider，不再同时承担普通按钮的悬停外观。
pub fn slider_bundle(action: impl Component + Copy, initial_value: f32) -> impl Bundle {
    (
        recessed_surface(
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(default_button_size(22.0)),
                padding: UiRect::all(Val::Px(3.0)),
                align_items: AlignItems::Center,
                ..default()
            },
            Color::srgb(0.13, 0.125, 0.13),
        ),
        Slider {
            track_click: TrackClick::Snap,
            ..default()
        },
        SliderValue(initial_value.clamp(0.0, 100.0)),
        SliderRange::new(0.0, 100.0),
        action,
    )
}

/// 暖色填充与按钮悬停共享琥珀色，避免额外引入一套蓝色控件。
pub fn slider_fill(percent: f32) -> impl Bundle {
    (
        Node {
            width: Val::Percent(percent.clamp(0.0, 100.0)),
            height: Val::Percent(100.0),
            border_radius: BorderRadius::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(Color::srgb(0.68, 0.46, 0.21)),
        surface_gradient(false),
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
        top: Val::Px(1.0),
        bottom: Val::Px(1.0),
        width: Val::Px(THUMB_WIDTH),
        border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::all(Val::Px(2.0)),
        ..default()
    };
    position_slider_thumb(&mut node, percent);
    (
        node,
        BackgroundColor(Color::srgb(0.63, 0.62, 0.60)),
        BorderColor::all(Color::srgb(0.25, 0.23, 0.21)),
        surface_gradient(false),
        surface_shadow(false),
        SliderKnob,
        SliderThumb,
        Pickable::IGNORE,
    )
}
