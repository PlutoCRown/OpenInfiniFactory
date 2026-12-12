//! 负责加载、保存、方案切换以及关联资源包的生命周期。
use super::{
    BeginSolutionPlay, CreateNewFree, CreateNewPuzzle, CreateNewSolution, ExportAsPuzzle,
    LoadWorld, PlayingWorldParams, ResetSolution, SaveCurrentWorld, SaveWorldAsNewPuzzle,
    SessionBusy, SessionBusyCover, SessionStateParams, SolutionPolicy, SwitchToEditMode,
    navigation::{PendingMainMenuExit, PendingSnapshot, take_after_cover},
    world_ops::{WorldLoader, reset_current_solution, switch_to_edit_mode_and_rebuild},
};
#[cfg(not(target_arch = "wasm32"))]
use crate::game::cameras::GameplayViewImage;
use crate::game::cameras::{GameplayCamera, PlayingUiCamera, UiCamera};
use crate::game::edit_history::EditHistory;
use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::state::{BuilderMode, GameMode, WorldEntryMode};
use crate::game::ui::InventoryItems;
use crate::game::world::{
    grid::WorldBlocks,
    rendering::{SceneFrameReady, WindowOutput},
};
use crate::game::{
    material_blocks::{
        self, MaterialBlockRegistry, MaterialPackRegistries, PaintMaterialRegistry,
        StampMaterialRegistry,
    },
    scene_blocks::{self, SceneBlockRegistry},
};
use crate::shared::persistent_storage::{SaveCheckpoint, WriteStatus};
use crate::shared::save::{
    PlayerSave, SaveKind, create_free_from_default_template, create_puzzle_from_default_template,
    next_named_save, save_puzzle_as, save_solution_as, solution_names_for_puzzle,
};
use crate::shared::{
    asset_io,
    save::{LoadedSave, SaveSlot, decode_save_slot},
};
use bevy::{ecs::system::SystemParam, prelude::*};

/// 当前注册表正在使用的关卡附加资源。
#[derive(Resource, Default)]
pub(super) struct ActiveBlockPacks(Option<String>);

/// 读档阶段可以同时更换模拟目录和渲染资源注册表。
#[derive(SystemParam)]
pub(super) struct SessionBlockPacks<'w> {
    active: ResMut<'w, ActiveBlockPacks>,
    scenes: ResMut<'w, SceneBlockRegistry>,
    materials: ResMut<'w, MaterialBlockRegistry>,
    stamps: ResMut<'w, StampMaterialRegistry>,
    paints: ResMut<'w, PaintMaterialRegistry>,
}

impl SessionBlockPacks<'_> {
    /// 记录当前注册范围，供创建方案失败时恢复。
    pub fn scope(&self) -> Option<String> {
        self.active.0.clone()
    }

    /// 失败和退出时恢复可用的资源目录。
    pub fn restore(&mut self, puzzle: Option<&str>) {
        if let Err(error) = self.select(puzzle) {
            warn!("could not restore previous block packs: {error}");
        }
    }

    /// 切换注册范围，先准备所有资源，再同时安装新目录。
    fn select(&mut self, puzzle: Option<&str>) -> Result<bool, String> {
        if self.active.0.as_deref() == puzzle {
            return Ok(false);
        }
        let root = puzzle.map(asset_io::save_directory);
        let scenes = scene_blocks::prepare_scene_packs(root.as_deref())?;
        let materials = material_blocks::prepare_material_packs(root.as_deref())?;
        scenes.install(&mut self.scenes);
        materials.install(MaterialPackRegistries {
            materials: &mut self.materials,
            stamps: &mut self.stamps,
            paints: &mut self.paints,
        });
        self.active.0 = puzzle.map(str::to_owned);
        Ok(true)
    }

    /// 解析存档时使用所属 Puzzle（或独立 Free）的资源，失败则恢复原目录。
    pub fn decode(&mut self, slot: &SaveSlot) -> Option<(LoadedSave, bool)> {
        let root = asset_io::save_directory(&slot.puzzle).join("assets");
        let puzzle = asset_io::is_dir(&root).then_some(slot.puzzle.as_str());
        let previous = self.active.0.clone();
        let changed = match self.select(puzzle) {
            Ok(changed) => changed,
            Err(error) => {
                warn!("could not load block packs for {}: {error}", slot.puzzle);
                return None;
            }
        };
        if let Some(loaded) = decode_save_slot(slot) {
            return Some((loaded, changed));
        }
        if changed {
            self.restore(previous.as_deref());
        }
        None
    }
}

/// 回到首页时使橱窗和后续关卡只使用全局资源。
pub(super) fn reset_block_packs(mut packs: SessionBlockPacks) {
    packs.restore(None);
}

/// 加载阶段只保留当前需要等待的回执，遮罩和场景分别计时。
#[derive(Resource, Default)]
pub(super) enum PendingWorldLoad {
    #[default]
    Idle,
    Cover {
        request: LoadWorld,
        frame: Option<SceneFrameReady>,
        started: f64,
    },
    Scene {
        started: f64,
    },
}

/// GPU 超时仅用于报告失败，正常放行依赖对应相机的完成回执。
const FRAME_TIMEOUT_SECONDS: f64 = 30.0;

/// 先绘制遮罩，再应用读档请求；官方关卡从方案进入。
pub(super) fn handle_load_world(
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
        let frame = cameras
            .iter()
            .find(|(_, camera)| camera.is_active)
            .map(|(entity, _)| {
                let frame = SceneFrameReady::default();
                commands.entity(entity).insert(frame.clone());
                frame
            });
        *pending = PendingWorldLoad::Cover {
            request: request.clone(),
            frame,
            started: time.elapsed_secs_f64(),
        };
    }
}

/// 等遮罩绘制完成后解码并切换世界。
pub(super) fn poll_pending_world_load(
    mut pending: ResMut<PendingWorldLoad>,
    mut loader: WorldLoader,
    output: Option<Res<WindowOutput>>,
    mut busy: ResMut<SessionBusy>,
    mut cover: ResMut<SessionBusyCover>,
    time: Res<Time<Real>>,
    cameras: Query<Entity, With<GameplayCamera>>,
    ui_cameras: Query<Entity, Or<(With<UiCamera>, With<PlayingUiCamera>)>>,
) {
    let PendingWorldLoad::Cover {
        request,
        frame,
        started,
    } = &*pending
    else {
        return;
    };
    let now = time.elapsed_secs_f64();
    if let Some(frame) = frame
        && !frame.is_ready()
    {
        if frame.is_failed() || now - started > FRAME_TIMEOUT_SECONDS {
            warn!("loading cover failed to render; continuing with decoded world");
        } else if now - started < 1.0 || output.is_some_and(|window| window.available()) {
            // 给新窗口留出初始化时间。持续没有输出时跳过遮罩，世界仍需独立的 GPU 回执。
            return;
        }
    }
    for camera in &ui_cameras {
        loader
            .playing
            .commands
            .entity(camera)
            .remove::<SceneFrameReady>();
    }
    if !loader.load(&request.slot, request.entry, false) {
        warn!("Failed to decode save");
        *pending = PendingWorldLoad::Idle;
        *busy = SessionBusy::None;
        cover.clear();
        return;
    }
    // 游玩中换档也使用独立回执，旧世界的 GPU 回调不能放行新世界。
    for camera in &cameras {
        loader
            .playing
            .commands
            .entity(camera)
            .insert(SceneFrameReady::default());
    }
    *pending = PendingWorldLoad::Scene { started: now };
}

/// 世界重建且 GPU 首帧完成后解除遮罩，渲染失败时记录原因。
pub(super) fn release_session_busy_after_playing(
    mut pending: ResMut<PendingWorldLoad>,
    mut busy: ResMut<SessionBusy>,
    mut cover: ResMut<SessionBusyCover>,
    mode: Res<State<GameMode>>,
    frames: Query<&SceneFrameReady, With<GameplayCamera>>,
    time: Res<Time<Real>>,
) {
    let PendingWorldLoad::Scene { started } = &*pending else {
        return;
    };
    if *mode.get() != GameMode::Playing {
        return;
    }
    let timed_out = time.elapsed_secs_f64() - started > FRAME_TIMEOUT_SECONDS;
    let frame = frames.single().ok();
    let ready = frame.is_some_and(SceneFrameReady::is_ready);
    let failed = frame.is_some_and(SceneFrameReady::is_failed);
    if !ready && !failed && !timed_out {
        return;
    }
    if !ready && (failed || timed_out) {
        bevy::log::error!("scene first frame failed (GPU failure: {failed}, timeout: {timed_out})");
    }
    *pending = PendingWorldLoad::Idle;
    if *busy == SessionBusy::Loading {
        *busy = SessionBusy::None;
    }
    cover.clear();
}

/// 按谜题、自由世界、方案的优先级创建存档并立即进入。
pub(super) fn handle_create_world(
    mut puzzles: MessageReader<CreateNewPuzzle>,
    mut free: MessageReader<CreateNewFree>,
    mut solutions: MessageReader<CreateNewSolution>,
    mut loader: WorldLoader,
    mut edit_history: ResMut<EditHistory>,
    language: Res<crate::shared::i18n::I18n>,
) {
    use WorldEntryMode::*;
    let requests = puzzles
        .read()
        .map(|r| (EditPuzzle, &r.name))
        .chain(free.read().map(|r| (Free, &r.name)))
        .chain(solutions.read().last().map(|r| (PlaySolution, &r.puzzle)));
    for (entry, name) in requests {
        let previous = loader.packs.scope();
        let mut changed = false;
        let slot = match entry {
            EditPuzzle => create_puzzle_from_default_template(name),
            Free => create_free_from_default_template(name),
            PlaySolution => {
                let Some((loaded, switched)) = loader.packs.decode(&SaveSlot::puzzle(name)) else {
                    continue;
                };
                changed = switched;
                let inventory = InventoryItems::for_solution(
                    loaded.factory_block_filter.as_ref(),
                    loaded.solution_hotbar,
                );
                let solution = loader
                    .session
                    .save_state
                    .default_solution_name(name, language.t("save.kind.solution"));
                save_solution_as(&loaded.world, name, &solution, &inventory.hotbar, None)
            }
        };
        if let Some(slot) = slot {
            edit_history.clear();
            if loader.load(&slot, entry, changed) {
                continue;
            }
        } else {
            warn!("failed to create world from {name}");
        }
        if changed {
            loader.packs.restore(previous.as_deref());
        }
    }
}

/// 从游玩相机读取当前玩家位置与视角。
#[derive(SystemParam)]
pub(super) struct SavePlayer<'w, 's> {
    camera: Query<'w, 's, (&'static FlyCamera, &'static Transform)>,
    #[cfg(not(target_arch = "wasm32"))]
    image: Option<Res<'w, GameplayViewImage>>,
    #[cfg(not(target_arch = "wasm32"))]
    commands: Commands<'w, 's>,
}

impl SavePlayer<'_, '_> {
    /// 没有唯一玩家时省略视角快照。
    pub(super) fn capture(&self) -> Option<PlayerSave> {
        self.camera
            .single()
            .ok()
            .map(|(camera, transform)| capture_player_save(camera, transform))
    }

    /// 在用户显式保存和保存退出时将快照、封面绑定到同一槽位。
    pub(super) fn save(
        &mut self,
        session: &mut SessionStateParams,
        world: &WorldBlocks,
        policy: SolutionPolicy,
    ) -> Option<PendingSnapshot> {
        if !session.queue_save(world, policy, self.capture()) {
            return None;
        }
        let snapshot = PendingSnapshot::new(session.solution_state.save_checkpoint);
        #[cfg(not(target_arch = "wasm32"))]
        let snapshot = snapshot.with_cover(
            &mut self.commands,
            session.save_state.current.as_ref(),
            self.image.as_deref(),
        );
        Some(snapshot)
    }
}

/// 显式保存请求需要先绘制遮罩，再等待写入确认。
#[derive(Resource, Default)]
pub(super) struct PendingSave {
    queued: Option<(u8, SolutionPolicy)>,
    checkpoint: Option<PendingSnapshot>,
}

/// 同帧多个请求只执行最后一次选择。
pub(super) fn process_pending_save(
    mut requests: MessageReader<SaveCurrentWorld>,
    mut pending: ResMut<PendingSave>,
    mut busy: ResMut<SessionBusy>,
    world: Res<WorldBlocks>,
    mut player: SavePlayer,
    mut session: SessionStateParams,
) {
    if let Some(policy) = requests.read().map(|r| r.0).last() {
        *busy = SessionBusy::Saving;
        pending.queued = Some((2, policy));
    }
    if let Some(checkpoint) = &pending.checkpoint {
        if checkpoint.status() == WriteStatus::Pending {
            return;
        }
        pending.checkpoint = None;
        *busy = SessionBusy::None;
    }
    let Some(policy) = take_after_cover(&mut pending.queued) else {
        return;
    };
    pending.checkpoint = player.save(&mut session, &world, policy);
    if pending.checkpoint.is_none() {
        *busy = SessionBusy::None;
    }
}

/// 另存会切换当前谜题，导出只写入副本并刷新列表。
pub(super) fn handle_save_as(
    mut saves: MessageReader<SaveWorldAsNewPuzzle>,
    mut exports: MessageReader<ExportAsPuzzle>,
    mut pending_exit: ResMut<PendingMainMenuExit>,
    mut busy: ResMut<SessionBusy>,
    world: Res<WorldBlocks>,
    player: SavePlayer,
    mut session: SessionStateParams,
) {
    for (name, destination) in saves
        .read()
        .map(|r| (&r.name, Some(r.return_to_list)))
        .chain(exports.read().map(|r| (&r.name, None)))
    {
        let solution = &session.solution_state;
        let Some(slot) = save_puzzle_as(
            session.simulation.authoring_world(&world),
            name,
            &session.inventory.hotbar,
            player.capture(),
            destination.and(solution.solution_hotbar),
            destination.and(solution.factory_block_filter.as_ref()),
        ) else {
            continue;
        };
        if destination.is_some() {
            session.save_state.current = Some(slot);
            session.save_state.current_kind = Some(SaveKind::Puzzle);
            session.solution_state.save_queued(session.inventory.hotbar);
            session.solution_state.puzzle_id = None;
            session.solution_state.puzzle_snapshot = None;
        }
        session.save_state.refresh();
        if destination == Some(true) {
            pending_exit.save_list = Some((
                session.save_state.current_collection(),
                session.save_state.current.clone(),
            ));
            pending_exit.checkpoint =
                Some(PendingSnapshot::new(session.solution_state.save_checkpoint));
            *busy = SessionBusy::Saving;
        }
    }
}
/// 将编辑中的谜题投影为新的方案游玩会话。
pub(super) fn handle_begin_solution_play(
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
            .solution_state
            .puzzle_id
            .as_deref()
            .unwrap_or("solution");
        let solution_name = next_named_save(
            &solution_names_for_puzzle(&session.save_state.entries, puzzle_id),
            "solution",
        );
        session.save_state.current = Some(SaveSlot::solution(puzzle_id, &solution_name));
        session.save_state.current_kind = Some(SaveKind::Solution);
        session.inventory.begin_play_from_edit(
            session.solution_state.factory_block_filter.as_ref(),
            session.solution_state.solution_hotbar,
        );
        let solution = &mut session.solution_state;
        solution.paused_puzzle = Some(crate::game::state::PuzzleSaveProgress {
            dirty: solution.dirty,
            saved_hotbar: solution.saved_hotbar,
            checkpoint: solution.save_checkpoint,
        });
        solution.dirty = false;
        solution.saved_hotbar = session.inventory.hotbar;
        solution.hotbar_dirty = false;
        solution.save_checkpoint = default();
        session.pending_player.0 = solution.solution_spawn.clone();
        *session.builder_mode = BuilderMode::Play;
        session.carried.clear();
        session.placement.selected = 0;
        session.ui_navigation.close_pause();
    }
}

/// 重置方案并清空旧世界的撤销记录。
pub(super) fn handle_reset_solution(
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
pub(super) fn handle_switch_to_edit_mode(
    mut requests: MessageReader<SwitchToEditMode>,
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    player: SavePlayer,
    mut edit_history: ResMut<EditHistory>,
    mut busy: ResMut<SessionBusy>,
    mut pending: Local<Option<(SaveSlot, SaveCheckpoint)>>,
) {
    let request = requests.read().last();
    if let Some((slot, checkpoint)) = pending.as_ref() {
        if session.save_state.current.as_ref() == Some(slot) {
            let status = checkpoint.status();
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
    let Some((request, slot)) = request.zip(session.save_state.current.clone()) else {
        return;
    };
    if crate::shared::levels::is_builtin(&slot.puzzle) {
        return;
    }
    if request.save_first {
        if session.queue_save(
            &playing.world,
            SolutionPolicy::RequireConfirmation,
            player.capture(),
        ) {
            *pending = Some((slot, session.solution_state.save_checkpoint));
            *busy = SessionBusy::Saving;
        }
        return;
    }
    edit_history.clear();
    switch_to_edit_mode_and_rebuild(&mut playing, &mut session);
}
