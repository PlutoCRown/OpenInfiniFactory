use bevy::picking::hover::{HoverMap, PreviousHoverMap};
use bevy::picking::pointer::PointerButton;
use bevy::picking::prelude::{PointerClick, PointerDrag, PointerDragEnd, PointerDragStart};
use bevy::prelude::*;

use crate::game::state::{GameMode, PlacementState, SolutionState, WorldEntryMode};
use crate::game::ui::components::ui_logical_bounds;
use crate::game::ui::core::runtime::{OverlayClosed, UiOverlay};
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::types::{FreeInventoryTab, InventoryItem};
use crate::game::ui::{
    CarriedItem, InlineTextEditState, InventoryItems, InventorySlot, PendingKeyBind, SlotArea,
    UiNavigation, pressed_slots,
};
use crate::shared::config::{ActionKeyName, GameConfig};
use crate::shared::touch_profile::TouchProfile;

use super::{InventoryTabButton, TouchInventoryState};

/// 背包功能自身的交互动作，不扩展公共 UI 动作枚举。
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InventoryAction {
    Slot(InventorySlot, PointerButton),
    Tab(FreeInventoryTab),
}

/// 将页签与物品槽的点击路由到当前背包实例。
pub(super) fn emit_inventory_actions(
    mut click: On<PointerClick>,
    mut writer: MessageWriter<InventoryAction>,
    slots: Query<&InventorySlot>,
    tabs: Query<&InventoryTabButton>,
    mut touch_inventory: ResMut<TouchInventoryState>,
    mode: Res<State<GameMode>>,
    nav: Res<UiNavigation>,
    solution: Res<SolutionState>,
) {
    if nav.modal().is_some() || *mode.get() != GameMode::Playing {
        return;
    }
    let kind = if let Ok(&slot) = slots.get(click.entity) {
        if !nav.is_inventory_open() && slot.area != SlotArea::Hotbar {
            return;
        }
        if click.pointer.id.get_touch_id().is_some() {
            touch_inventory.pointer = Some(click.pointer.position);
        }
        InventoryAction::Slot(slot, click.button)
    } else if let Ok(tab) = tabs.get(click.entity)
        && nav.is_inventory_open()
        && solution.entry == WorldEntryMode::Free
        && primary_click(&mut click)
    {
        InventoryAction::Tab(tab.0)
    } else {
        return;
    };
    click.propagate(false);
    writer.write(kind);
}

/// 鼠标、触控和数字键共用的物品栏编辑状态。
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct InventoryEdit<'w> {
    inventory: ResMut<'w, InventoryItems>,
    carried: ResMut<'w, CarriedItem>,
    placement: ResMut<'w, PlacementState>,
    solution: ResMut<'w, SolutionState>,
}

impl InventoryEdit<'_> {
    /// 操作物品后放弃未完成的世界编辑。
    fn clear_selection(&mut self) {
        self.placement.selection.clear();
        self.placement.edit_gesture = None;
    }

    /// 仅在内容确实变化时将方案标脏。
    fn replace_slot(&mut self, index: usize, item: Option<InventoryItem>) -> Option<InventoryItem> {
        let old = self.inventory.hotbar[index];
        if old != item {
            self.inventory.hotbar[index] = item;
            self.solution.dirty = true;
        }
        old
    }

    /// 手持物品覆盖快捷格，空手则取走原有物品，保留当前选中位置。
    fn use_slot(&mut self, index: usize) {
        let item = self.carried.take();
        let old = self.replace_slot(index, item);
        if item.is_none() {
            self.carried.set(old);
        }
        self.clear_selection();
    }

    /// 按拾取键清空快捷格，不影响其他格携带的物品。
    fn discard(&mut self, slot: InventorySlot) {
        if slot.area == SlotArea::Hotbar {
            self.replace_slot(slot.index, None);
            if self.placement.selected == slot.index {
                self.carried.clear();
            }
        }
        self.clear_selection();
    }
}

/// 处理本次游戏实例内的页签切换和槽位操作。
pub(super) fn dispatch_inventory_slot_actions(
    mut actions: MessageReader<InventoryAction>,
    config: Res<GameConfig>,
    mut edit: InventoryEdit,
    mut free_tab: ResMut<FreeInventoryTab>,
    touch: Res<TouchProfile>,
    mut pointer: ResMut<TouchInventoryState>,
    nav: Res<UiNavigation>,
) {
    let pick = match config.input(ActionKeyName::Pick).mouse_button() {
        None | Some(MouseButton::Middle) => PointerButton::Middle,
        Some(MouseButton::Right) => PointerButton::Secondary,
        Some(_) => PointerButton::Primary,
    };
    for &action in actions.read() {
        match action {
            InventoryAction::Tab(tab) => {
                if edit.solution.entry != WorldEntryMode::Free || *free_tab == tab {
                    continue;
                }
                *free_tab = tab;
                edit.inventory.fill_free_backpack(tab);
                *pointer = default();
            }
            InventoryAction::Slot(slot, button) if !nav.is_inventory_open() => {
                if slot.area == SlotArea::Hotbar && button == PointerButton::Primary {
                    edit.placement.select_slot(slot.index);
                }
            }
            // 拾取键可绑定主键，优先于普通点击。
            InventoryAction::Slot(slot, button) if !touch.enabled && button == pick => {
                edit.discard(slot)
            }
            InventoryAction::Slot(slot, PointerButton::Primary) => {
                let hotbar = slot.area == SlotArea::Hotbar;
                if hotbar {
                    edit.use_slot(slot.index);
                } else {
                    if edit.carried.take().is_none() {
                        edit.carried.set(edit.inventory.item(&slot));
                    }
                    edit.clear_selection();
                }
                if touch.enabled {
                    pointer.selected = if hotbar { None } else { edit.carried.item() };
                }
            }
            _ => {}
        }
    }
}

/// 触控拖动从背包目录拿起物品，并关闭点选 tooltip
pub(super) fn touch_inventory_drag_started(
    mut drag_start: On<PointerDragStart>,
    touch: Res<TouchProfile>,
    ui_navigation: Res<UiNavigation>,
    slots: Query<(&InventorySlot, &ComputedNode, &UiGlobalTransform)>,
    ui_scale: Res<UiScale>,
    inventory: Res<InventoryItems>,
    mut carried: ResMut<CarriedItem>,
    mut touch_inventory: ResMut<TouchInventoryState>,
) {
    if !touch.enabled
        || !ui_navigation.is_inventory_open()
        || ui_navigation.modal().is_some()
        || touch_inventory.drag.is_some()
        || drag_start.button != PointerButton::Primary
    {
        return;
    }
    let Ok((slot, computed, transform)) = slots.get(drag_start.entity) else {
        return;
    };
    if slot.area != SlotArea::Backpack {
        return;
    }
    let Some(item) = inventory.item(slot) else {
        return;
    };
    drag_start.propagate(false);
    // 抓取偏移和指针都用窗口逻辑坐标，避免 UI 缩放让预览偏离手指。
    let center = ui_logical_bounds(computed, transform).center() * ui_scale.0;
    *touch_inventory = TouchInventoryState {
        pointer: Some(center),
        drag: Some((drag_start.pointer.id, drag_start.pointer.position - center)),
        selected: None,
    };
    carried.set(Some(item));
}

/// 触控拖动时记录手指位置，让手持物品图标跟随手指
pub(super) fn touch_inventory_dragged(
    mut drag: On<PointerDrag>,
    touch: Res<TouchProfile>,
    mut touch_inventory: ResMut<TouchInventoryState>,
) {
    let Some((id, offset)) = touch_inventory.drag else {
        return;
    };
    if !touch.enabled || drag.pointer.id != id || drag.button != PointerButton::Primary {
        return;
    }
    drag.propagate(false);
    touch_inventory.pointer = Some(drag.pointer.position - offset);
}

/// 触控拖动结束时放入手指下的快捷栏，否则取消手持
pub(super) fn touch_inventory_drag_ended(
    mut drag_end: On<PointerDragEnd>,
    touch: Res<TouchProfile>,
    slots: Query<&InventorySlot>,
    previous_hover: Res<PreviousHoverMap>,
    hover: Res<HoverMap>,
    mut edit: InventoryEdit,
    mut touch_inventory: ResMut<TouchInventoryState>,
) {
    let id = drag_end.pointer.id;
    if !touch.enabled
        || touch_inventory.drag.map(|(owner, _)| owner) != Some(id)
        || drag_end.button != PointerButton::Primary
    {
        return;
    }
    drag_end.propagate(false);
    // 与 Bevy 的松手事件一致，优先使用抬手前高亮的格子，快速拖入时再查当前帧。
    let target = [previous_hover.get(&id), hover.get(&id)]
        .into_iter()
        .flatten()
        .flat_map(|hits| hits.keys())
        .filter_map(|entity| slots.get(*entity).ok())
        .find(|slot| slot.area == SlotArea::Hotbar)
        .map(|slot| slot.index);
    if let (Some(index), Some(item)) = (target, edit.carried.take()) {
        edit.replace_slot(index, Some(item));
    }
    *touch_inventory = default();
    edit.clear_selection();
}

/// 背包关闭后清除触控点选和拖动状态，避免下次打开残留
pub(super) fn reset_closed_touch_inventory(
    touch: Res<TouchProfile>,
    ui_navigation: Res<UiNavigation>,
    mut carried: ResMut<CarriedItem>,
    mut touch_inventory: ResMut<TouchInventoryState>,
) {
    if touch.enabled
        && !ui_navigation.is_inventory_open()
        && (touch_inventory.selected.is_some() || touch_inventory.drag.is_some())
    {
        carried.clear();
        *touch_inventory = default();
    }
}

/// 背包打开时数字键：有手持放到对应快捷栏，空手则拿起该格物品
pub(super) fn inventory_hotbar_digit_input(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<State<GameMode>>,
    ui_navigation: Res<UiNavigation>,
    pending_key_bind: Res<PendingKeyBind>,
    inline_edit: Res<InlineTextEditState>,
    mut edit: InventoryEdit,
) {
    if *mode.get() != GameMode::Playing || !ui_navigation.is_inventory_open() {
        return;
    }
    let typing = pending_key_bind.0.is_some() || inline_edit.is_active();
    if typing || ui_navigation.modal().is_some() {
        return;
    }

    for index in pressed_slots(&keys) {
        edit.use_slot(index);
    }
}

/// 关闭背包时丢弃指针副本，保留已完成的快捷栏编辑。
pub(super) fn clear_carried_item_on_close(
    closed: On<OverlayClosed>,
    mut carried: ResMut<CarriedItem>,
) {
    if closed.0 == UiOverlay::Inventory {
        carried.clear();
    }
}
