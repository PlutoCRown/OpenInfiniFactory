use bevy::prelude::*;

use crate::game::cameras::{GameplayCamera, PlayingUiCamera, UiCamera};
use crate::game::edit_history::EditHistory;
use crate::game::state::{GameMode, WorldEntryMode};
use crate::game::ui::InventoryItems;
use crate::game::world::rendering::SceneFrameReady;
use crate::shared::save::{
    SaveSlot, create_free_from_default_template, create_puzzle_from_default_template,
    save_solution_as,
};
use crate::sim_bridge::{SimulationPresentationState, reset_simulation_presentation};

use super::block_packs::SessionBlockPacks;
use super::busy::{SessionBusy, SessionBusyCover};
use super::messages::{CreateNewFree, CreateNewPuzzle, CreateNewSolution, LoadWorld};
use super::world_access::{PlayingWorldParams, SessionStateParams};
use super::world_ops::load_world_into_session;

/// 等待遮罩绘制后切换资源包并解码存档。
#[derive(Resource, Default)]
pub struct PendingWorldLoad {
    request: Option<(SaveSlot, WorldEntryMode)>,
    /// 进 Playing 的 OnEnter 重建完成后再清 SessionBusy
    release_busy_after_playing: bool,
    /// 超时仅用于报告渲染失败，不作为正常放行条件。
    render_started: f64,
    /// 先等忙碌遮罩真正绘制一次，再在主线程应用解码后的世界。
    cover_frame: Option<SceneFrameReady>,
}

/// 先绘制遮罩，再应用读档请求；官方关卡从方案进入。
pub fn handle_load_world(
    mut requests: MessageReader<LoadWorld>,
    mut pending: ResMut<PendingWorldLoad>,
    mut edit_history: ResMut<EditHistory>,
    mut busy: ResMut<SessionBusy>,
    time: Res<Time<Real>>,
    cameras: Query<(Entity, &Camera), Or<(With<UiCamera>, With<PlayingUiCamera>)>>,
    mut commands: Commands,
) {
    for request in requests.read() {
        if request.slot.is_read_only() {
            warn!(
                "内建关卡只允许进入玩家方案：{}",
                request.slot.storage_path()
            );
            continue;
        }
        edit_history.clear();
        *busy = SessionBusy::Loading;
        pending.release_busy_after_playing = false;
        pending.render_started = time.elapsed_secs_f64();
        pending.cover_frame = None;
        for (entity, camera) in &cameras {
            if camera.is_active {
                let frame = SceneFrameReady::default();
                commands.entity(entity).insert(frame.clone());
                pending.cover_frame = Some(frame);
                break;
            }
        }
        pending.request = Some((request.slot.clone(), request.entry));
    }
}

pub(super) fn poll_pending_world_load(
    mut pending: ResMut<PendingWorldLoad>,
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    mut busy: ResMut<SessionBusy>,
    mut cover: ResMut<SessionBusyCover>,
    mut packs: SessionBlockPacks,
    mode: Res<State<GameMode>>,
    time: Res<Time<Real>>,
    cameras: Query<Entity, With<GameplayCamera>>,
    ui_cameras: Query<Entity, Or<(With<UiCamera>, With<PlayingUiCamera>)>>,
    mut next_state: ResMut<NextState<GameMode>>,
    mut presentation: ResMut<SimulationPresentationState>,
) {
    if pending
        .cover_frame
        .as_ref()
        .is_some_and(|frame| !frame.is_ready() && !frame.is_failed())
        && time.elapsed_secs_f64() - pending.render_started <= 30.0
    {
        return;
    }

    let Some((slot, entry)) = pending.request.take() else {
        return;
    };
    if pending
        .cover_frame
        .as_ref()
        .is_some_and(|frame| !frame.is_ready())
    {
        bevy::log::warn!("loading cover failed to render; continuing with decoded world");
    }
    pending.cover_frame = None;
    for camera in &ui_cameras {
        playing.commands.entity(camera).remove::<SceneFrameReady>();
    }
    let Some((loaded, packs_changed)) = packs.decode(&slot) else {
        bevy::log::warn!("Failed to decode save");
        *busy = SessionBusy::None;
        cover.clear();
        return;
    };

    load_world_into_session(
        &mut playing,
        &mut session,
        &slot,
        entry,
        loaded,
        *mode.get(),
        packs_changed,
        &mut next_state,
    );
    reset_simulation_presentation(&mut presentation);
    // 游玩中换档也使用独立回执，旧世界的 GPU 回调不能放行新世界。
    for camera in &cameras {
        playing
            .commands
            .entity(camera)
            .insert(SceneFrameReady::default());
    }
    pending.release_busy_after_playing = true;
    pending.render_started = time.elapsed_secs_f64();
}

/// 世界重建且 GPU 首帧完成后解除遮罩，渲染失败时记录原因。
pub fn release_session_busy_after_playing(
    mut pending: ResMut<PendingWorldLoad>,
    mut busy: ResMut<SessionBusy>,
    mut cover: ResMut<SessionBusyCover>,
    mode: Res<State<GameMode>>,
    frames: Query<&SceneFrameReady, With<GameplayCamera>>,
    time: Res<Time<Real>>,
) {
    if !pending.release_busy_after_playing || *mode.get() != GameMode::Playing {
        return;
    }
    let timed_out = time.elapsed_secs_f64() - pending.render_started > 30.0;
    let ready = frames.single().is_ok_and(|frame| frame.is_ready());
    let failed = frames.single().is_ok_and(|frame| frame.is_failed());
    if !ready && !failed && !timed_out {
        return;
    }
    if failed || timed_out {
        bevy::log::error!("scene first frame failed (GPU failure: {failed}, timeout: {timed_out})");
    }
    pending.release_busy_after_playing = false;
    if *busy == SessionBusy::Loading {
        *busy = SessionBusy::None;
    }
    cover.clear();
}

pub(super) fn handle_create_new_puzzle(
    mut requests: MessageReader<CreateNewPuzzle>,
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    mut edit_history: ResMut<EditHistory>,
    mode: Res<State<GameMode>>,
    mut next_state: ResMut<NextState<GameMode>>,
    mut presentation: ResMut<SimulationPresentationState>,
    mut packs: SessionBlockPacks,
) {
    for request in requests.read() {
        let Some(slot) = create_puzzle_from_default_template(&request.name) else {
            bevy::log::warn!("failed to create puzzle `{}` from template", request.name);
            continue;
        };
        // 马上进 Playing，不必 refresh 列表（会触发存档页无意义重建）
        edit_history.clear();
        let Some((loaded, packs_changed)) = packs.decode(&slot) else {
            continue;
        };
        load_world_into_session(
            &mut playing,
            &mut session,
            &slot,
            WorldEntryMode::EditPuzzle,
            loaded,
            *mode.get(),
            packs_changed,
            &mut next_state,
        );
        reset_simulation_presentation(&mut presentation);
    }
}

pub(super) fn handle_create_new_free(
    mut requests: MessageReader<CreateNewFree>,
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    mut edit_history: ResMut<EditHistory>,
    mode: Res<State<GameMode>>,
    mut next_state: ResMut<NextState<GameMode>>,
    mut presentation: ResMut<SimulationPresentationState>,
    mut packs: SessionBlockPacks,
) {
    for request in requests.read() {
        let Some(slot) = create_free_from_default_template(&request.name) else {
            bevy::log::warn!("failed to create free `{}` from template", request.name);
            continue;
        };
        edit_history.clear();
        let Some((loaded, packs_changed)) = packs.decode(&slot) else {
            continue;
        };
        load_world_into_session(
            &mut playing,
            &mut session,
            &slot,
            WorldEntryMode::Free,
            loaded,
            *mode.get(),
            packs_changed,
            &mut next_state,
        );
        reset_simulation_presentation(&mut presentation);
    }
}

/// 为指定谜题分配默认方案名，并直接进入游玩。
pub(super) fn handle_create_new_solution(
    mut requests: MessageReader<CreateNewSolution>,
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    mut edit_history: ResMut<EditHistory>,
    mode: Res<State<GameMode>>,
    language: Res<crate::shared::i18n::I18n>,
    mut next_state: ResMut<NextState<GameMode>>,
    mut presentation: ResMut<SimulationPresentationState>,
    mut packs: SessionBlockPacks,
) {
    if let Some(request) = requests.read().last() {
        let previous_scope = packs.scope();
        let puzzle_slot = SaveSlot::puzzle(&request.puzzle);
        let Some((loaded, puzzle_packs_changed)) = packs.decode(&puzzle_slot) else {
            return;
        };
        let inventory = InventoryItems::for_solution(
            loaded.factory_block_filter.as_ref(),
            loaded.solution_hotbar,
        );
        let name = session
            .save_state
            .default_solution_name(&request.puzzle, language.t("save.kind.solution"));
        let Some(solution_slot) = save_solution_as(
            &loaded.world,
            &request.puzzle,
            &name,
            &inventory.to_saved_hotbar(),
            None,
        ) else {
            packs.restore(previous_scope.as_deref());
            return;
        };
        // 马上进 Playing，不必 refresh 列表（会触发存档页无意义重建）
        edit_history.clear();
        let Some((loaded, packs_changed)) = packs.decode(&solution_slot) else {
            packs.restore(previous_scope.as_deref());
            return;
        };
        load_world_into_session(
            &mut playing,
            &mut session,
            &solution_slot,
            WorldEntryMode::PlaySolution,
            loaded,
            *mode.get(),
            puzzle_packs_changed || packs_changed,
            &mut next_state,
        );
        reset_simulation_presentation(&mut presentation);
    }
}
