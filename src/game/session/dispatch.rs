//! Imperative session API — upper layers call these without importing message types
//! or registering handlers in [`SessionPlugin`].

use bevy::prelude::*;

use crate::game::state::WorldEntryMode;
use crate::game::state::{SimulationState, SolutionState};
use crate::game::ui::InventoryItems;
use crate::game::world::grid::WorldBlocks;
use crate::shared::save::{SaveSlot, SaveState};

use super::messages::{
    CreateNewFree, CreateNewPuzzle, CreateNewSolution, ExitToMenu, ExportAsPuzzle, LoadWorld,
    ResetSolution, SaveCurrentWorld, SaveCurrentWorldInvalidateSolutions, SaveWorldAsNewPuzzle,
    SwitchToEditMode,
};
use super::world_ops::{
    SaveCurrentWorldResult, save_current_world as save_current_world_impl,
    save_current_world_invalidate_solutions,
};

pub use super::world_ops::puzzle_save_needs_confirm;

pub fn save_current_world(commands: &mut Commands) {
    commands.queue(|world: &mut World| {
        save_current_world_in_world(world);
    });
}

/// 调试入口退出世界后返回主菜单。
pub fn exit_to_main_menu(commands: &mut Commands, save_first: bool) {
    commands.write_message(ExitToMenu {
        open_level_list: false,
        save_first,
        invalidate_solutions: false,
    });
}

/// 暂停菜单确认退出后，待存档流程结束再返回关卡列表。
pub fn exit_to_level_list_in_world(
    world: &mut World,
    save_first: bool,
    invalidate_solutions: bool,
) {
    world.write_message(ExitToMenu {
        open_level_list: true,
        save_first,
        invalidate_solutions,
    });
}

pub fn load_world(commands: &mut Commands, slot: SaveSlot, entry: WorldEntryMode) {
    commands.queue(move |world: &mut World| {
        load_world_in_world(world, slot, entry);
    });
}

pub fn save_current_world_in_world(world: &mut World) {
    world.write_message(SaveCurrentWorld);
}

/// 将另存为操作和保存成功后的去向一并交给会话处理。
pub fn save_world_as_new_puzzle_in_world(world: &mut World, name: String, return_to_levels: bool) {
    world.write_message(SaveWorldAsNewPuzzle {
        name,
        return_to_levels,
    });
}

pub fn export_as_puzzle_in_world(world: &mut World, name: String) {
    world.write_message(ExportAsPuzzle { name });
}

pub fn reset_solution_in_world(world: &mut World) {
    world.write_message(ResetSolution);
}

pub fn switch_to_edit_mode_in_world(world: &mut World, save_first: bool) {
    world.write_message(SwitchToEditMode { save_first });
}

pub fn load_world_in_world(world: &mut World, slot: SaveSlot, entry: WorldEntryMode) {
    world.write_message(LoadWorld { slot, entry });
}

pub fn create_new_puzzle_in_world(world: &mut World, name: String) {
    world.write_message(CreateNewPuzzle { name });
}

pub fn create_new_free_in_world(world: &mut World, name: String) {
    world.write_message(CreateNewFree { name });
}

/// 请求用默认名称创建方案并进入游戏。
pub fn create_new_solution_in_world(world: &mut World, puzzle: String) {
    world.write_message(CreateNewSolution { puzzle });
}

pub fn save_current_world_resources(
    world: &WorldBlocks,
    inventory: &InventoryItems,
    save_state: &mut SaveState,
    solution_state: &mut SolutionState,
    simulation: &SimulationState,
    player: Option<crate::shared::save::PlayerSave>,
) -> SaveCurrentWorldResult {
    save_current_world_impl(
        world,
        inventory,
        save_state,
        solution_state,
        simulation,
        player,
    )
}

pub fn save_current_world_invalidate_resources(
    world: &WorldBlocks,
    inventory: &InventoryItems,
    save_state: &mut SaveState,
    solution_state: &mut SolutionState,
    simulation: &SimulationState,
    player: Option<crate::shared::save::PlayerSave>,
) -> bool {
    save_current_world_invalidate_solutions(
        world,
        inventory,
        save_state,
        solution_state,
        simulation,
        player,
    )
}

pub fn save_current_world_invalidate_in_world(world: &mut World) {
    world.write_message(SaveCurrentWorldInvalidateSolutions);
}
