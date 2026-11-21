use bevy::prelude::*;

use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::state::{SimulationState, SolutionState};
use crate::game::ui::InventoryItems;
use crate::game::world::grid::WorldBlocks;
use crate::shared::save::{SaveKind, SaveState, save_puzzle_as};

use super::busy::SessionBusy;
#[cfg(not(target_arch = "wasm32"))]
use super::cover::begin_cover_capture;
use super::cover::should_capture_cover;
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
    /// 局内保存：已写档，等封面截图回调后再清 SessionBusy
    pub waiting_cover: bool,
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
        pending.waiting_cover = false;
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
        pending.waiting_cover = false;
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
    mut commands: Commands,
    #[cfg(not(target_arch = "wasm32"))] view_image: Option<Res<GameplayViewImage>>,
) {
    if pending.waiting_cover || !pending.active {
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
            crate::game::session::SaveCurrentWorldResult::Saved
        )
    };
    if saved && should_capture_cover(save_state.current.as_ref()) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(view_image) = view_image.as_ref() {
            begin_cover_capture(
                &mut commands,
                save_state.current.as_ref().unwrap(),
                view_image,
            );
            pending.waiting_cover = true;
            return;
        }
    }
    *busy = SessionBusy::None;
}

#[cfg(not(target_arch = "wasm32"))]
/// 局内保存的封面截到后关掉「保存中」
pub fn on_save_cover_captured(
    _: On<bevy::render::view::screenshot::ScreenshotCaptured>,
    mut pending: ResMut<PendingSave>,
    mut busy: ResMut<SessionBusy>,
) {
    if !pending.waiting_cover {
        return;
    }
    pending.waiting_cover = false;
    if *busy == SessionBusy::Saving {
        *busy = SessionBusy::None;
    }
}

pub fn handle_save_world_as_new_puzzle(
    mut requests: MessageReader<SaveWorldAsNewPuzzle>,
    mut commands: Commands,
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
            solution_state.dirty = false;
            solution_state.puzzle_id = None;
            solution_state.puzzle_snapshot = None;
            save_state.refresh();
            if request.return_to_levels {
                commands.queue(|world: &mut World| {
                    super::exit_to_level_list_in_world(world, false, false)
                });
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
