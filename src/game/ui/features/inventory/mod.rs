//! 背包目录、快捷栏与物品提示。
mod actions;
mod render;

use bevy::picking::pointer::PointerId;
use bevy::prelude::*;

use crate::game::schedule::GameSet;
use crate::game::state::{BuilderMode, GameMode, WorldEntryMode};
use crate::game::ui::core::UiNavigation;
use crate::game::ui::types::{FreeInventoryTab, InventoryItem, InventoryItems};
use crate::shared::i18n::I18n;

/// 背包标题文字。
#[derive(Component)]
pub struct InventoryTitleText;

/// 自由模式的物品目录页签。
#[derive(Component)]
pub struct InventoryTabButton(pub FreeInventoryTab);

/// 快捷栏编号独立于物品文本。
#[derive(Component)]
pub struct SlotNumber;

/// 背包内最近拿起的物品说明。
#[derive(Component)]
pub struct ItemInspection;

/// 触控点选和拖拽都保留预览位置，拖拽额外记录指针与抓取偏移。
#[derive(Resource, Default)]
struct TouchInventoryState {
    selected: Option<InventoryItem>,
    pointer: Option<Vec2>,
    drag: Option<(PointerId, Vec2)>,
}

/// 初次挂载和切换建造模式时共用同一套标题文案。
pub(in crate::game::ui) fn inventory_title(
    locale: &I18n,
    entry: WorldEntryMode,
    mode: BuilderMode,
) -> String {
    let key = match (entry, mode) {
        (WorldEntryMode::Free, _) => "save.kind.free",
        (_, BuilderMode::Edit) => "mode.edit",
        (_, BuilderMode::Play) => "mode.play",
    };
    locale.fmt("inventory.title", &[("mode", locale.t(key))])
}

/// 注册背包交互，并让快捷栏和通用提示在背包关闭后继续刷新。
pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    /// 菜单阶段处理操作，界面阶段按需刷新常驻控件和背包内容。
    fn build(&self, app: &mut App) {
        app.add_message::<actions::InventoryAction>()
            .init_resource::<InventoryItems>()
            .init_resource::<TouchInventoryState>()
            .add_observer(actions::clear_carried_item_on_close)
            .add_observer(actions::emit_inventory_actions)
            .add_observer(actions::touch_inventory_drag_started)
            .add_observer(actions::touch_inventory_dragged)
            .add_observer(actions::touch_inventory_drag_ended)
            .add_systems(
                Update,
                (
                    actions::reset_closed_touch_inventory,
                    actions::inventory_hotbar_digit_input,
                    actions::dispatch_inventory_slot_actions,
                )
                    .in_set(GameSet::Menus),
            )
            .add_systems(
                Update,
                (
                    render::update_item_tooltip,
                    (
                        render::update_inventory_slots,
                        render::update_carried_item_ui,
                    )
                        .run_if(in_state(GameMode::Playing)),
                    (
                        render::update_inventory_title,
                        render::update_inventory_tabs,
                        render::inspect_inventory_item,
                    )
                        .run_if(|nav: Res<UiNavigation>| nav.is_inventory_open()),
                )
                    .in_set(GameSet::UiInventory),
            );
    }
}
