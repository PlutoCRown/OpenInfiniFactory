use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy::text::TextCursorStyle;

/// 灰色控件上的深色文字，与参考按钮和输入框保持一致。
pub const CONTROL_TEXT: Color = Color::srgb_u8(39, 48, 53);
/// 聚焦输入框的暖色底。
pub const INPUT_FOCUS_BG: Color = Color::WHITE;
/// 输入框外层表面，焦点由内部原生文本编辑器提供。
#[derive(Component)]
pub struct InputSurface;

/// 注册实验室控件的九宫格纹理更新。
pub struct UiSurfacePlugin;

impl Plugin for UiSurfacePlugin {
    /// 在布局前为有变化的切角表面安装纹理。
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            super::cut_surface::sync_cut_surfaces.before(bevy::ui::UiSystems::Prepare),
        );
    }
}

/// 分区用一条细分隔线区分内容和面板。
pub fn recessed_surface(mut node: Node, background: Color) -> impl Bundle {
    node.border = UiRect::all(Val::Px(1.0));
    (
        node,
        BackgroundColor(background),
        BorderColor::all(Color::srgb_u8(192, 201, 197)),
    )
}

/// 可编辑表面复用凹槽外观，文本编辑和输入法仍交给原生 TextInput。
pub fn input_surface(node: Node) -> impl Bundle {
    (
        recessed_surface(node, Color::srgb_u8(235, 239, 236)),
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
            Color::srgb_u8(235, 239, 236)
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
                        selection_color: Color::srgba(0.39, 0.56, 0.59, 0.44),
                        unfocused_selection_color: Color::srgba(0.30, 0.26, 0.21, 0.18),
                        selected_text_color: Some(CONTROL_TEXT),
                        selection_radius: 0.1,
                    });
                }
            }
        }
    }
}
