use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::picking::prelude::PointerPress;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;

use crate::game::audio::{PlaySound, SoundId};

use super::cut_surface::{CutSurface, FaceColor};
use super::surface::CONTROL_TEXT;
use super::tab::{TAB_PANEL_BG, TabJoin};
use super::text::default_button_size;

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
    style.border = UiRect::ZERO;
    style.border_radius = BorderRadius::ZERO;
    (
        Button,
        Hovered::default(),
        HoverButton,
        style,
        border.into(),
        FaceColor(background),
        CutSurface::Control,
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
            &mut FaceColor,
            &mut BorderColor,
        ),
        With<HoverButton>,
    >,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    controls: Query<(), With<HoverButton>>,
    mut labels: Query<&mut TextColor, Without<PreserveButtonTextColor>>,
    mut glyphs: Query<&mut ImageNode, With<super::icon::UiGlyph>>,
    mut joins: Query<&mut Visibility, With<TabJoin>>,
) {
    for entity in changed.iter().chain(released.read()).chain(enabled.read()) {
        let Ok((hovered, pressed, disabled, skin, mut background, mut border)) =
            buttons.get_mut(entity)
        else {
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
                Color::WHITE,
            )
        } else if pressed || skin.selected {
            (BUTTON_PRESSED_BG, pressed_border(), CONTROL_TEXT)
        } else if hovered.get() {
            (BUTTON_HOVER_BG, hover_border(), CONTROL_TEXT)
        } else {
            (BUTTON_BG, raised_border(), CONTROL_TEXT)
        };
        background.set_if_neq(FaceColor(fill));
        border.set_if_neq(edge);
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
            app.world().get::<FaceColor>(button).unwrap().0,
            BUTTON_PRESSED_BG
        );
        app.world_mut().trigger(PointerCancel {
            entity: button,
            pointer,
            hit,
        });
        app.update();
        assert!(!app.world().entity(button).contains::<Pressed>());
        assert_eq!(app.world().get::<FaceColor>(button).unwrap().0, BUTTON_BG);
        app.world_mut().clear_trackers();
        app.update();
        let entity = app.world().entity(button);
        assert!(!entity.get_ref::<FaceColor>().unwrap().is_changed());
        assert!(!entity.get_ref::<BorderColor>().unwrap().is_changed());
        assert!(!entity.get_ref::<Node>().unwrap().is_changed());
        assert!(!entity.get_ref::<BackgroundGradient>().unwrap().is_changed());
        assert!(!entity.get_ref::<BoxShadow>().unwrap().is_changed());
    }
}
