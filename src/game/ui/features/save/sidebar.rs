//! 存档栏与预览区之间的可拖动分隔条。
use bevy::picking::{hover::Hovered, pointer::PointerButton};
use bevy::prelude::*;

use crate::game::ui::components::{ui_logical_bounds, window_to_ui};

/// 鼠标与触屏共享整高的拖动热区。
const GRIP_WIDTH: f32 = 22.;

/// 在本次运行中记住侧栏占比，窗口缩小时保留用户偏好。
#[derive(Resource)]
pub(super) struct SidebarWidth(f32);

impl Default for SidebarWidth {
    /// 初次打开时沿用原有的左右比例。
    fn default() -> Self {
        Self(0.32)
    }
}

/// 限定两侧的可用空间，窄窗口优先留出预览区。
fn constrained_width(width: f32, requested: f32) -> f32 {
    let min = 276_f32.min(width * 0.35);
    let max = (width - 380.).clamp(width * 0.4, width * 0.6);
    requested.clamp(min, max)
}

/// 左栏宽度由同级分隔条控制。
#[derive(Component)]
pub(crate) struct SaveSidebar;

/// 标记可拖动区域以刷新把手的悬停反馈。
#[derive(Component)]
pub(super) struct Divider;

/// 在两栏之间显示竖向把手，子节点不拦截拖动。
pub(crate) fn spawn_divider(body: &mut ChildSpawnerCommands) {
    body.spawn((
        Divider,
        Hovered::default(),
        Node {
            width: px(GRIP_WIDTH),
            height: percent(100),
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::default(),
    ))
    .observe(drag_divider)
    .with_child((
        Node {
            width: px(5),
            height: px(66),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::NONE),
        Pickable::IGNORE,
    ));
}

/// 直接按指针相对内容区的位置计算宽度，避免连续拖动积累舍入误差。
fn drag_divider(
    mut event: On<PointerDrag>,
    parents: Query<&ChildOf>,
    geometry: Query<(&ComputedNode, &UiGlobalTransform)>,
    scale: Res<UiScale>,
    mut preferred: ResMut<SidebarWidth>,
) {
    if event.button != PointerButton::Primary {
        return;
    }
    let Ok(parent) = parents.get(event.entity) else {
        return;
    };
    let Ok((node, transform)) = geometry.get(parent.parent()) else {
        return;
    };
    let bounds = ui_logical_bounds(node, transform);
    let width = bounds.width() - GRIP_WIDTH;
    if width > 0. {
        let x = window_to_ui(event.pointer.position, &scale).x - bounds.min.x - GRIP_WIDTH * 0.5;
        preferred.0 = constrained_width(width, x) / width;
        event.propagate(false);
    }
}

/// 按最新布局限制侧栏宽度，同时给分隔条提供悬停反馈。
pub(super) fn sync_sidebar(
    preferred: Res<SidebarWidth>,
    mut sidebars: Query<(&ChildOf, &mut Node), With<SaveSidebar>>,
    geometry: Query<&ComputedNode>,
    dividers: Query<(&Hovered, &Children), (With<Divider>, Changed<Hovered>)>,
    mut colors: Query<&mut BackgroundColor>,
) {
    for (parent, mut style) in &mut sidebars {
        let Ok(node) = geometry.get(parent.parent()) else {
            continue;
        };
        let width = node.size().x * node.inverse_scale_factor() - GRIP_WIDTH;
        if width > 0. {
            let next = px(constrained_width(width, width * preferred.0));
            if style.width != next {
                style.width = next;
            }
        }
    }
    for (hover, children) in &dividers {
        if let Ok(mut color) = colors.get_mut(children[0]) {
            color.0 = if hover.get() {
                Color::srgb_u8(32, 103, 95)
            } else {
                Color::srgb_u8(151, 167, 163)
            };
        }
    }
}
