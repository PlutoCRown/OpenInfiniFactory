use bevy::prelude::*;

use crate::game::edit_history::EditHistory;
use crate::game::player::controller::{FlyCamera, capture_player_save};

use super::busy::SessionBusy;
use super::messages::{BeginSolutionPlay, ResetSolution, SwitchToEditMode};
use super::world_access::{PlayingWorldParams, SessionStateParams};
use super::world_ops::{
    reset_current_solution, save_current_world, switch_to_edit_mode_and_rebuild,
};
use crate::game::state::{BuilderMode, WorldEntryMode};
use crate::game::world::grid::WorldBlocks;
use crate::shared::persistent_storage::{SaveCheckpoint, WriteStatus};
use crate::shared::save::{SaveKind, SaveSlot, next_named_save, solution_names_for_puzzle};

/// 将编辑中的谜题投影为新的方案游玩会话。
pub fn handle_begin_solution_play(
    mut requests: MessageReader<BeginSolutionPlay>,
    world: Res<WorldBlocks>,
    mut session: SessionStateParams,
) {
    for _ in requests.read() {
        if session.solution_state.entry != WorldEntryMode::EditPuzzle
            || *session.builder_mode != BuilderMode::Edit
        {
            continue;
        }
        session.simulation.reset();
        session.solution_state.puzzle_snapshot = Some(world.clone());
        session.solution_state.puzzle_id = session
            .save_state
            .current
            .as_ref()
            .map(|slot| slot.puzzle.clone());
        let puzzle_id = session
            .save_state
            .current
            .as_ref()
            .map(|slot| slot.puzzle.clone())
            .unwrap_or_else(|| "solution".to_string());
        let solution_name = next_named_save(
            &solution_names_for_puzzle(&session.save_state.entries, &puzzle_id),
            "solution",
        );
        session.save_state.current = Some(SaveSlot::solution(&puzzle_id, &solution_name));
        session.save_state.current_kind = Some(SaveKind::Solution);
        session.inventory.begin_play_from_edit(
            session.solution_state.factory_block_filter.as_ref(),
            session.solution_state.solution_hotbar,
        );
        session.pending_player.0 = session.solution_state.solution_spawn.clone();
        *session.builder_mode = BuilderMode::Play;
        session.carried.clear();
        session.placement.selected = 0;
        session.ui_navigation.close_pause();
    }
}

pub fn handle_reset_solution(
    mut requests: MessageReader<ResetSolution>,
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    mut edit_history: ResMut<EditHistory>,
) {
    for _ in requests.read() {
        edit_history.clear();
        reset_current_solution(&mut playing, &mut session);
        session.ui_navigation.open_pause();
    }
}

/// 将作者方案切回谜题编辑，官方关卡保持方案游玩模式。
pub fn handle_switch_to_edit_mode(
    mut requests: MessageReader<SwitchToEditMode>,
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    player: Query<(&FlyCamera, &Transform)>,
    mut edit_history: ResMut<EditHistory>,
    mut busy: ResMut<SessionBusy>,
    mut pending: Local<Option<(SaveSlot, SaveCheckpoint)>>,
) {
    let request = requests.read().last();
    if let Some((slot, checkpoint)) = pending.as_ref() {
        let status = checkpoint.status();
        if session.save_state.current.as_ref() == Some(slot) {
            if status == WriteStatus::Pending {
                return;
            }
            if status == WriteStatus::Committed {
                edit_history.clear();
                switch_to_edit_mode_and_rebuild(&mut playing, &mut session);
            }
        }
        *pending = None;
        *busy = SessionBusy::None;
        return;
    }
    let Some(request) = request else {
        return;
    };
    let Some(slot) = session.save_state.current.clone() else {
        return;
    };
    if crate::shared::levels::is_builtin(&slot.puzzle) {
        return;
    }
    if request.save_first {
        let player_save = player
            .single()
            .ok()
            .map(|(camera, transform)| capture_player_save(camera, transform));
        if matches!(
            save_current_world(
                &playing.world,
                &session.inventory,
                &mut session.save_state,
                &mut session.solution_state,
                &session.simulation,
                player_save,
            ),
            super::SaveCurrentWorldResult::Queued
        ) {
            *pending = Some((slot, session.solution_state.save_checkpoint));
            *busy = SessionBusy::Saving;
        }
        return;
    }
    edit_history.clear();
    switch_to_edit_mode_and_rebuild(&mut playing, &mut session);
}
