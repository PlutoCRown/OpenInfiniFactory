use bevy::prelude::*;

use crate::game::state::WorldEntryMode;

#[derive(Clone, Message)]
pub struct SaveCurrentWorld;

#[derive(Clone, Message)]
pub struct SaveCurrentWorldInvalidateSolutions;

#[derive(Clone, Message)]
pub struct SaveWorldAsNewPuzzle {
    pub name: String,
    pub return_to_list: bool,
}

/// Free：把场景+系统层导出为新谜题，不切换当前会话
#[derive(Clone, Message)]
pub struct ExportAsPuzzle {
    pub name: String,
}

/// 退出当前世界，可在返回菜单时直接打开当前存档所属列表。
#[derive(Clone, Message)]
pub struct ExitToMenu {
    pub open_save_list: bool,
    pub save_first: bool,
    /// 保存谜题时使关联方案失效（退出前专用）
    pub invalidate_solutions: bool,
}

#[derive(Clone, Message)]
pub struct ResetSolution;

#[derive(Clone, Message)]
pub struct SwitchToEditMode {
    pub save_first: bool,
}

/// 从谜题编辑态开始一次新的方案游玩会话。
#[derive(Clone, Message)]
pub struct BeginSolutionPlay;

#[derive(Clone, Message)]
pub struct LoadWorld {
    pub slot: crate::shared::save::SaveSlot,
    pub entry: WorldEntryMode,
}

#[derive(Clone, Message)]
pub struct CreateNewPuzzle {
    pub name: String,
}

#[derive(Clone, Message)]
pub struct CreateNewFree {
    pub name: String,
}

/// 指定新方案所属谜题，由会话层分配名称。
#[derive(Clone, Message)]
pub struct CreateNewSolution {
    pub puzzle: String,
}
