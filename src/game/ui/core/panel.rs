use bevy::prelude::*;

use super::runtime::StartMenuPage;

/// 面板初始按父级排布或居中，拖动后使用局部像素位置。
#[derive(Component, Default)]
pub struct PanelWindow {
    pub flow: bool,
    pub dragged: bool,
}

impl PanelWindow {
    /// 首次挂载与隐藏后重置共用锚点，流式布局由父容器决定位置。
    pub fn reset(&mut self, node: &mut Node) -> UiTransform {
        self.dragged = false;
        node.position_type = if self.flow {
            PositionType::Relative
        } else {
            PositionType::Absolute
        };
        node.left = if self.flow { Val::Auto } else { percent(50) };
        node.top = node.left;
        if self.flow {
            UiTransform::IDENTITY
        } else {
            UiTransform::from_translation(Val2::percent(-50., -50.))
        }
    }
}

/// 拖动操作只从面板标题栏开始。
#[derive(Component)]
pub struct PanelTitleBar;

#[derive(Component)]
pub struct PanelCloseButton;

/// 下拉触发器与弹层共同标记；用于判断点击是否发生在当前下拉内部
#[derive(Component)]
pub struct DropdownSurface;

impl DropdownSurface {
    /// 布局生效后再展示下拉层，设置菜单跟随按钮宽度，方块菜单保留网格宽度。
    pub(crate) fn sync(
        open: bool,
        style: &mut Mut<Node>,
        visibility: &mut Mut<Visibility>,
        list: &ComputedNode,
        trigger: Option<(&ComputedNode, &UiGlobalTransform)>,
        viewport: Vec2,
        match_width: bool,
    ) {
        use crate::game::ui::components::{form::show_if, ui_logical_bounds};
        let was_closed = style.display == Display::None;
        show_if(style, open);
        let Some((node, transform)) = trigger.filter(|(node, _)| !node.is_empty()) else {
            visibility.set_if_neq(Visibility::Hidden);
            return;
        };
        if !open || was_closed || list.is_empty() || list.size().y <= 1.0 {
            visibility.set_if_neq(Visibility::Hidden);
            return;
        }
        let bounds = ui_logical_bounds(node, transform);
        let mut size = list.size() * list.inverse_scale_factor();
        if match_width {
            size.x = bounds.width().max(120.);
            if style.width != px(size.x) {
                style.width = px(size.x);
            }
        }
        let margin = Vec2::splat(12.);
        let limit = (viewport - size - margin).max(margin);
        let below = bounds.max.y + 8.;
        let above = bounds.min.y - size.y - 8.;
        let top = if below <= limit.y || above < margin.y {
            below
        } else {
            above
        };
        let pos = Vec2::new(bounds.min.x, top).clamp(margin, limit);
        if style.left != px(pos.x) || style.top != px(pos.y) {
            style.left = px(pos.x);
            style.top = px(pos.y);
        }
        visibility.set_if_neq(Visibility::Visible);
    }
}

/// 当前面板拖拽的实体与指针身份。
#[derive(Resource, Default)]
pub struct PanelDragState(pub Option<(bevy::picking::pointer::PointerId, Entity)>);

impl PanelDragState {
    /// 其他指针的移动、释放和取消不影响本次拖拽。
    pub fn panel_for(&self, id: bevy::picking::pointer::PointerId) -> Option<Entity> {
        self.0
            .filter(|(pointer, _)| *pointer == id)
            .map(|(_, panel)| panel)
    }
}

#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub enum PanelVisibility {
    Bound(crate::game::state::UiPanelId),
    StartMenuPage(StartMenuPage),
    PauseMenu,
    Inventory,
    ConfirmDialog,
}
