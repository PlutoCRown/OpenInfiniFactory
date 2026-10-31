use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::picking::prelude::PointerPress;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;

use crate::game::audio::{PlaySound, SoundId};

use super::text::default_button_size;

pub const BUTTON_BG: Color = Color::srgb(0.56, 0.56, 0.56);
pub const BUTTON_HOVER_BG: Color = Color::srgb(0.68, 0.68, 0.68);
pub const BUTTON_PRESSED_BG: Color = Color::srgb(0.40, 0.40, 0.40);
/// 凸起亮边（左/上）
pub const BUTTON_LIGHT_EDGE: Color = Color::srgb(0.89, 0.89, 0.89);
/// 凸起暗边（右/下），刻意不要纯黑
pub const BUTTON_DARK_EDGE: Color = Color::srgb(0.30, 0.30, 0.30);
/// 悬停时更亮/更暗的边
pub const BUTTON_HOVER_LIGHT_EDGE: Color = Color::srgb(1.0, 1.0, 1.0);
pub const BUTTON_HOVER_LIGHT_EDGE_SOFT: Color = Color::srgb(0.94, 0.94, 0.94);
pub const BUTTON_HOVER_DARK_EDGE: Color = Color::srgb(0.22, 0.22, 0.22);
pub const BUTTON_HOVER_DARK_EDGE_SOFT: Color = Color::srgb(0.26, 0.26, 0.26);
/// 禁用态内凹亮边（勿用 BUTTON_LIGHT_EDGE，在深底上会过白）
pub const BUTTON_DISABLED_LIGHT_EDGE: Color = Color::srgb(0.36, 0.36, 0.36);
pub const BUTTON_DISABLED_DARK_EDGE: Color = Color::srgb(0.16, 0.16, 0.16);

/// 按钮边框厚度（略不对称保留立体感）
pub const BUTTON_BORDER_X: f32 = 2.0;
pub const BUTTON_BORDER_TOP: f32 = 2.0;
pub const BUTTON_BORDER_BOTTOM: f32 = 2.5;
pub const BUTTON_PAD_X: f32 = 14.0;

/// 按钮外阴影（右下角落下感）
pub const BUTTON_SHADOW: Color = Color::srgba(0.0, 0.0, 0.0, 0.28);
pub const BUTTON_SHADOW_BLUR: f32 = 3.0;

/// 需要通用凸起按钮外观的控件标记。
#[derive(Component)]
pub struct HoverButton;

/// 使用内置禁用状态，交互和外观共享同一标记。
pub use bevy::ui::InteractionDisabled as DisabledButton;

/// 凸起按钮的边框宽度
pub fn button_border() -> UiRect {
    UiRect {
        left: Val::Px(BUTTON_BORDER_X),
        right: Val::Px(BUTTON_BORDER_X),
        top: Val::Px(BUTTON_BORDER_TOP),
        bottom: Val::Px(BUTTON_BORDER_BOTTOM),
    }
}

/// 凸起按钮的外阴影
pub fn button_shadow() -> BoxShadow {
    BoxShadow::new(
        BUTTON_SHADOW,
        Val::Px(0.0),
        Val::Px(0.0),
        Val::Px(0.0),
        Val::Px(BUTTON_SHADOW_BLUR),
    )
}

/// 组合内置按钮交互与项目统一外观。
pub fn styled_button(
    style: Node,
    border: impl Into<BorderColor>,
    background: Color,
) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        HoverButton,
        style,
        border.into(),
        BackgroundColor(background),
    )
}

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

pub fn text_button(style: Node, border: impl Into<BorderColor>, background: Color) -> impl Bundle {
    let border = border.into();
    (
        styled_button(
            Node {
                border: button_border(),
                padding: UiRect::horizontal(Val::Px(BUTTON_PAD_X)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..style
            },
            border,
            background,
        ),
        button_shadow(),
    )
}

pub fn raised_border() -> BorderColor {
    BorderColor {
        top: BUTTON_LIGHT_EDGE,
        left: BUTTON_LIGHT_EDGE,
        right: BUTTON_DARK_EDGE,
        bottom: BUTTON_DARK_EDGE,
    }
}

pub fn pressed_border() -> BorderColor {
    BorderColor {
        top: BUTTON_DARK_EDGE,
        left: BUTTON_DARK_EDGE,
        right: BUTTON_LIGHT_EDGE,
        bottom: BUTTON_LIGHT_EDGE,
    }
}

pub fn hover_border() -> BorderColor {
    BorderColor {
        top: BUTTON_HOVER_LIGHT_EDGE,
        left: BUTTON_HOVER_LIGHT_EDGE_SOFT,
        right: BUTTON_HOVER_DARK_EDGE,
        bottom: BUTTON_HOVER_DARK_EDGE_SOFT,
    }
}

pub fn inset_border() -> BorderColor {
    BorderColor {
        top: BUTTON_DARK_EDGE,
        left: BUTTON_DARK_EDGE,
        right: BUTTON_LIGHT_EDGE,
        bottom: BUTTON_LIGHT_EDGE,
    }
}

/// 禁用按钮内凹边：右下亮边压暗，避免过白
pub fn disabled_border() -> BorderColor {
    BorderColor {
        top: BUTTON_DISABLED_DARK_EDGE,
        left: BUTTON_DISABLED_DARK_EDGE,
        right: BUTTON_DISABLED_LIGHT_EDGE,
        bottom: BUTTON_DISABLED_LIGHT_EDGE,
    }
}

/// 仅在内置悬停或按压状态变化时刷新按钮外观。
pub fn update_button_styles(
    changed: Query<
        Entity,
        (
            With<HoverButton>,
            Or<(Changed<Hovered>, Added<Pressed>, Added<HoverButton>)>,
        ),
    >,
    mut released: RemovedComponents<Pressed>,
    mut buttons: Query<
        (
            &Hovered,
            Has<Pressed>,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        (With<HoverButton>, Without<DisabledButton>),
    >,
) {
    for entity in changed.iter().chain(released.read()) {
        let Ok((hovered, pressed, mut background, mut border)) = buttons.get_mut(entity) else {
            continue;
        };
        let (next_background, next_border) = if pressed {
            (BUTTON_PRESSED_BG, pressed_border())
        } else if hovered.get() {
            (BUTTON_HOVER_BG, hover_border())
        } else {
            (BUTTON_BG, raised_border())
        };
        background.set_if_neq(next_background.into());
        border.set_if_neq(next_border);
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
    }
}
