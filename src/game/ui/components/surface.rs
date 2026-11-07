use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy::text::TextCursorStyle;

/// 灰色控件上的深色文字，与参考按钮和输入框保持一致。
pub const CONTROL_TEXT: Color = Color::srgb(0.114, 0.110, 0.114);
/// 选中标签和面板标题使用的暖色文字。
pub const ACTIVE_TEXT: Color = Color::srgb(1.0, 0.902, 0.753);
/// 聚焦输入框的暖色底。
pub const INPUT_FOCUS_BG: Color = Color::srgb(0.941, 0.855, 0.706);
/// 输入框外层表面，焦点由内部原生文本编辑器提供。
#[derive(Component)]
pub struct InputSurface;

/// 凹槽边缘只绘制窄条，避免透明渐变重复覆盖整个高分辨率面板。
#[derive(Component)]
pub struct RecessedSurface;

/// 在布局前补齐静态凹槽边缘，随父节点自动缩放而不参与流式布局。
pub struct UiSurfacePlugin;

impl Plugin for UiSurfacePlugin {
    /// 所有挂载命令完成后、UI 布局前生成边缘，保证首次显示即可使用。
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            spawn_recessed_edges.before(bevy::ui::UiSystems::Prepare),
        );
    }
}

/// 大面积凹槽用四条窄节点替代四次全表面渐变；滚动视口保留固定背景。
fn spawn_recessed_edges(
    mut commands: Commands,
    surfaces: Query<(Entity, Has<bevy::ui_widgets::ScrollArea>), Added<RecessedSurface>>,
) {
    for (entity, scrollable) in &surfaces {
        if scrollable {
            commands.entity(entity).insert(surface_gradient(true));
            continue;
        }
        commands.entity(entity).with_children(|parent| {
            for (index, gradient) in surface_gradient(true).0.into_iter().enumerate() {
                let mut node = Node {
                    position_type: PositionType::Absolute,
                    ..default()
                };
                match index {
                    0 | 1 => {
                        node.left = Val::Px(0.0);
                        node.right = Val::Px(0.0);
                        node.height = Val::Px(if index == 0 { 6.0 } else { 4.0 });
                        if index == 0 {
                            node.top = Val::Px(0.0);
                        } else {
                            node.bottom = Val::Px(0.0);
                        }
                    }
                    _ => {
                        node.top = Val::Px(0.0);
                        node.bottom = Val::Px(0.0);
                        node.width = Val::Px(4.0);
                        if index == 2 {
                            node.left = Val::Px(0.0);
                        } else {
                            node.right = Val::Px(0.0);
                        }
                    }
                }
                parent.spawn((node, BackgroundGradient(vec![gradient]), Pickable::IGNORE));
            }
        });
    }
}

/// 用四向渐变形成窄高光、深底边和侧面倒角，区分凸起与按下表面。
pub fn surface_gradient(recessed: bool) -> BackgroundGradient {
    let (top, bottom, side, depth) = if recessed {
        (
            Color::srgba(0.0, 0.0, 0.0, 0.90),
            Color::srgba(0.50, 0.43, 0.35, 0.16),
            Color::srgba(0.0, 0.0, 0.0, 0.65),
            6.0,
        )
    } else {
        (
            Color::srgba(1.0, 1.0, 1.0, 0.78),
            Color::srgba(0.0, 0.0, 0.0, 0.92),
            Color::srgba(0.0, 0.0, 0.0, 0.60),
            4.0,
        )
    };
    BackgroundGradient(vec![
        LinearGradient::to_bottom(vec![
            ColorStop::px(top, 0.0),
            ColorStop::px(top, 1.0),
            ColorStop::px(Color::NONE, depth),
        ])
        .into(),
        LinearGradient::to_top(vec![
            ColorStop::px(bottom, 0.0),
            ColorStop::px(bottom, 1.0),
            ColorStop::px(Color::NONE, 4.0),
        ])
        .into(),
        LinearGradient::to_right(vec![
            ColorStop::px(side, 0.0),
            ColorStop::px(Color::NONE, 4.0),
        ])
        .into(),
        LinearGradient::to_left(vec![
            ColorStop::px(side, 0.0),
            ColorStop::px(Color::NONE, 4.0),
        ])
        .into(),
    ])
}

/// 深灰面板在厚边框内延续柔和倒角，避免使用按钮的亮白高光。
pub fn panel_gradient() -> BackgroundGradient {
    BackgroundGradient(vec![
        LinearGradient::to_bottom(vec![
            ColorStop::px(Color::srgba(1.0, 0.97, 0.94, 0.22), 0.0),
            ColorStop::px(Color::NONE, 3.0),
        ])
        .into(),
        LinearGradient::to_top(vec![
            ColorStop::px(Color::srgba(0.0, 0.0, 0.0, 0.70), 0.0),
            ColorStop::px(Color::NONE, 4.0),
        ])
        .into(),
        LinearGradient::to_right(vec![
            ColorStop::px(Color::srgba(0.0, 0.0, 0.0, 0.38), 0.0),
            ColorStop::px(Color::NONE, 3.0),
        ])
        .into(),
        LinearGradient::to_left(vec![
            ColorStop::px(Color::srgba(0.0, 0.0, 0.0, 0.38), 0.0),
            ColorStop::px(Color::NONE, 3.0),
        ])
        .into(),
    ])
}

/// 凸起按钮保留向下投影，按下时只保留暗色遮蔽而不翻出白色反光线。
pub fn surface_shadow(recessed: bool) -> BoxShadow {
    if recessed {
        return BoxShadow::new(
            Color::srgba(0.02, 0.015, 0.01, 0.70),
            Val::ZERO,
            Val::Px(-1.0),
            Val::Px(-1.0),
            Val::Px(2.0),
        );
    }
    BoxShadow(vec![
        ShadowStyle {
            color: Color::srgba(0.02, 0.015, 0.01, 0.90),
            x_offset: Val::ZERO,
            y_offset: Val::Px(3.0),
            spread_radius: Val::ZERO,
            blur_radius: Val::Px(4.0),
        },
        ShadowStyle {
            color: Color::srgba(0.0, 0.0, 0.0, 0.70),
            x_offset: Val::ZERO,
            y_offset: Val::Px(1.0),
            spread_radius: Val::ZERO,
            blur_radius: Val::Px(1.0),
        },
    ])
}

/// 输入框、内容区和物品槽共享的深凹面，布局由调用方传入。
pub fn recessed_surface(mut node: Node, background: Color) -> impl Bundle {
    node.border = UiRect::all(Val::Px(2.0));
    node.border_radius = BorderRadius::all(Val::Px(2.0));
    (
        node,
        BackgroundColor(background),
        BorderColor {
            top: Color::srgba(0.06, 0.05, 0.05, 0.85),
            left: Color::srgba(0.12, 0.10, 0.09, 0.65),
            right: Color::srgba(0.12, 0.10, 0.09, 0.65),
            bottom: Color::srgba(0.45, 0.43, 0.42, 0.5),
        },
        BackgroundGradient::default(),
        BoxShadow::default(),
        RecessedSurface,
    )
}

/// 可编辑表面复用凹槽外观，文本编辑和输入法仍交给原生 TextInput。
pub fn input_surface(node: Node) -> impl Bundle {
    (
        recessed_surface(node, Color::srgb(0.557, 0.557, 0.557)),
        InputSurface,
    )
}

/// 只在焦点或挂载变化时更新输入框，聚焦后使用暖底、深色文字与琥珀色选区。
pub fn update_input_surfaces(
    focus: Option<Res<InputFocus>>,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    mut surfaces: Query<(
        Entity,
        Ref<InputSurface>,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut text: Query<(&mut TextColor, Option<&mut TextCursorStyle>)>,
) {
    let focused_surface = focus
        .as_ref()
        .and_then(|focus| focus.get())
        .and_then(|mut entity| {
            loop {
                if surfaces.contains(entity) {
                    break Some(entity);
                }
                let Ok(parent) = parents.get(entity) else {
                    break None;
                };
                entity = parent.parent();
            }
        });
    let focus_changed = focus.as_ref().is_some_and(|focus| focus.is_changed());
    for (entity, marker, mut background, mut border) in &mut surfaces {
        if !focus_changed && !marker.is_added() {
            continue;
        }
        let active = focused_surface == Some(entity);
        background.set_if_neq(BackgroundColor(if active {
            INPUT_FOCUS_BG
        } else {
            Color::srgb(0.557, 0.557, 0.557)
        }));
        border.set_if_neq(BorderColor {
            top: Color::srgb(0.18, 0.15, 0.12),
            bottom: Color::srgb(0.65, 0.62, 0.58),
            left: if active {
                Color::srgb(0.65, 0.53, 0.36)
            } else {
                Color::srgb(0.37, 0.37, 0.37)
            },
            right: if active {
                Color::srgb(0.65, 0.53, 0.36)
            } else {
                Color::srgb(0.37, 0.37, 0.37)
            },
        });
        for child in children.iter_descendants(entity) {
            if let Ok((mut color, cursor)) = text.get_mut(child) {
                color.set_if_neq(TextColor(CONTROL_TEXT));
                if let Some(mut cursor) = cursor {
                    cursor.set_if_neq(TextCursorStyle {
                        color: CONTROL_TEXT,
                        selection_color: Color::srgba(0.89, 0.60, 0.15, 0.6),
                        unfocused_selection_color: Color::srgba(0.30, 0.26, 0.21, 0.18),
                        selected_text_color: Some(CONTROL_TEXT),
                        selection_radius: 0.1,
                    });
                }
            }
        }
    }
}
