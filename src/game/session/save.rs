use bevy::prelude::*;

use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::state::{SimulationState, SolutionState};
use crate::game::ui::InventoryItems;
use crate::game::world::grid::WorldBlocks;
use crate::shared::save::{SaveKind, SaveState, save_puzzle_as};

use super::busy::SessionBusy;
use super::cover::PendingSnapshot;
use super::messages::{
    ExportAsPuzzle, SaveCurrentWorld, SaveCurrentWorldInvalidateSolutions, SaveWorldAsNewPuzzle,
};
use super::world_ops::{save_current_world, save_current_world_invalidate_solutions};

#[cfg(not(target_arch = "wasm32"))]
use crate::game::cameras::GameplayViewImage;

/// 排队中的显式保存（先亮「保存中」，再写盘；封面截完后再关遮罩）
#[derive(Resource, Default)]
pub struct PendingSave {
    pub hold_frames: u8,
    pub invalidate_solutions: bool,
    pub active: bool,
    /// 正在等待后端确认的世界快照。
    pub checkpoint: Option<PendingSnapshot>,
}

pub fn handle_save_current_world(
    mut requests: MessageReader<SaveCurrentWorld>,
    mut busy: ResMut<SessionBusy>,
    mut pending: ResMut<PendingSave>,
) {
    for _ in requests.read() {
        *busy = SessionBusy::Saving;
        pending.active = true;
        pending.invalidate_solutions = false;
        pending.hold_frames = 2;
    }
}

pub fn handle_save_current_world_invalidate_solutions(
    mut requests: MessageReader<SaveCurrentWorldInvalidateSolutions>,
    mut busy: ResMut<SessionBusy>,
    mut pending: ResMut<PendingSave>,
) {
    for _ in requests.read() {
        *busy = SessionBusy::Saving;
        pending.active = true;
        pending.invalidate_solutions = true;
        pending.hold_frames = 2;
    }
}

/// 真正执行排队中的保存；若要更新封面则保持「保存中」直到截图完成
pub fn process_pending_save(
    mut pending: ResMut<PendingSave>,
    mut busy: ResMut<SessionBusy>,
    world: Res<WorldBlocks>,
    inventory: Res<InventoryItems>,
    player: Query<(&FlyCamera, &Transform)>,
    mut save_state: ResMut<SaveState>,
    mut solution_state: ResMut<SolutionState>,
    simulation: Res<SimulationState>,
    #[cfg(not(target_arch = "wasm32"))] mut commands: Commands,
    #[cfg(not(target_arch = "wasm32"))] view_image: Option<Res<GameplayViewImage>>,
) {
    if let Some(checkpoint) = &pending.checkpoint {
        use crate::shared::persistent_storage::WriteStatus;
        match checkpoint.status() {
            WriteStatus::Pending => return,
            WriteStatus::Failed | WriteStatus::Committed => {
                pending.checkpoint = None;
                *busy = SessionBusy::None;
            }
        }
    }
    if !pending.active {
        return;
    }
    if pending.hold_frames > 0 {
        pending.hold_frames -= 1;
        return;
    }
    pending.active = false;
    let invalidate = pending.invalidate_solutions;
    let player_save = player
        .single()
        .ok()
        .map(|(camera, transform)| capture_player_save(camera, transform));
    let saved = if invalidate {
        save_current_world_invalidate_solutions(
            &world,
            &inventory,
            &mut save_state,
            &mut solution_state,
            &simulation,
            player_save,
        )
    } else {
        matches!(
            save_current_world(
                &world,
                &inventory,
                &mut save_state,
                &mut solution_state,
                &simulation,
                player_save,
            ),
            crate::game::session::SaveCurrentWorldResult::Queued
        )
    };
    if !saved {
        *busy = SessionBusy::None;
        return;
    }
    let snapshot = PendingSnapshot::new(solution_state.save_checkpoint);
    #[cfg(not(target_arch = "wasm32"))]
    let snapshot = snapshot.with_cover(
        &mut commands,
        save_state.current.as_ref(),
        view_image.as_deref(),
    );
    pending.checkpoint = Some(snapshot);
}

pub fn handle_save_world_as_new_puzzle(
    mut requests: MessageReader<SaveWorldAsNewPuzzle>,
    mut pending_exit: ResMut<super::cover::PendingMainMenuExit>,
    mut busy: ResMut<SessionBusy>,
    world: Res<WorldBlocks>,
    inventory: Res<InventoryItems>,
    player: Query<(&FlyCamera, &Transform)>,
    mut save_state: ResMut<SaveState>,
    mut solution_state: ResMut<SolutionState>,
    simulation: Res<SimulationState>,
) {
    for request in requests.read() {
        let player_save = player
            .single()
            .ok()
            .map(|(camera, transform)| capture_player_save(camera, transform));
        let snapshot = simulation.authoring_world(&world);
        if let Some(slot) = save_puzzle_as(
            snapshot,
            &request.name,
            &inventory.to_saved_hotbar(),
            player_save,
            solution_state.solution_hotbar,
            solution_state.factory_block_filter.as_ref(),
        ) {
            save_state.current = Some(slot);
            save_state.current_kind = Some(SaveKind::Puzzle);
            solution_state.save_queued();
            solution_state.puzzle_id = None;
            solution_state.puzzle_snapshot = None;
            save_state.refresh();
            if request.return_to_list {
                pending_exit.save_list =
                    Some((save_state.current_collection(), save_state.current.clone()));
                pending_exit.checkpoint =
                    Some(PendingSnapshot::new(solution_state.save_checkpoint));
                *busy = SessionBusy::Saving;
            }
        }
    }
}

/// Free：导出场景+系统为新谜题，保持当前 Free 会话不变
pub fn handle_export_as_puzzle(
    mut requests: MessageReader<ExportAsPuzzle>,
    world: Res<WorldBlocks>,
    inventory: Res<InventoryItems>,
    player: Query<(&FlyCamera, &Transform)>,
    mut save_state: ResMut<SaveState>,
    simulation: Res<SimulationState>,
) {
    for request in requests.read() {
        let player_save = player
            .single()
            .ok()
            .map(|(camera, transform)| capture_player_save(camera, transform));
        let snapshot = simulation.authoring_world(&world);
        if save_puzzle_as(
            snapshot,
            &request.name,
            &inventory.to_saved_hotbar(),
            player_save,
            None,
            None,
        )
        .is_some()
        {
            save_state.refresh();
        }
    }
}
