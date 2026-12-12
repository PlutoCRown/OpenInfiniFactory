//! 虚拟遥感控件生成

use bevy::prelude::*;

use crate::game::ui::components::{
    BUTTON_BORDER_X, UiIcon, localized_text, overlay_node, pressed_border, raised_border, root_node,
};
use crate::shared::config::{
    VIRTUAL_LAYOUT_REF_EDGE, VirtualControlAnchor, VirtualControlId, VirtualControlTransform,
    VirtualControlsLayout,
};
use crate::shared::touch_profile::TouchProfile;

use super::{AlternatePreview, Hud, Knob, LandscapeHint, Target};

use VirtualControlId::*;

/// 统一运行时与布局编辑的指针单位。
pub(super) fn height_unit(windows: &Query<&Window, With<bevy::window::PrimaryWindow>>) -> f32 {
    windows
        .single()
        .map(|w| (w.width().min(w.height()) / VIRTUAL_LAYOUT_REF_EDGE).max(0.01))
        .unwrap_or(1.0)
}

/// 摇杆刻度和编辑器十字线都绕标记中心定位，且不拦截触控。
pub(super) fn guide(center: Val2, size: Val2, radius: Val, color: Color) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: center.x,
            top: center.y,
            width: size.x,
            height: size.y,
            border_radius: BorderRadius::all(radius),
            ..default()
        },
        UiTransform::from_translation(Val2::percent(-50.0, -50.0)),
        BackgroundColor(color),
        Pickable::IGNORE,
    )
}

/// 控件默认底色
pub const CTRL_BG: Color = Color::srgba(0.15, 0.19, 0.21, 0.60);
/// 控件按下底色
pub const CTRL_BG_PRESSED: Color = Color::srgba(0.18, 0.20, 0.24, 0.82);
/// 摇杆芯默认色
pub const KNOB_BG: Color = Color::srgba(0.91, 0.94, 0.91, 0.86);
/// 摇杆芯按下色
pub const KNOB_BG_PRESSED: Color = Color::srgba(0.55, 0.58, 0.62, 0.95);

/// 参考短边坐标 → 视口短边百分比（Bevy 按 physical viewport 解析，与 DPI 无关）
fn ref_to_vmin(ref_px: f32) -> Val {
    Val::VMin(ref_px / VIRTUAL_LAYOUT_REF_EDGE * 100.0)
}

/// 控件在参考短边（720）下的边长
pub fn control_ref_size(id: VirtualControlId, transform: VirtualControlTransform) -> f32 {
    id.ref_size() * transform.scale.max(super::editor::SCALE_MIN)
}

/// 在 PlayingUiRoot / 布局编辑器下生成虚拟遥感
pub fn spawn_virtual_remote(
    root: &mut ChildSpawnerCommands,
    touch: &TouchProfile,
    for_editor: bool,
) {
    if !touch.enabled {
        return;
    }

    let mut layer = root.spawn((root_node(), Pickable::IGNORE));
    if !for_editor {
        layer.insert(Hud);
    }
    layer.with_children(|hud| {
        // 视角区位于快捷栏和动作键下方，预览时由编辑器的空白热区处理。
        if !for_editor {
            hud.spawn((
                root_node(),
                Target::Look,
                Hud,
                GlobalZIndex(2),
                Pickable::default(),
            ));
        }
        for &id in VirtualControlId::ALL {
            spawn_control(hud, id, for_editor);
        }
        if !for_editor && cfg!(target_arch = "wasm32") {
            hud.spawn((
                Node {
                    display: Display::None,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..overlay_node()
                },
                BackgroundColor(Color::srgba(0.02, 0.02, 0.04, 0.92)),
                LandscapeHint,
                Visibility::Visible,
                GlobalZIndex(1000),
                Pickable::default(),
            ))
            .with_child(localized_text(
                "virtual.landscape_hint",
                22.0,
                Color::srgb(0.92, 0.94, 0.96),
            ));
        }
    });
}

/// 游玩和布局预览共用动作图标，摇杆单独绘制。
fn control_icon(action: VirtualControlId) -> Option<UiIcon> {
    Some(match action {
        Joystick => return None,
        Jump => UiIcon::TouchJump,
        Place => UiIcon::TouchPlace,
        Delete => UiIcon::Delete,
        Pause => UiIcon::TouchMenu,
        Simulate => UiIcon::PauseResume,
        SimFast => UiIcon::TouchFast,
        SimStep => UiIcon::TouchStep,
        Rotate => UiIcon::TouchRotate,
        Alternate => UiIcon::PauseToggleMode,
        Inventory => UiIcon::TouchInventory,
        BlockConfig => UiIcon::PauseSettings,
    })
}

/// 根据控件规格生成摇杆或动作键。
fn spawn_control(parent: &mut ChildSpawnerCommands, id: VirtualControlId, for_editor: bool) {
    let mut entity = parent.spawn((
        control_node(id, &VirtualControlsLayout::DEFAULT, 0.0),
        BackgroundColor(CTRL_BG),
        raised_border(),
        Target::Button(id),
        Pickable::default(),
        GlobalZIndex(if for_editor { super::EDITOR_Z + 1 } else { 10 }),
    ));
    if for_editor {
        entity.insert(Visibility::Visible);
    } else {
        entity
            .insert(Hud)
            .insert_if(Visibility::Hidden, || matches!(id, BlockConfig | Alternate));
    }

    entity.with_children(|btn| {
        if id == Joystick {
            let tick = Color::srgba(0.90, 0.94, 0.92, 0.68);
            for at in [9.0, 91.0] {
                btn.spawn(guide(
                    Val2::percent(50., at),
                    Val2::percent(2., 8.),
                    Val::ZERO,
                    tick,
                ));
                btn.spawn(guide(
                    Val2::percent(at, 50.),
                    Val2::percent(8., 2.),
                    Val::ZERO,
                    tick,
                ));
            }
            btn.spawn((
                knob_node(Vec2::ZERO),
                BackgroundColor(KNOB_BG),
                raised_border(),
                Knob,
                Pickable::IGNORE,
            ));
        } else {
            let size = if id == Alternate && !for_editor {
                70
            } else {
                52
            };
            let node = Node {
                width: percent(size),
                height: percent(size),
                flex_shrink: 0.,
                ..default()
            };
            if id == Alternate && !for_editor {
                btn.spawn((
                    node,
                    ImageNode::default(),
                    AlternatePreview,
                    Pickable::IGNORE,
                ));
            } else if let Some(icon) = control_icon(id) {
                btn.spawn((node, icon, Pickable::IGNORE));
            }
        }
    });
}

/// 左右锚点从屏幕边距开始计算，保留每个控件的独立偏移和居中锚点。
pub(super) fn control_node(
    id: VirtualControlId,
    layout: &VirtualControlsLayout,
    margin: f32,
) -> Node {
    use VirtualControlAnchor::*;
    let t = layout.transform(id);
    let size = control_ref_size(id, t);
    let mut node = Node {
        position_type: PositionType::Absolute,
        width: ref_to_vmin(size),
        height: ref_to_vmin(size),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border: UiRect::all(Val::Px(BUTTON_BORDER_X)),
        border_radius: BorderRadius::all(percent(50)),
        ..default()
    };
    let x = ref_to_vmin(t.offset_x);
    let y = ref_to_vmin(t.offset_y);
    match id.anchor() {
        TopLeft | BottomLeft => {
            node.left = percent(margin * 100.0);
            node.margin.left = x;
        }
        BottomCenter => {
            node.left = percent(50);
            node.margin.left = ref_to_vmin(t.offset_x - size * 0.5);
        }
        _ => {
            node.right = percent(margin * 100.0);
            node.margin.right = x;
        }
    }
    match id.anchor() {
        TopLeft | TopRight | TopRightColumn => node.top = y,
        _ => node.bottom = y,
    }
    node
}

/// 归一化手指位移只需乘上摇杆盘半径，不受窗口尺寸与 DPI 影响。
pub(super) fn knob_node(stick: Vec2) -> Node {
    let offset = stick * 50.0;
    Node {
        width: Val::Percent(42.0),
        height: Val::Percent(42.0),
        position_type: PositionType::Absolute,
        left: Val::Percent(29.0 + offset.x),
        top: Val::Percent(29.0 + offset.y),
        border_radius: BorderRadius::all(percent(50)),
        border: UiRect::all(Val::Px(2.0)),
        ..default()
    }
}

/// 控件底色和边框共用玩家配置的不透明度。
pub(super) fn control_style(pressed: bool, opacity: f32) -> (BackgroundColor, BorderColor) {
    let (fill, border) = if pressed {
        (CTRL_BG_PRESSED, pressed_border())
    } else {
        (CTRL_BG, raised_border())
    };
    (
        BackgroundColor(fill.with_alpha(fill.alpha() * opacity)),
        BorderColor::all(border.top.with_alpha(opacity)),
    )
}

/// 摇杆芯保留基础透明度和按压反馈。
pub(super) fn knob_color(pressed: bool, opacity: f32) -> BackgroundColor {
    let base = if pressed { KNOB_BG_PRESSED } else { KNOB_BG };
    BackgroundColor(base.with_alpha(base.alpha() * opacity))
}
