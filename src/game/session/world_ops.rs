use bevy::prelude::*;

use crate::game::simulation::markers::refresh_static_generated_markers;
use crate::game::state::{BuilderMode, GameMode, SimulationState, SolutionState, WorldEntryMode};
use crate::game::ui::{FreeInventoryTab, InventoryItems};
use crate::game::world::grid::WorldBlocks;
use crate::shared::save::{
    LoadedSave, PlayerSave, SaveKind, SaveSlot, SaveState, has_solutions_for_puzzle,
    invalidate_solutions_for_puzzle, mark_save_played, next_named_save, reset_solution_world,
    save_free, save_puzzle, save_solution, solution_names_for_puzzle, top_level_world_names,
};

use super::world_access::{PlayingWorldParams, SessionStateParams};

/// 世界快照是否进入持久化队列，落盘结果由存档序号确认。
pub enum SaveCurrentWorldResult {
    Queued,
    NeedsPuzzleConfirm,
    Failed,
}

pub fn puzzle_save_needs_confirm(save_state: &SaveState) -> bool {
    save_state.current_kind == Some(SaveKind::Puzzle)
        && save_state
            .current
            .as_ref()
            .is_some_and(|slot| has_solutions_for_puzzle(&slot.puzzle))
}

pub fn save_current_world(
    world: &WorldBlocks,
    inventory: &InventoryItems,
    save_state: &mut SaveState,
    solution_state: &mut SolutionState,
    simulation: &SimulationState,
    player: Option<PlayerSave>,
) -> SaveCurrentWorldResult {
    if puzzle_save_needs_confirm(save_state) {
        return SaveCurrentWorldResult::NeedsPuzzleConfirm;
    }
    if commit_save_current_world(
        world,
        inventory,
        save_state,
        solution_state,
        simulation,
        false,
        player,
    ) {
        SaveCurrentWorldResult::Queued
    } else {
        SaveCurrentWorldResult::Failed
    }
}

pub fn save_current_world_invalidate_solutions(
    world: &WorldBlocks,
    inventory: &InventoryItems,
    save_state: &mut SaveState,
    solution_state: &mut SolutionState,
    simulation: &SimulationState,
    player: Option<PlayerSave>,
) -> bool {
    commit_save_current_world(
        world,
        inventory,
        save_state,
        solution_state,
        simulation,
        true,
        player,
    )
}

fn commit_save_current_world(
    world: &WorldBlocks,
    inventory: &InventoryItems,
    save_state: &mut SaveState,
    solution_state: &mut SolutionState,
    simulation: &SimulationState,
    invalidate_solutions: bool,
    player: Option<PlayerSave>,
) -> bool {
    let started = std::time::Instant::now();
    let world = simulation.authoring_world(world);
    let kind = save_state.current_kind.unwrap_or(SaveKind::Puzzle);
    let mut slot = save_state.current.clone().unwrap_or_else(|| {
        let name = next_named_save(&top_level_world_names(&save_state.entries), "world");
        match kind {
            SaveKind::Free => SaveSlot::free(name),
            _ => SaveSlot::puzzle(name),
        }
    });
    let saved = match kind {
        SaveKind::Puzzle => {
            if invalidate_solutions {
                invalidate_solutions_for_puzzle(&slot.puzzle);
            }
            save_puzzle(world, &slot, &inventory.to_saved_hotbar(), player)
        }
        SaveKind::Free => save_free(world, &slot, &inventory.to_saved_hotbar(), player),
        SaveKind::Solution => {
            if slot.solution.is_none() {
                let Some(puzzle_id) = solution_state
                    .puzzle_id
                    .clone()
                    .or_else(|| Some(slot.puzzle.clone()))
                else {
                    return false;
                };
                slot = SaveSlot::solution(
                    &puzzle_id,
                    &next_named_save(
                        &solution_names_for_puzzle(&save_state.entries, &puzzle_id),
                        "solution",
                    ),
                );
            }
            let completed = solution_state
                .completed_run
                .as_ref()
                .is_some_and(|run| run.matches(simulation.epoch()));
            save_solution(
                world,
                &slot,
                &inventory.to_saved_hotbar(),
                player,
                completed,
            )
        }
    };
    if saved {
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        bevy::log::info!(
            "queued save `{}` ({kind:?}) in {ms:.1}ms",
            slot.storage_path()
        );
        save_state.current = Some(slot);
        save_state.current_kind = Some(kind);
        solution_state.save_queued();
        save_state.refresh();
    }
    saved
}

/// 切回编辑模式并重建场景
pub fn switch_to_edit_mode_and_rebuild(
    playing: &mut PlayingWorldParams,
    session: &mut SessionStateParams,
) {
    if session
        .save_state
        .current
        .as_ref()
        .is_some_and(|slot| crate::shared::levels::is_builtin(&slot.puzzle))
    {
        return;
    }
    if let Some(puzzle_snapshot) = &session.solution_state.puzzle_snapshot {
        *playing.world = puzzle_snapshot.clone();
        refresh_static_generated_markers(&mut playing.world);
    }
    *session.builder_mode = BuilderMode::Edit;
    session.inventory.return_to_edit();
    session.carried.clear();
    session.placement.selected = 0;
    session.save_state.current_kind = Some(SaveKind::Puzzle);
    if let Some(puzzle_id) = session.solution_state.puzzle_id.clone() {
        session.save_state.current = Some(SaveSlot::puzzle(puzzle_id));
    }
    session.solution_state.entry = WorldEntryMode::EditPuzzle;
    session.solution_state.puzzle_snapshot = None;
    session.solution_state.puzzle_id = None;
    session.ui_navigation.open_pause();
    playing.reset_simulation_state();
    playing.rebuild_scene();
}

/// 重置当前解法世界到谜题快照
pub fn reset_current_solution(playing: &mut PlayingWorldParams, session: &mut SessionStateParams) {
    let Some(puzzle_snapshot) = &session.solution_state.puzzle_snapshot else {
        return;
    };
    reset_solution_world(&mut playing.world, puzzle_snapshot);
    refresh_static_generated_markers(&mut playing.world);
    session.simulation.reset();
    playing.reset_simulation_state();
    playing.rebuild_scene();
}

/// 清空已加载世界并回到主菜单
pub fn exit_to_main_menu(
    playing: &mut PlayingWorldParams,
    session: &mut SessionStateParams,
    next_state: &mut NextState<GameMode>,
) {
    clear_loaded_world(playing, session);
    session.ui_navigation.reset_for_start_menu();
    next_state.set(GameMode::StartMenu);
}

/// 把解码后的存档灌入当前会话
pub fn load_world_into_session(
    playing: &mut PlayingWorldParams,
    session: &mut SessionStateParams,
    slot: &SaveSlot,
    entry: WorldEntryMode,
    loaded: LoadedSave,
    current_mode: GameMode,
    packs_changed: bool,
    next_state: &mut NextState<GameMode>,
) {
    if slot.is_read_only() {
        return;
    }
    // 进入世界即记录最近游玩时间；进入 Solution 时同时更新所属 Puzzle
    if !mark_save_played(slot) {
        bevy::log::warn!(
            "failed to update last play time for save `{}`",
            slot.storage_path()
        );
    }
    let lighting = loaded.lighting;
    *playing.world = loaded.world;

    session.simulation.reset();
    session.placement.selection.clear();
    session.placement.copied_machine = None;
    session.placement.edit_gesture = None;
    session.carried.clear();

    *session.builder_mode = match entry {
        WorldEntryMode::EditPuzzle => BuilderMode::Edit,
        WorldEntryMode::PlaySolution | WorldEntryMode::Free => BuilderMode::Play,
    };
    *session.inventory = if entry == WorldEntryMode::PlaySolution {
        InventoryItems::for_solution(
            loaded.factory_block_filter.as_ref(),
            loaded.hotbar.or(loaded.solution_hotbar),
        )
    } else {
        let mut inventory = InventoryItems::for_entry(entry, *session.builder_mode);
        if let Some(hotbar) = loaded.hotbar {
            inventory.apply_saved_hotbar(hotbar);
        }
        inventory
    };
    session.placement.selected = 0;

    session.save_state.current = Some(slot.clone());
    session.save_state.current_kind = Some(match entry {
        WorldEntryMode::EditPuzzle => SaveKind::Puzzle,
        WorldEntryMode::PlaySolution => SaveKind::Solution,
        WorldEntryMode::Free => SaveKind::Free,
    });
    session.save_state.select_puzzle(None);

    session.solution_state.entry = entry;
    session.solution_state.dirty = false;
    session.solution_state.save_checkpoint = Default::default();
    *session.free_inventory_tab = FreeInventoryTab::default();
    session.solution_state.puzzle_id = loaded.puzzle_id;
    session.solution_state.solution_spawn = loaded.solution_spawn;
    session.solution_state.solution_hotbar = loaded.solution_hotbar;
    session.solution_state.factory_block_filter = loaded.factory_block_filter;
    session.solution_state.puzzle_snapshot = match entry {
        WorldEntryMode::EditPuzzle | WorldEntryMode::Free => None,
        WorldEntryMode::PlaySolution => loaded.puzzle_snapshot,
    };
    session.pending_player.0 = loaded.player;

    playing.commands.insert_resource(lighting);

    refresh_static_generated_markers(&mut playing.world);
    playing.reset_simulation_state();

    if current_mode == GameMode::StartMenu || packs_changed {
        next_state.set(GameMode::Playing);
    } else {
        playing.rebuild_scene();
    }
}

/// 清空已加载世界与会话 sidecar（不切换 GameMode）
pub fn clear_loaded_world(playing: &mut PlayingWorldParams, session: &mut SessionStateParams) {
    session.simulation.reset();
    session.placement.selection.clear();
    session.placement.copied_machine = None;
    session.placement.edit_gesture = None;
    playing.world.clear();
    session.save_state.current = None;
    session.save_state.current_kind = None;
    session.save_state.select_puzzle(None);
    playing
        .commands
        .insert_resource(crate::shared::save::PuzzleLighting::default());
    session.solution_state.puzzle_snapshot = None;
    session.solution_state.puzzle_id = None;
    session.solution_state.solution_spawn = None;
    session.solution_state.solution_hotbar = None;
    session.solution_state.factory_block_filter = None;
    session.solution_state.dirty = false;
    session.solution_state.save_checkpoint = Default::default();
    session.solution_state.entry = WorldEntryMode::EditPuzzle;
    playing.reset_simulation_state();
    playing.rebuild_scene();
}
