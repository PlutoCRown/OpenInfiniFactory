use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::picking::prelude::PointerPress;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;

use crate::game::audio::{PlaySound, SoundId};

use super::surface::{ACTIVE_TEXT, CONTROL_TEXT, surface_gradient, surface_shadow};
use super::tab::{TAB_PANEL_BG, TabJoin};
use super::text::default_button_size;

/// 参考工业按钮的中灰、琥珀悬停和浅金按压色。
pub const BUTTON_BG: Color = Color::srgb_u8(143, 143, 143);
pub const BUTTON_HOVER_BG: Color = Color::srgb_u8(228, 153, 33);
pub const BUTTON_PRESSED_BG: Color = Color::srgb_u8(241, 191, 101);
/// 高光窄边与深色底边配合内侧倒角，形成清晰的按钮厚度。
const BUTTON_LIGHT_EDGE: Color = Color::srgb(0.89, 0.89, 0.89);
const BUTTON_DARK_EDGE: Color = Color::srgb(0.055, 0.045, 0.035);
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

/// 普通操作、绿色主操作、红色退出和紧凑列表分别使用参考图中的配色。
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
#[require(ButtonSkin, BackgroundGradient, BoxShadow)]
pub struct HoverButton;

/// 保留文字自身的颜色，避免通用按钮状态覆盖业务配色。
#[derive(Component)]
pub struct PreserveButtonTextColor;

/// 使用内置禁用状态，交互和外观共享同一标记。
pub use bevy::ui::InteractionDisabled as DisabledButton;

/// 凸起按钮的边框宽度
pub fn button_border() -> UiRect {
    UiRect::all(Val::Px(BUTTON_BORDER_X))
}

/// 公共按钮完整提供交互、柔光和阴影，调用方只追加业务标记。
pub fn styled_button(
    mut style: Node,
    border: impl Into<BorderColor>,
    background: Color,
) -> impl Bundle {
    if style.border_radius == BorderRadius::default() {
        style.border_radius = BorderRadius::all(Val::Px(2.0));
    }
    (
        Button,
        Hovered::default(),
        HoverButton,
        style,
        border.into(),
        BackgroundColor(background),
        surface_gradient(false),
        surface_shadow(false),
    )
}

/// 主菜单固定高度按钮。
pub fn menu_button(height: f32) -> impl Bundle {
    text_button(
        Node {
            height: Val::Px(default_button_size(height)),
            ..default()
        },
        raised_border(),
        BUTTON_BG,
    )
}

/// 占满所在行宽度的文字按钮。
pub fn full_width_button(height: f32) -> impl Bundle {
    text_button(
        Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            height: Val::Px(default_button_size(height)),
            ..default()
        },
        raised_border(),
        BUTTON_BG,
    )
}

/// 按文字内容决定宽度的按钮。
pub fn auto_width_button(height: f32) -> impl Bundle {
    text_button(
        Node {
            width: Val::Auto,
            height: Val::Px(default_button_size(height)),
            flex_shrink: 0.0,
            ..default()
        },
        raised_border(),
        BUTTON_BG,
    )
}

/// 统一文字按钮的内边距与命中范围。
pub fn text_button(style: Node, border: impl Into<BorderColor>, background: Color) -> impl Bundle {
    let border = border.into();
    (styled_button(
        Node {
            border: button_border(),
            padding: UiRect::horizontal(Val::Px(BUTTON_PAD_X)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..style
        },
        border,
        background,
    ),)
}

/// 普通按钮的薄边轮廓。
pub fn raised_border() -> BorderColor {
    BorderColor {
        top: BUTTON_LIGHT_EDGE,
        left: Color::srgb(0.28, 0.27, 0.26),
        right: Color::srgb(0.18, 0.16, 0.14),
        bottom: BUTTON_DARK_EDGE,
    }
}

/// 按下时使用暗顶边和低亮度暖色底边，避免翻出刺眼的右下白线。
pub fn pressed_border() -> BorderColor {
    BorderColor {
        top: BUTTON_DARK_EDGE,
        left: BUTTON_DARK_EDGE,
        right: Color::srgb_u8(86, 58, 16),
        bottom: Color::srgb_u8(86, 58, 16),
    }
}

/// 琥珀悬停轮廓与柔光保持同色。
pub fn hover_border() -> BorderColor {
    BorderColor {
        top: Color::srgb(0.89, 0.72, 0.44),
        left: Color::srgb(0.66, 0.44, 0.16),
        right: Color::srgb(0.38, 0.25, 0.10),
        bottom: Color::srgb(0.31, 0.20, 0.08),
    }
}

/// 凹槽只保留薄而柔和的边线。
pub fn inset_border() -> BorderColor {
    BorderColor {
        top: Color::srgb(0.12, 0.11, 0.10),
        left: Color::srgb(0.20, 0.18, 0.17),
        right: Color::srgb(0.22, 0.20, 0.19),
        bottom: Color::srgb(0.40, 0.38, 0.36),
    }
}

/// 禁用按钮降低轮廓和文字对比。
pub fn disabled_border() -> BorderColor {
    BorderColor {
        top: Color::srgb(0.16, 0.15, 0.14),
        left: Color::srgb(0.20, 0.19, 0.18),
        right: Color::srgb(0.24, 0.23, 0.22),
        bottom: Color::srgb(0.30, 0.29, 0.28),
    }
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
            &mut BackgroundColor,
            &mut BorderColor,
            &mut BackgroundGradient,
            &mut BoxShadow,
        ),
        With<HoverButton>,
    >,
    children: Query<&Children>,
    mut labels: Query<&mut TextColor, Without<PreserveButtonTextColor>>,
    mut joins: Query<&mut Visibility, With<TabJoin>>,
) {
    for entity in changed.iter().chain(released.read()).chain(enabled.read()) {
        let Ok((
            hovered,
            pressed,
            disabled,
            skin,
            mut background,
            mut border,
            mut gradient,
            mut shadow,
        )) = buttons.get_mut(entity)
        else {
            continue;
        };
        let list = skin.kind == ButtonKind::List;
        let recessed = disabled || pressed || skin.selected;
        let normal_background = match skin.kind {
            ButtonKind::Standard => BUTTON_BG,
            ButtonKind::CompletedSolution => Color::srgb_u8(102, 174, 121),
            ButtonKind::Positive => Color::srgb_u8(94, 183, 99),
            ButtonKind::Destructive => Color::srgb_u8(254, 89, 90),
            ButtonKind::List => Color::srgb_u8(32, 30, 32),
        };
        let (next_background, next_border, foreground) = if disabled {
            (
                Color::srgb(0.239, 0.239, 0.239),
                disabled_border(),
                Color::srgb(0.506, 0.506, 0.506),
            )
        } else if skin.kind == ButtonKind::CompletedSolution && (pressed || skin.selected) {
            (Color::srgb_u8(162, 225, 166), inset_border(), CONTROL_TEXT)
        } else if skin.kind == ButtonKind::CompletedSolution && hovered.get() {
            (Color::srgb_u8(136, 207, 150), raised_border(), CONTROL_TEXT)
        } else if skin.selected {
            (
                if skin.tab {
                    TAB_PANEL_BG
                } else {
                    BUTTON_PRESSED_BG
                },
                if list {
                    hover_border()
                } else {
                    pressed_border()
                },
                if skin.tab { ACTIVE_TEXT } else { CONTROL_TEXT },
            )
        } else if pressed {
            (BUTTON_PRESSED_BG, pressed_border(), CONTROL_TEXT)
        } else if hovered.get() {
            (BUTTON_HOVER_BG, hover_border(), CONTROL_TEXT)
        } else {
            (
                normal_background,
                if list {
                    inset_border()
                } else {
                    raised_border()
                },
                if list { Color::WHITE } else { CONTROL_TEXT },
            )
        };
        background.set_if_neq(next_background.into());
        let next_border = if skin.tab && skin.selected && !disabled {
            BorderColor {
                top: Color::srgb(0.40, 0.39, 0.38),
                left: Color::srgb(0.13, 0.11, 0.10),
                right: Color::srgb(0.13, 0.11, 0.10),
                bottom: next_background,
            }
        } else {
            next_border
        };
        border.set_if_neq(next_border);
        let next_gradient = if skin.tab && skin.selected && !disabled {
            BackgroundGradient(vec![
                LinearGradient::to_bottom(vec![
                    ColorStop::px(Color::srgba(1.0, 0.98, 0.96, 0.16), 0.0),
                    ColorStop::px(Color::NONE, 3.0),
                ])
                .into(),
                LinearGradient::to_right(vec![
                    ColorStop::px(Color::srgba(0.0, 0.0, 0.0, 0.35), 0.0),
                    ColorStop::px(Color::NONE, 3.0),
                ])
                .into(),
                LinearGradient::to_left(vec![
                    ColorStop::px(Color::srgba(0.0, 0.0, 0.0, 0.45), 0.0),
                    ColorStop::px(Color::NONE, 3.0),
                ])
                .into(),
            ])
        } else if list && !hovered.get() && !skin.selected && !pressed {
            BackgroundGradient(vec![
                LinearGradient::to_bottom(vec![
                    ColorStop::px(Color::srgba(0.0, 0.0, 0.0, 0.45), 0.0),
                    ColorStop::px(Color::NONE, 2.0),
                ])
                .into(),
                LinearGradient::to_top(vec![
                    ColorStop::px(Color::srgba(1.0, 1.0, 1.0, 0.08), 0.0),
                    ColorStop::px(Color::NONE, 1.0),
                ])
                .into(),
            ])
        } else {
            surface_gradient(recessed)
        };
        gradient.set_if_neq(next_gradient);
        let mut next_shadow = if list || (skin.tab && skin.selected) {
            BoxShadow::default()
        } else {
            surface_shadow(recessed)
        };
        if hovered.get() && !disabled && !skin.selected && !pressed {
            next_shadow.0.push(ShadowStyle {
                color: if skin.kind == ButtonKind::CompletedSolution {
                    Color::srgba(0.5, 0.85, 0.56, 0.42)
                } else {
                    Color::srgba(0.98, 0.71, 0.29, 0.42)
                },
                x_offset: Val::ZERO,
                y_offset: Val::ZERO,
                spread_radius: Val::Px(0.5),
                blur_radius: Val::Px(4.0),
            });
        }
        shadow.set_if_neq(next_shadow);
        for child in children.iter_descendants(entity) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::{
        backend::HitData,
        pointer::{Location, PointerId},
        prelude::{Pointer, PointerCancel},
    };
    use bevy::ui_widgets::ButtonPlugin;

    /// 原生取消事件恢复按钮外观，空闲帧不再触发布局或样式变化。
    #[test]
    fn native_button_cancel_and_idle_updates() {
        let mut app = App::new();
        app.add_plugins(ButtonPlugin)
            .add_systems(Update, update_button_styles);
        let button = app.world_mut().spawn(menu_button(34.0)).id();
        let pointer = Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::None {
                    width: 100,
                    height: 100,
                },
                position: Vec2::ZERO,
            },
        );
        let hit = HitData::new(Entity::PLACEHOLDER, 0.0, None, None);
        app.update();
        app.world_mut().trigger(PointerPress {
            entity: button,
            pointer: pointer.clone(),
            button: PointerButton::Primary,
            hit: hit.clone(),
            count: 1,
        });
        app.update();
        assert!(app.world().entity(button).contains::<Pressed>());
        assert_eq!(
            app.world().get::<BackgroundColor>(button).unwrap().0,
            BUTTON_PRESSED_BG
        );
        app.world_mut().trigger(PointerCancel {
            entity: button,
            pointer,
            hit,
        });
        app.update();
        assert!(!app.world().entity(button).contains::<Pressed>());
        assert_eq!(
            app.world().get::<BackgroundColor>(button).unwrap().0,
            BUTTON_BG
        );
        app.world_mut().clear_trackers();
        app.update();
        let entity = app.world().entity(button);
        assert!(!entity.get_ref::<BackgroundColor>().unwrap().is_changed());
        assert!(!entity.get_ref::<BorderColor>().unwrap().is_changed());
        assert!(!entity.get_ref::<Node>().unwrap().is_changed());
        assert!(!entity.get_ref::<BackgroundGradient>().unwrap().is_changed());
        assert!(!entity.get_ref::<BoxShadow>().unwrap().is_changed());
    }
}
