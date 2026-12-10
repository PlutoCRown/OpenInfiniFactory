use bevy::prelude::*;
use std::sync::{Arc, Mutex, mpsc::Receiver};

use crate::game::blocks::BlockKind;
use crate::game::ui::components::decode_ui_png;
use crate::game::ui::types::{InventoryItem, InventoryItems};
use crate::shared::save::{SaveSettingsData, SaveSlot, SkyPreset};

/// 场景设置的三个独立分页。
#[derive(Component, Clone, Copy, Default, Debug, Eq, PartialEq)]
pub enum ScenePage {
    #[default]
    Environment,
    Spawn,
    Loadout,
}

/// 存档设置表单的局部操作，只有 Save 会提交草稿。
#[derive(Component, Message, Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveSettingsAction {
    ShowPage(ScenePage),
    ApplySkyPreset(SkyPreset),
    SetSkyBackground(Option<SkyPreset>),
    CaptureLightDirection,
    CaptureSolutionSpawn,
    TogglePaletteEdit,
    ToggleFactoryFilterMode,
    SelectHotbarSlot(usize),
    AssignHotbarItem(Option<InventoryItem>),
    ResetHotbar,
    UploadSkybox,
    ClearSkybox,
    Save,
}

impl SaveSettingsAction {
    /// 调色板里的工厂方块在编辑过滤器时兼作禁用开关。
    pub(super) fn factory_block(self) -> Option<BlockKind> {
        match self {
            Self::AssignHotbarItem(Some(InventoryItem::Block(kind))) if kind.is_factory() => {
                Some(kind)
            }
            _ => None,
        }
    }

    /// 保持禁用外观和文件选择期间允许执行的操作一致。
    pub(super) fn blocked_by_picker(self) -> bool {
        matches!(
            self,
            Self::Save
                | Self::UploadSkybox
                | Self::ClearSkybox
                | Self::ApplySkyPreset(_)
                | Self::SetSkyBackground(_)
        )
    }
}

/// 文件选择器异步返回选中文件、取消或错误，不持有存档写入权限。
pub type SkyboxSelection = Result<Option<Vec<u8>>, String>;

/// 当前面板独有的草稿，重新打开时丢弃未保存修改和旧文件选择结果。
#[derive(Resource, Default)]
pub struct SaveSettingsUiState {
    pub slot: Option<SaveSlot>,
    pub data: SaveSettingsData,
    pub(super) skybox: Option<SkyboxPreview>,
    pub skybox_dirty: bool,
    pub edit_mode: bool,
    pub page: ScenePage,
    /// 暂存目录拾取和禁用标记编辑状态。
    pub held: Option<InventoryItem>,
    pub editing_filter: bool,
    pub selected_hotbar_slot: usize,
    pub file_picker: Option<Mutex<Receiver<SkyboxSelection>>>,
    /// 草稿提交后正在等待落盘的版本。
    pub checkpoint: Option<crate::shared::persistent_storage::SaveCheckpoint>,
    pub status: String,
    pub status_error: bool,
}

impl SaveSettingsUiState {
    /// 背包预览和保存操作使用相同的过滤规则。
    pub(super) fn inventory(&self) -> InventoryItems {
        InventoryItems::for_solution(
            Some(&self.data.factory_block_filter),
            self.data.solution_hotbar,
        )
    }

    /// 将手持内容写到当前槽，空手时清空当前槽。
    pub(super) fn assign_slot(&mut self) {
        let mut bar = self.inventory().hotbar;
        bar[self.selected_hotbar_slot] = self.held.take();
        self.data.solution_hotbar = Some(bar);
    }

    /// 将操作失败反馈给当前草稿，不影响另一个面板。
    pub(super) fn fail(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_error = true;
    }
}

/// 图片原文与预览同生共灭，切换预设或重开同一份图片都不重复解码。
pub(super) struct SkyboxPreview {
    pub bytes: Arc<[u8]>,
    pub image: Option<Handle<Image>>,
}

impl SkyboxPreview {
    /// 已有存档即使图片无法解码也保留原文，用户仍可清除或替换。
    pub fn load(bytes: Arc<[u8]>, previous: Option<Self>, images: &mut Assets<Image>) -> Self {
        if let Some(cached) = previous.filter(|old| Arc::ptr_eq(&old.bytes, &bytes)) {
            return cached;
        }
        let image = decode_ui_png(&bytes).map(|image| images.add(image));
        Self { bytes, image }
    }

    /// 上传图片必须是由等边方块组成的水平十字图。
    pub fn upload(bytes: Vec<u8>, images: &mut Assets<Image>) -> Option<Self> {
        let image = decode_ui_png(&bytes)?;
        let side = image.width() / 4;
        (side > 0 && image.width() == side * 4 && image.height() == side * 3).then(|| Self {
            bytes: bytes.into(),
            image: Some(images.add(image)),
        })
    }
}
