//! 本地玩家会话：放置/背包/模式/撤销/工具临时态
//!
//! 各输入系统仅声明所需的玩家资源。

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::game::edit_history::EditHistory;
use crate::game::state::{BuilderMode, PlacementState};
use crate::game::ui::{CarriedItem, InventoryItem, InventoryItems};
use crate::game::world::grid::BlockSettings;

/// 系统方块配置剪贴板
#[derive(Resource, Default)]
pub struct BlockSettingsClipboard(pub Option<BlockSettings>);

/// Ctrl+X 临时换成选区工具时，记下被替换的快捷栏物品（含空槽）
#[derive(Resource, Default)]
pub struct SelectionToolSwap {
    pub displaced: Option<Option<InventoryItem>>,
}

/// 放置事务需要的玩家状态
#[derive(SystemParam)]
pub struct PlacementPlayerMut<'w> {
    pub placement: ResMut<'w, PlacementState>,
    pub inventory: ResMut<'w, InventoryItems>,
    pub builder_mode: ResMut<'w, BuilderMode>,
    pub edit_history: ResMut<'w, EditHistory>,
}

/// 悬停计算需要的玩家状态
#[derive(SystemParam)]
pub struct HoverPlayerMut<'w> {
    pub placement: ResMut<'w, PlacementState>,
    pub inventory: Res<'w, InventoryItems>,
    pub builder_mode: Res<'w, BuilderMode>,
}

/// 快捷栏与菜单输入需要的玩家状态
#[derive(SystemParam)]
pub struct GameplayInputPlayerMut<'w> {
    pub placement: ResMut<'w, PlacementState>,
    pub inventory: ResMut<'w, InventoryItems>,
    pub carried: ResMut<'w, CarriedItem>,
}

/// 配置剪贴与选区工具需要的玩家状态
#[derive(SystemParam)]
pub struct ClipboardPlayerMut<'w> {
    pub placement: ResMut<'w, PlacementState>,
    pub inventory: ResMut<'w, InventoryItems>,
    pub builder_mode: Res<'w, BuilderMode>,
    pub edit_history: ResMut<'w, EditHistory>,
    pub clipboard: ResMut<'w, BlockSettingsClipboard>,
    pub tool_swap: ResMut<'w, SelectionToolSwap>,
}
