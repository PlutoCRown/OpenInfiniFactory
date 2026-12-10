use bevy::prelude::*;

use super::lifecycle::SavePlayer;
use super::{
    ExitToMenu, PlayingWorldParams, SessionBusy, SessionStateParams, world_ops::exit_to_main_menu,
};
use crate::game::edit_history::EditHistory;
use crate::game::state::{GameMode, SolutionState, WorldEntryMode};
use crate::game::ui::core::{StartMenuPage, UiNavigation};
use crate::shared::persistent_storage::{SaveCheckpoint, WriteStatus};
use crate::shared::save::SaveState;

#[cfg(not(target_arch = "wasm32"))]
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
#[cfg(not(target_arch = "wasm32"))]
use bevy::tasks::IoTaskPool;

#[cfg(not(target_arch = "wasm32"))]
use crate::game::cameras::GameplayViewImage;
#[cfg(not(target_arch = "wasm32"))]
use crate::shared::persistent_storage;
use crate::shared::save::{SaveCollection, SaveSlot};
#[cfg(not(target_arch = "wasm32"))]
use crate::shared::save_format::COVER_FILE;

/// 显式保存和保存后退出共用倒计时，遮罩绘制前不取走请求。
pub(super) fn take_after_cover<T>(pending: &mut Option<(u8, T)>) -> Option<T> {
    let (frames, _) = pending.as_mut()?;
    if *frames > 0 {
        *frames -= 1;
        return None;
    }
    pending.take().map(|(_, request)| request)
}

/// 退出主菜单的排队与封面截图等待
#[derive(Resource, Default)]
pub struct PendingMainMenuExit {
    /// 拆除游玩界面前记住要返回的列表和选中存档。
    pub save_list: Option<(SaveCollection, Option<SaveSlot>)>,
    /// 保存后退出时必须确认的存档序号。
    pub checkpoint: Option<PendingSnapshot>,
    deferred: Option<(u8, ExitToMenu)>,
    /// 回主菜单的 OnExit 拆景完成后再清 SessionBusy
    pub release_busy_after_menu: bool,
}

/// 本次保存的世界和可选封面都确认写入后才可以退出。
pub struct PendingSnapshot {
    world: SaveCheckpoint,
    #[cfg(not(target_arch = "wasm32"))]
    cover: Option<std::sync::Arc<std::sync::OnceLock<SaveCheckpoint>>>,
}

impl PendingSnapshot {
    /// 记录已经排队的世界存档，未请求封面时只等待这次写入。
    pub fn new(world: SaveCheckpoint) -> Self {
        Self {
            world,
            #[cfg(not(target_arch = "wasm32"))]
            cover: None,
        }
    }

    /// 截图编码在后台运行，封面入队后继续等待它自己的写入确认。
    pub fn status(&self) -> WriteStatus {
        let status = self.world.status();
        #[cfg(not(target_arch = "wasm32"))]
        if status == WriteStatus::Committed
            && let Some(cover) = &self.cover
        {
            return cover
                .get()
                .copied()
                .map_or(WriteStatus::Pending, SaveCheckpoint::status);
        }
        status
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl PendingSnapshot {
    /// 有游玩视图和存档槽时，给本次世界保存附上同一帧的封面。
    pub fn with_cover(
        mut self,
        commands: &mut Commands,
        slot: Option<&SaveSlot>,
        image: Option<&GameplayViewImage>,
    ) -> Self {
        let (Some(slot), Some(image)) = (slot, image) else {
            return self;
        };
        let completion = std::sync::Arc::new(std::sync::OnceLock::new());
        self.cover = Some(completion.clone());
        let path = slot.storage_path();
        commands.spawn(Screenshot::image(image.0.clone())).observe(
            move |event: On<ScreenshotCaptured>| {
                let (image, path, completion) =
                    (event.image.clone(), path.clone(), completion.clone());
                IoTaskPool::get()
                    .spawn(async move {
                        queue_cover(&path, image);
                        let _ = completion.set(SaveCheckpoint::current());
                    })
                    .detach();
            },
        );
        self
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// 将截取的游玩画面编码为 RGB PNG 并加入所属存档的队列。
fn queue_cover(path: &str, image: Image) {
    let Ok(image) = image.try_into_dynamic() else {
        bevy::log::warn!("cover capture: failed to convert image");
        return;
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    if let Err(error) = image
        .to_rgb8()
        .write_to(&mut bytes, image::ImageFormat::Png)
    {
        bevy::log::warn!("cover capture: png encode failed: {error}");
        return;
    }
    if !persistent_storage::write_save_bytes(path, COVER_FILE, &bytes.into_inner()) {
        bevy::log::warn!("cover capture: vault write failed for `{path}`");
    }
}

/// 收到退出请求：不保存则立刻回菜单；要保存则先亮「保存中」再写档
pub fn handle_exit_to_main_menu(
    mut requests: MessageReader<ExitToMenu>,
    saves: Res<SaveState>,
    mut busy: ResMut<SessionBusy>,
    mut pending_exit: ResMut<PendingMainMenuExit>,
) {
    for request in requests.read() {
        pending_exit.save_list = request
            .open_save_list
            .then(|| (saves.current_collection(), saves.current.clone()));
        if request.save_first {
            *busy = SessionBusy::Saving;
        }
        let frames = if request.save_first { 2 } else { 0 };
        pending_exit.deferred = Some((frames, *request));
    }
}

/// 消耗延后的退出：可选存档/封面截图，再回主菜单
pub fn process_deferred_main_menu_exit(
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    mut player: SavePlayer,
    mut next_state: ResMut<NextState<GameMode>>,
    mut pending_exit: ResMut<PendingMainMenuExit>,
    mut edit_history: ResMut<EditHistory>,
    mut busy: ResMut<SessionBusy>,
) {
    if let Some(checkpoint) = &pending_exit.checkpoint {
        match checkpoint.status() {
            WriteStatus::Pending => return,
            WriteStatus::Failed => {
                pending_exit.checkpoint = None;
                pending_exit.save_list = None;
                *busy = SessionBusy::None;
                return;
            }
            WriteStatus::Committed => {
                pending_exit.checkpoint = None;
                pending_exit.release_busy_after_menu = true;
            }
        }
    } else {
        let Some(request) = take_after_cover(&mut pending_exit.deferred) else {
            return;
        };
        if request.save_first {
            pending_exit.checkpoint =
                player.save(&mut session, &playing.world, request.invalidate_solutions);
            if pending_exit.checkpoint.is_none() {
                pending_exit.save_list = None;
                *busy = SessionBusy::None;
            }
            return;
        }
        *busy = SessionBusy::None;
    }
    edit_history.clear();
    exit_to_main_menu(&mut playing, &mut session, &mut next_state);
}

/// 拆景后回到刚离开的存档或关卡列表，并在存档仍存在时恢复选中项。
pub(super) fn open_requested_save_list(
    mut pending: ResMut<PendingMainMenuExit>,
    mut saves: ResMut<SaveState>,
    mut navigation: ResMut<UiNavigation>,
    mut solution: ResMut<SolutionState>,
) {
    let Some((collection, slot)) = pending.save_list.take() else {
        return;
    };
    if let Some(slot) = slot {
        saves.collection = collection;
        saves.select_puzzle(Some(slot.puzzle));
        saves.select_solution(slot.solution);
        saves.refresh();
    } else {
        saves.set_collection(collection);
    }
    solution.save_list_entry = WorldEntryMode::PlaySolution;
    navigation.show_start_menu(StartMenuPage::SaveList);
}

/// OnExit(Playing) 完成并回到主菜单后再关掉「保存中」
pub fn release_session_busy_after_menu(
    mut pending_exit: ResMut<PendingMainMenuExit>,
    mut busy: ResMut<SessionBusy>,
    mode: Res<State<GameMode>>,
) {
    if !pending_exit.release_busy_after_menu || *mode.get() != GameMode::StartMenu {
        return;
    }
    pending_exit.release_busy_after_menu = false;
    if *busy == SessionBusy::Saving {
        *busy = SessionBusy::None;
    }
}
