//! 表单问号与物品共用提示层，点选问号时可固定说明。
use bevy::ecs::system::SystemParam;
use bevy::picking::hover::HoverMap;
use bevy::picking::pointer::{PointerButton, PointerId};
use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use bevy::ui::CalculatedClip;

use crate::game::ui::components::{HelpButton, ui_logical_bounds};
use crate::game::ui::core::UiNavigation;
use crate::game::ui::types::HoverTooltip;

/// 主动收起后等鼠标移开，避免悬停立即重新打开说明。
#[derive(Resource, Default)]
pub(super) enum HelpState {
    #[default]
    Idle,
    Pinned(Entity),
    Dismissed(Entity),
}

/// 鼠标主键和轻触都能切换说明，点到其他位置时不拦截原控件的操作。
pub(super) fn toggle_help(
    mut click: On<PointerClick>,
    buttons: Query<(), With<HelpButton>>,
    mut state: ResMut<HelpState>,
) {
    if click.button != PointerButton::Primary || click.entity != click.original_event_target() {
        return;
    }
    if buttons.contains(click.entity) {
        click.propagate(false);
        *state = match *state {
            HelpState::Pinned(id) if id == click.entity => HelpState::Dismissed(id),
            _ => HelpState::Pinned(click.entity),
        };
    } else if !matches!(*state, HelpState::Idle) {
        *state = HelpState::Idle;
    }
}

/// 读取问号的实际位置和裁剪范围，使固定说明随面板滚动。
#[derive(SystemParam)]
pub(super) struct HelpButtons<'w, 's> {
    state: ResMut<'w, HelpState>,
    buttons: Query<
        'w,
        's,
        (
            &'static HelpButton,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
            Option<&'static CalculatedClip>,
        ),
    >,
}

impl HelpButtons<'_, '_> {
    /// 鼠标悬停时优先预览当前问号，隐藏或滚出视口的问号自动解除固定。
    pub(super) fn active(
        &mut self,
        hover: &HoverMap,
        nav: &UiNavigation,
    ) -> Option<(HoverTooltip, Vec2)> {
        let hovered = hover
            .get(&PointerId::Mouse)
            .and_then(|hits| hits.keys().copied().find(|&id| self.buttons.contains(id)));
        let visible = |id| {
            let (help, node, transform, visibility, clip) = self.buttons.get(id).ok()?;
            (nav.modal().is_none()
                && visibility.get()
                && !node.is_empty()
                && clip.is_none_or(|clip| clip.contains_point(transform.translation)))
            .then(|| (help.0, ui_logical_bounds(node, transform).center()))
        };
        match *self.state {
            HelpState::Dismissed(id) if hovered == Some(id) => return None,
            HelpState::Pinned(id) if let Some(tip) = visible(id) => {
                return hovered.and_then(visible).or(Some(tip));
            }
            HelpState::Idle => {}
            _ => *self.state = HelpState::Idle,
        }
        hovered.and_then(visible)
    }
}
