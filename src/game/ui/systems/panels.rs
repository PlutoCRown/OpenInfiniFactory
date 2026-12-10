use bevy::ecs::system::SystemParam;
use bevy::picking::pointer::PointerButton;
use bevy::picking::prelude::{PointerClick, PointerDrag, PointerDragEnd, PointerDragStart};
use bevy::prelude::*;

use crate::game::blocks::BlockPresent;
use crate::game::state::{GameMode, UiPanelId};
use crate::game::ui::components::{form::show_if, ui_logical_bounds, window_to_ui};
use crate::game::ui::core::modal::DialogState;
use crate::game::ui::core::runtime::{OverlayClosed, UiOverlay};
use crate::game::ui::core::{StartMenuPage, UiModal};
use crate::game::ui::types::{
    DropdownSurface, InlineTextEditState, OpenBlockPanelDropdown, OpenSettingsDropdown,
    PanelCloseButton, PanelDragState, PanelTitleBar, PanelVisibility, PanelWindow, PendingKeyBind,
    UiNavigation,
};
use crate::game::world::grid::WorldBlocks;

/// 点击下拉触发器与列表之外的 UI 时关闭所有下拉
pub fn dismiss_dropdowns_on_outside_click(
    click: On<PointerClick>,
    surfaces: Query<(), With<DropdownSurface>>,
    parents: Query<&ChildOf>,
    mut open_block_dropdown: ResMut<OpenBlockPanelDropdown>,
    mut open_settings_dropdown: ResMut<OpenSettingsDropdown>,
) {
    if open_block_dropdown.0.is_none() && open_settings_dropdown.0.is_none() {
        return;
    }

    if std::iter::once(click.entity)
        .chain(parents.iter_ancestors(click.entity))
        .any(|entity| surfaces.contains(entity))
    {
        return;
    }
    open_block_dropdown.0 = None;
    open_settings_dropdown.0 = None;
}

/// 关闭覆盖层所需的 UI 资源集合（权威簇 C4）
#[derive(SystemParam)]
pub struct PanelCloseDeps<'w> {
    pub ui_navigation: ResMut<'w, UiNavigation>,
    dialog: ResMut<'w, DialogState>,
    pub open_block_dropdown: ResMut<'w, OpenBlockPanelDropdown>,
    pub open_settings_dropdown: ResMut<'w, OpenSettingsDropdown>,
    pub pending_key_bind: ResMut<'w, PendingKeyBind>,
    pub inline_edit: ResMut<'w, InlineTextEditState>,
    pub drag: ResMut<'w, PanelDragState>,
}

impl PanelCloseDeps<'_> {
    /// 关闭 活动面板（设置 / 系统方块）
    fn dismiss_active_panel(&mut self, commands: &mut Commands) -> bool {
        if self.ui_navigation.active_panel().is_none() {
            return false;
        };

        if self.ui_navigation.is_settings_open() {
            self.open_settings_dropdown.0 = None;
            self.pending_key_bind.0 = None;
        }
        self.open_block_dropdown.0 = None;
        self.inline_edit.clear();
        self.ui_navigation.close_panel(commands);
        self.drag.0 = None;
        true
    }

    /// 关闭模态与 面板（确认/输入/下拉/设置/方块）
    fn dismiss_modals_and_host_panels(&mut self, commands: &mut Commands) -> bool {
        match self.ui_navigation.modal() {
            Some(UiModal::LevelComplete) => self.ui_navigation.close_modal(),
            Some(UiModal::ConfirmNextLevel) => {
                self.ui_navigation.open_modal(UiModal::LevelComplete)
            }
            Some(UiModal::Confirm | UiModal::TextPrompt) => self.dialog.cancel(),
            _ if self.open_block_dropdown.0.is_some()
                || self.open_settings_dropdown.0.is_some() =>
            {
                self.open_block_dropdown.0 = None;
                self.open_settings_dropdown.0 = None;
            }
            _ if self.ui_navigation.tutorial().is_some() => self.ui_navigation.close_tutorial(),
            _ => return self.dismiss_active_panel(commands),
        }
        true
    }

    /// 关闭最顶层覆盖 UI（Esc / 关钮共用）
    /// 顺序：输入框 → 确认框 → 下拉 → 面板 → 背包 → 暂停
    pub fn dismiss_playing_overlay(&mut self, commands: &mut Commands) -> bool {
        if self.dismiss_modals_and_host_panels(commands) {
            return true;
        }
        if self.ui_navigation.is_inventory_open() {
            self.ui_navigation.close_inventory();
            commands.trigger(OverlayClosed(UiOverlay::Inventory));
            return true;
        }
        if self.ui_navigation.is_paused() {
            self.ui_navigation.close_pause();
            return true;
        }
        false
    }

    /// 主菜单 Esc：先关模态/设置，再从存档列表退回主菜单
    pub fn dismiss_start_menu_overlay(&mut self, commands: &mut Commands) -> bool {
        if self.dismiss_modals_and_host_panels(commands) {
            return true;
        }
        if self.ui_navigation.start_menu() == StartMenuPage::SaveList {
            self.ui_navigation.show_start_menu(StartMenuPage::Main);
            return true;
        }
        false
    }
}

/// 按导航状态同步显隐，并恢复未拖动面板的默认布局。
pub fn update_panel_visibility(
    mode: Res<State<GameMode>>,
    ui_navigation: Res<UiNavigation>,
    world: Res<WorldBlocks>,
    mut open_block_dropdown: ResMut<OpenBlockPanelDropdown>,
    editor: Option<Res<crate::game::ui::features::virtual_remote::VirtualLayoutEditor>>,
    mut previous_editor: Local<bool>,
    mut panels: Query<(
        Ref<PanelVisibility>,
        &mut Node,
        &mut Visibility,
        &mut PanelWindow,
        &mut UiTransform,
        &mut GlobalZIndex,
    )>,
) {
    let active_panel = ui_navigation.active_panel();
    if open_block_dropdown.0.is_some()
        && !active_block_has_panel(&ui_navigation, &world, active_panel)
    {
        open_block_dropdown.0 = None;
    }

    let editor_changed =
        std::mem::replace(&mut *previous_editor, editor.is_some()) != editor.is_some();
    let changed = mode.is_changed() || ui_navigation.is_changed() || editor_changed;
    for (panel, mut style, mut visibility, mut position, mut transform, mut z) in &mut panels {
        if !changed && !panel.is_added() {
            continue;
        }
        let visible = match *panel {
            PanelVisibility::Bound(id) => active_panel == Some(id),
            PanelVisibility::StartMenuPage(page) => {
                *mode.get() == GameMode::StartMenu && ui_navigation.start_menu() == page
            }
            PanelVisibility::PauseMenu => {
                *mode.get() == GameMode::Playing && ui_navigation.is_paused()
            }
            PanelVisibility::Inventory => {
                *mode.get() == GameMode::Playing && ui_navigation.is_inventory_open()
            }
            PanelVisibility::ConfirmDialog => ui_navigation.modal() == Some(UiModal::Confirm),
        };
        let layer = match *panel {
            PanelVisibility::Bound(id) => panel_layer_z(ui_navigation.panel_layer(id)),
            PanelVisibility::ConfirmDialog if editor.is_some() => 60_000,
            PanelVisibility::ConfirmDialog => {
                panel_layer_z(ui_navigation.top_modal_layer()) + PANEL_LAYER_STEP
            }
            _ => 100,
        };
        z.set_if_neq(GlobalZIndex(layer));
        show_if(&mut style, visible);
        visibility.set_if_neq(if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if !visible && position.dragged {
            *transform = position.reset(&mut style);
        }
    }
}

/// 主键点击关闭钮时只关闭最上层面板。
pub fn panel_close_clicked(
    mut click: On<PointerClick>,
    mut close: PanelCloseDeps,
    mut commands: Commands,
    close_buttons: Query<(), With<PanelCloseButton>>,
) {
    if click.button != PointerButton::Primary || close_buttons.get(click.entity).is_err() {
        return;
    }
    click.propagate(false);
    close.dismiss_playing_overlay(&mut commands);
}

/// 标题栏开始拖动时保存实际布局位置，并清除初始居中变换。
pub fn panel_drag_started(
    mut event: On<PointerDragStart>,
    title_bars: Query<&ChildOf, With<PanelTitleBar>>,
    mut panels: Query<(
        &mut Node,
        &ComputedNode,
        &UiGlobalTransform,
        &mut UiTransform,
        &mut PanelWindow,
        Option<&ChildOf>,
    )>,
    geometry: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut drag: ResMut<PanelDragState>,
) {
    if event.button != PointerButton::Primary || event.entity != event.original_event_target() {
        return;
    }
    let Ok(panel) = title_bars.get(event.entity) else {
        return;
    };
    let panel_entity = panel.parent();
    let Ok((mut style, computed, transform, mut local_transform, mut position, parent)) =
        panels.get_mut(panel_entity)
    else {
        return;
    };
    let origin = parent
        .and_then(|parent| geometry.get(parent.parent()).ok())
        .map(|(computed, transform)| ui_logical_bounds(computed, transform).min)
        .unwrap_or(Vec2::ZERO);
    let top_left = ui_logical_bounds(computed, transform).min - origin;
    style.position_type = PositionType::Absolute;
    style.left = px(top_left.x);
    style.top = px(top_left.y);
    *local_transform = UiTransform::IDENTITY;
    position.dragged = true;
    drag.0 = Some((event.pointer.id, panel_entity));
    event.propagate(false);
}

/// 拖动增量换算成 UI 布局单位，避免缩放与居中位移造成跳跃。
pub fn panel_dragged(
    mut event: On<PointerDrag>,
    mut drag: ResMut<PanelDragState>,
    ui_scale: Res<UiScale>,
    mut panels: Query<&mut Node, With<PanelWindow>>,
) {
    if event.button != PointerButton::Primary {
        return;
    }
    let Some(panel) = drag.panel_for(event.pointer.id) else {
        return;
    };
    let Ok(mut style) = panels.get_mut(panel) else {
        drag.0 = None;
        return;
    };
    let (Val::Px(left), Val::Px(top)) = (style.left, style.top) else {
        drag.0 = None;
        return;
    };
    let delta = window_to_ui(event.delta, &ui_scale);
    style.left = Val::Px((left + delta.x).max(10.0));
    style.top = Val::Px((top + delta.y).max(10.0));
    event.propagate(false);
}

/// 仅由当前拖动指针结束面板拖拽。
pub fn panel_drag_ended(mut event: On<PointerDragEnd>, mut drag: ResMut<PanelDragState>) {
    if event.button == PointerButton::Primary && drag.panel_for(event.pointer.id).is_some() {
        event.propagate(false);
        drag.0 = None;
    }
}

/// 检查当前方块是否仍对应正在显示的面板。
fn active_block_has_panel(
    ui_navigation: &UiNavigation,
    world: &WorldBlocks,
    active_panel: Option<UiPanelId>,
) -> bool {
    let Some(pos) = ui_navigation.active_block_pos() else {
        return false;
    };
    world
        .system_blocks()
        .get(&pos)
        .or_else(|| world.blocks().get(&pos))
        .and_then(|block| block.kind.ui_panel())
        == active_panel
}

/// 普通面板的起始层级。
const PANEL_LAYER_BASE: i32 = 1_000;
/// 相邻面板预留的子控件层级空间。
const PANEL_LAYER_STEP: i32 = 20;

/// 将导航栈索引换算成面板绘制层级。
fn panel_layer_z(layer: Option<usize>) -> i32 {
    PANEL_LAYER_BASE + layer.unwrap_or_default() as i32 * PANEL_LAYER_STEP
}
