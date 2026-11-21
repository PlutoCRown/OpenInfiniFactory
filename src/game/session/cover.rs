use bevy::prelude::*;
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

/// 延后一帧再执行的退出请求（先画出「保存中」）
#[derive(Clone, Copy, Debug)]
pub struct DeferredMainMenuExit {
    pub save_first: bool,
    pub invalidate_solutions: bool,
    /// 剩余等待帧；收到请求时置 2，减到 0 后再真正存档/退出
    pub hold_frames: u8,
}

/// 退出主菜单的排队与封面截图等待
#[derive(Resource, Default)]
pub struct PendingMainMenuExit {
    /// 拆除游玩界面前记住要返回的列表和选中存档。
    pub save_list: Option<(SaveCollection, Option<SaveSlot>)>,
    /// 保存后退出时必须确认的存档序号。
    pub checkpoint: Option<PendingSnapshot>,
    pub deferred: Option<DeferredMainMenuExit>,
    /// 回主菜单的 OnExit 拆景完成后再清 SessionBusy
    pub release_busy_after_menu: bool,
}

/// 本次保存的世界和可选封面都确认写入后才可以退出。
pub struct PendingSnapshot {
    world: crate::shared::persistent_storage::SaveCheckpoint,
    #[cfg(not(target_arch = "wasm32"))]
    cover: Option<std::sync::Arc<std::sync::OnceLock<persistent_storage::SaveCheckpoint>>>,
}

impl PendingSnapshot {
    /// 记录已经排队的世界存档，未请求封面时只等待这次写入。
    pub fn new(world: crate::shared::persistent_storage::SaveCheckpoint) -> Self {
        Self {
            world,
            #[cfg(not(target_arch = "wasm32"))]
            cover: None,
        }
    }

    /// 截图编码在后台运行，封面入队后继续等待它自己的写入确认。
    pub fn status(&self) -> crate::shared::persistent_storage::WriteStatus {
        let status = self.world.status();
        #[cfg(not(target_arch = "wasm32"))]
        if status == persistent_storage::WriteStatus::Committed
            && let Some(cover) = &self.cover
        {
            return cover
                .get()
                .map_or(persistent_storage::WriteStatus::Pending, |checkpoint| {
                    checkpoint.status()
                });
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
                        let _ = completion.set(persistent_storage::SaveCheckpoint::current());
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
