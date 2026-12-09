use bevy::prelude::*;
use std::sync::{Arc, Mutex, mpsc::Receiver};

use crate::game::blocks::BlockKind;
use crate::game::ui::types::InventoryItem;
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
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveSettingsAction {
    ShowPage(ScenePage),
    ApplySkyPreset(SkyPreset),
    SetSkyBackground(Option<SkyPreset>),
    CaptureLightDirection,
    CaptureSolutionSpawn,
    TogglePaletteEdit,
    ToggleFactoryFilterMode,
    ToggleFactoryBlock(BlockKind),
    SelectHotbarSlot(usize),
    AssignHotbarItem(Option<InventoryItem>),
    ResetHotbar,
    UploadSkybox,
    ClearSkybox,
    Save,
}

/// 文件选择器异步返回选中文件、取消或错误，不持有存档写入权限。
pub type SkyboxSelection = Result<Option<Vec<u8>>, String>;

/// 当前面板独有的草稿，重新打开时丢弃未保存修改和旧文件选择结果。
#[derive(Resource, Default)]
pub struct SaveSettingsUiState {
    pub slot: Option<SaveSlot>,
    pub data: SaveSettingsData,
    pub skybox_bytes: Option<Arc<[u8]>>,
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

/// 天空盒预览图片的内容身份与已解码资源。
#[derive(Resource, Default)]
pub struct SaveSettingsSkyboxPreviewCache {
    pub source: Option<Arc<[u8]>>,
    pub handle: Option<Handle<Image>>,
}
