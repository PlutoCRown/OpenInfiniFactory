//! 按钮、页签、原生滑条与滚动容器。
use super::theme::{
    CONTROL_TEXT, CutSurface, FaceColor, UiGlyph, UiIcon, button_glyph, centered_node,
    default_button_size, page_column,
};
use crate::game::audio::{PlaySound, SoundId};
use bevy::input::mouse::MouseScrollPixelsPerLine;
use bevy::picking::{hover::Hovered, pointer::PointerButton, prelude::PointerPress};
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::{
    Button, ScrollArea, Slider, SliderRange, SliderThumb, SliderValue, TextInput, TrackClick,
};

/// 实验室控件的浅底、悬停色与按压色。
pub const BUTTON_BG: Color = Color::srgb_u8(239, 242, 238);
pub const BUTTON_HOVER_BG: Color = Color::srgb_u8(218, 227, 224);
pub const BUTTON_PRESSED_BG: Color = Color::srgb_u8(193, 207, 204);
/// 按钮边缘只占一个逻辑像素。
pub const BUTTON_BORDER_X: f32 = 1.0;
const BUTTON_PAD_X: f32 = 14.0;

/// 业务声明选中、页签及操作用途，统一样式层处理所有按钮状态。
#[derive(Component, Clone, Copy, Default, PartialEq, Eq)]
pub struct ButtonSkin {
    pub tab: bool,
    pub selected: bool,
    pub kind: ButtonKind,
}

/// 按钮语义区分主要操作、删除及列表状态。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonKind {
    #[default]
    Standard,
    Positive,
    CompletedSolution,
    Destructive,
    List,
}

/// 需要通用凸起按钮外观的控件标记。
#[derive(Component)]
#[require(Button, Hovered, ButtonSkin, BackgroundGradient, BoxShadow)]
pub struct HoverButton;

/// 保留文字自身的颜色，避免通用按钮状态覆盖业务配色。
#[derive(Component)]
pub struct PreserveButtonTextColor;

/// 使用内置禁用状态，交互和外观共享同一标记。
pub use bevy::ui::InteractionDisabled as DisabledButton;

/// 禁用按钮只提示原因，不重复显示按钮标题。
pub fn disabled_with_reason(reason: &'static str) -> impl Bundle {
    (
        DisabledButton,
        crate::game::ui::types::HoverTooltip {
            name_key: "",
            description_key: reason,
        },
    )
}

/// 公共按钮完整提供交互、柔光和阴影，调用方只追加业务标记。
pub fn styled_button(
    mut style: Node,
    border: impl Into<BorderColor>,
    background: Color,
) -> impl Bundle {
    style.border = UiRect::ZERO;
    style.border_radius = BorderRadius::ZERO;
    (
        HoverButton,
        style,
        border.into(),
        FaceColor(background),
        CutSurface::Control,
    )
}

/// 删除图标只绘制红色图形，保留与其他图标按钮相同的热区。
pub(crate) fn spawn_icon_button(
    parent: &mut ChildSpawnerCommands,
    action: impl Bundle,
    image: UiIcon,
    size: f32,
) {
    let node = Node {
        flex_shrink: 0.,
        ..centered_node(px(size))
    };
    let mut button = if matches!(image, UiIcon::Delete) {
        parent.spawn((
            node,
            HoverButton,
            ButtonSkin {
                kind: ButtonKind::Destructive,
                ..default()
            },
            action,
        ))
    } else {
        parent.spawn((styled_button(node, raised_border(), BUTTON_BG), action))
    };
    button.with_child(button_glyph(image, size));
}

/// 主菜单按钮随父容器收缩。
pub fn menu_button(height: f32) -> impl Bundle {
    text_button(Node {
        height: px(default_button_size(height)),
        ..default()
    })
}

/// 占满所在行宽度的文字按钮。
pub fn full_width_button(height: f32) -> impl Bundle {
    text_button(Node {
        width: percent(100.),
        flex_grow: 1.,
        height: px(default_button_size(height)),
        ..default()
    })
}

/// 按文字内容决定宽度的按钮。
pub fn auto_width_button(height: f32) -> impl Bundle {
    text_button(Node {
        height: px(default_button_size(height)),
        flex_shrink: 0.,
        ..default()
    })
}

/// 统一文字按钮的内边距、命中范围和默认颜色。
pub fn text_button(style: Node) -> impl Bundle {
    styled_button(
        Node {
            padding: UiRect::horizontal(px(BUTTON_PAD_X)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..style
        },
        raised_border(),
        BUTTON_BG,
    )
}

/// 普通按钮的薄边轮廓。
pub fn raised_border() -> BorderColor {
    BorderColor::all(Color::srgb_u8(125, 137, 135))
}

/// 按下时加深边线。
pub fn pressed_border() -> BorderColor {
    BorderColor::all(CONTROL_TEXT)
}

/// 悬停描边。
pub fn hover_border() -> BorderColor {
    BorderColor::all(Color::srgb_u8(79, 95, 97))
}

/// 物品槽边线。
pub fn inset_border() -> BorderColor {
    BorderColor::all(Color::srgb_u8(145, 157, 155))
}

/// 仅在内置悬停或按压状态变化时刷新按钮外观。
pub fn update_button_styles(
    changed: Query<
        Entity,
        (
            With<HoverButton>,
            Or<(
                Changed<Hovered>,
                Added<Pressed>,
                Changed<ButtonSkin>,
                Added<DisabledButton>,
            )>,
        ),
    >,
    mut released: RemovedComponents<Pressed>,
    mut enabled: RemovedComponents<DisabledButton>,
    mut buttons: Query<
        (
            &Hovered,
            Has<Pressed>,
            Has<DisabledButton>,
            &ButtonSkin,
            Option<(&mut FaceColor, &mut BorderColor)>,
        ),
        With<HoverButton>,
    >,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    controls: Query<(), With<HoverButton>>,
    mut labels: Query<&mut TextColor, Without<PreserveButtonTextColor>>,
    mut glyphs: Query<&mut ImageNode, With<UiGlyph>>,
    mut joins: Query<&mut Visibility, With<TabJoin>>,
) {
    for entity in changed.iter().chain(released.read()).chain(enabled.read()) {
        let Ok((hovered, pressed, disabled, skin, surface)) = buttons.get_mut(entity) else {
            continue;
        };
        let primary = skin.kind == ButtonKind::Positive;
        let danger = skin.kind == ButtonKind::Destructive;
        let (fill, edge, foreground) = if disabled {
            (
                Color::srgb_u8(225, 229, 225),
                inset_border(),
                Color::srgb_u8(103, 114, 114),
            )
        } else if skin.tab {
            (
                if hovered.get() && !skin.selected {
                    BUTTON_HOVER_BG
                } else {
                    TAB_PANEL_BG
                },
                BorderColor::all(Color::NONE),
                CONTROL_TEXT,
            )
        } else if primary || danger {
            let fill = match (danger, pressed, hovered.get()) {
                (true, true, _) => Color::srgb_u8(111, 38, 41),
                (true, false, true) => Color::srgb_u8(178, 62, 65),
                (true, false, false) => Color::srgb_u8(153, 50, 55),
                (false, true, _) => Color::srgb_u8(23, 29, 32),
                (false, false, true) => Color::srgb_u8(60, 75, 80),
                _ => CONTROL_TEXT,
            };
            (
                fill,
                BorderColor::all(if danger {
                    Color::srgb_u8(102, 33, 40)
                } else {
                    Color::srgb_u8(21, 26, 29)
                }),
                // 无底板时直接用状态颜色绘制图标。
                if surface.is_some() {
                    Color::WHITE
                } else {
                    fill
                },
            )
        } else if pressed || skin.selected {
            (BUTTON_PRESSED_BG, pressed_border(), CONTROL_TEXT)
        } else if hovered.get() {
            (BUTTON_HOVER_BG, hover_border(), CONTROL_TEXT)
        } else {
            (BUTTON_BG, raised_border(), CONTROL_TEXT)
        };
        if let Some((mut background, mut border)) = surface {
            background.set_if_neq(FaceColor(fill));
            border.set_if_neq(edge);
        }
        for child in children.iter_descendants(entity) {
            if parents
                .iter_ancestors(child)
                .find(|p| controls.contains(*p))
                != Some(entity)
            {
                continue;
            }
            if let Ok(mut glyph) = glyphs.get_mut(child)
                && glyph.color != foreground
            {
                glyph.color = foreground;
            }
            if let Ok(mut visibility) = joins.get_mut(child) {
                visibility.set_if_neq(if skin.selected && !disabled {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            if let Ok(mut color) = labels.get_mut(child) {
                color.set_if_neq(TextColor(foreground));
            }
        }
    }
}

/// 主按钮按下时播放反馈音，按压状态由内置 Button 维护。
pub fn button_pressed(
    event: On<PointerPress>,
    buttons: Query<(), (With<HoverButton>, Without<DisabledButton>)>,
    mut sounds: MessageWriter<PlaySound>,
) {
    if event.button != PointerButton::Primary || !buttons.contains(event.entity) {
        return;
    }
    sounds.write(PlaySound {
        sound: SoundId::SelectionTick,
        position: None,
        gain: 0.55,
        delay: 0.0,
        speed: 1.0,
    });
}

/// 常态页签透明，让选中下划线承担导航反馈。
pub const TAB_PANEL_BG: Color = Color::NONE;

/// 选中页签底部的短下划线。
#[derive(Component)]
pub struct TabJoin;

/// 页签紧邻排列，轨道留出左右与顶部边距。
pub fn tab_bar() -> impl Bundle {
    Node {
        width: Val::Percent(100.0),
        align_items: AlignItems::FlexEnd,
        padding: UiRect::new(px(16), px(16), px(12), Val::ZERO),
        flex_shrink: 0.0,
        ..default()
    }
}

/// 页签使用原生按钮交互，底部标记独立于标签布局。
pub fn tab_button(style: Node) -> impl Bundle {
    (
        // 标签按悬停底面的可用高度居中，底部留出下划线和切角阴影。
        styled_button(
            Node {
                padding: UiRect::new(px(BUTTON_PAD_X), px(BUTTON_PAD_X), Val::ZERO, px(4)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..style
            },
            BorderColor::all(Color::NONE),
            TAB_PANEL_BG,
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
                bottom: Val::ZERO,
                left: Val::Px(4.0),
                right: Val::Px(4.0),
                height: Val::Px(3.0),
                ..default()
            },
            BackgroundColor(CONTROL_TEXT),
            Visibility::Hidden,
            Pickable::IGNORE,
        )],
    )
}

/// 页签内容区使用细线分隔并保留阅读边距。
pub fn tab_content() -> impl Bundle {
    (
        Node {
            border: UiRect::all(Val::Px(1.0)),
            padding: UiRect::all(Val::Px(12.0)),
            ..page_column()
        },
        BackgroundColor(TAB_PANEL_BG),
        BorderColor::all(Color::srgb_u8(193, 201, 199)),
    )
}

/// 用填充条标识需要额外渲染进度的原生滑条。
#[derive(Component)]
pub(super) struct SliderFill;

/// 滑块宽度用于在端点保留整个抓取区域。
const THUMB_WIDTH: f32 = 18.;

/// 滑条、轨道和滑块在同一处声明，初值和后续变更使用相同的定位规则。
pub(super) fn slider_bundle(action: impl Component + Copy, initial_value: f32) -> impl Bundle {
    let value = initial_value.clamp(0., 100.);
    let (left, margin) = thumb_position(value);
    (
        Node {
            width: percent(100.),
            height: px(default_button_size(24.)),
            align_items: AlignItems::Center,
            ..default()
        },
        children![
            (
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    right: Val::ZERO,
                    height: px(4.),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(183, 196, 190)),
                Pickable::IGNORE
            ),
            (
                Node {
                    width: percent(value),
                    height: px(4.),
                    border_radius: BorderRadius::all(px(1.)),
                    ..default()
                },
                BackgroundColor(CONTROL_TEXT),
                SliderFill,
                Pickable::IGNORE
            ),
            (
                Node {
                    position_type: PositionType::Absolute,
                    left,
                    margin,
                    height: px(THUMB_WIDTH),
                    width: px(THUMB_WIDTH),
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(Color::WHITE),
                BorderColor::all(Color::srgb(0.25, 0.23, 0.21)),
                SliderThumb,
                Pickable::IGNORE
            )
        ],
        Slider {
            track_click: TrackClick::Snap,
            ..default()
        },
        SliderValue(value),
        SliderRange::new(0., 100.),
        action,
    )
}

/// 根据手柄宽度调整位置，令两端始终位于轨道内。
fn thumb_position(value: f32) -> (Val, UiRect) {
    (
        percent(value),
        UiRect::left(px(-THUMB_WIDTH * value / 100.)),
    )
}

/// 同步当前表单的进度条及原生滑块。
pub(super) fn sync_slider_parts(
    tracks: Query<(&SliderValue, &Children), Changed<SliderValue>>,
    mut parts: Query<(&mut Node, Has<SliderThumb>), Or<(With<SliderFill>, With<SliderThumb>)>>,
) {
    for (value, children) in &tracks {
        let value = value.0.clamp(0., 100.);
        for child in children.iter() {
            let Ok((mut node, thumb)) = parts.get_mut(child) else {
                continue;
            };
            if thumb {
                let (left, margin) = thumb_position(value);
                node.left = left;
                node.margin = margin;
            } else {
                node.width = percent(value);
            }
        }
    }
}

/// 横向列表把普通鼠标滚轮映射到横轴，布局和裁剪仍由 Bevy 负责。
#[derive(Component)]
#[require(ScrollPosition)]
pub struct HorizontalWheelScroll;

/// 占满父级剩余高度的原生纵向滚动容器。
pub fn scroll_container() -> impl Bundle {
    (scroll_viewport(0.), ScrollArea)
}

/// 纵向滚动区保留指定的最小可见高度。
pub(in crate::game::ui) fn scroll_viewport(min_height: f32) -> Node {
    Node {
        width: percent(100),
        flex_grow: 1.0,
        min_height: px(min_height),
        overflow: Overflow::scroll_y(),
        ..default()
    }
}

/// 普通文档流中的滚动内容列，内容尺寸由布局引擎计算。
pub fn scroll_content(horizontal_padding: f32) -> impl Bundle {
    Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(8.0),
        padding: UiRect::horizontal(Val::Px(horizontal_padding)),
        flex_shrink: 0.0,
        ..default()
    }
}

/// 横向列表同时支持触控板横滑与鼠标纵向滚轮。
pub fn horizontal_scroll(
    mut event: On<PointerScroll>,
    conversion: Res<MouseScrollPixelsPerLine>,
    mut areas: Query<(&ComputedNode, &mut ScrollPosition), With<HorizontalWheelScroll>>,
) {
    let Ok((node, mut position)) = areas.get_mut(event.entity) else {
        return;
    };
    let delta = event.to_pixels(&conversion);
    let max = ((node.content_size().x - node.size().x) * node.inverse_scale_factor()).max(0.0);
    let next = (position.x - delta.x - delta.y).clamp(0.0, max);
    if position.x != next {
        position.x = next;
    }
    event.propagate(false);
}

/// 触控或鼠标拖动原生滚动位置，遇到滑条或文本输入时交给控件处理。
pub fn scroll_dragged(
    mut event: On<PointerDrag>,
    mut areas: Query<(&Node, &ComputedNode, &mut ScrollPosition)>,
    parents: Query<&ChildOf>,
    controls: Query<(), Or<(With<Slider>, With<TextInput>)>>,
    ui_scale: Res<UiScale>,
) {
    if event.button != PointerButton::Primary {
        return;
    }
    let mut entity = event.entity;
    loop {
        if controls.contains(entity) {
            return;
        }
        if let Ok((node, computed, mut position)) = areas.get_mut(entity) {
            let max = ((computed.content_size() - computed.size())
                * computed.inverse_scale_factor())
            .max(Vec2::ZERO);
            let delta = event.delta / ui_scale.0.max(0.01);
            let mut next = position.0;
            if node.overflow.x == OverflowAxis::Scroll {
                next.x = (next.x - delta.x).clamp(0.0, max.x);
            }
            if node.overflow.y == OverflowAxis::Scroll {
                next.y = (next.y - delta.y).clamp(0.0, max.y);
            }
            if position.0 != next {
                position.0 = next;
                event.propagate(false);
                return;
            }
            // 内层已到边界时，继续尝试外层滚动区域。
        }
        let Ok(parent) = parents.get(entity) else {
            return;
        };
        entity = parent.parent();
    }
}
