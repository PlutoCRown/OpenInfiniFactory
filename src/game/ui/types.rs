//! Shared UI types and re-exports from modular subsystems.
use crate::shared::i18n::I18n;
use bevy::prelude::*;

pub use crate::game::block_editing::OpenBlockPanelDropdown;
pub use crate::game::ui::core::{
    ConfirmButtonId, DropdownSurface, InlineTextEditState, PanelCloseButton, PanelDragState,
    PanelFlowLayout, PanelPosition, PanelTitleBar, PanelTitleText, PanelVisibility, PanelWindow,
    TextPromptRoot, TextPromptState, UiActionLabel, UiHost, UiNavigation, UiPanelBinding,
};
pub use crate::game::ui::features::save::types::{
    SaveListAction, SaveListCloseButton, SaveListCoverHost, SaveListCoverImage,
    SaveListCoverLoading, SaveListFavoriteStar, SaveListFreeHint, SaveListLevelDescription,
    SaveListPanel, SaveListPreviewTitle, SaveListPuzzleRows, SaveListRenderState, SaveListRowKind,
    SaveListRowMeta, SaveListRowName, SaveListSaveRow, SaveListSolutionRows,
    SaveListSolutionSection, SaveListTitleText,
};
pub use crate::game::ui::features::settings::types::{
    AUDIO_SETTINGS, GAMEPLAY_SETTINGS, GRAPHICS_SETTINGS, OpenSettingsDropdown, PendingKeyBind,
    SettingsAction, SettingsControl, SettingsDropdown, SettingsDropdownLabel, SettingsDropdownList,
    SettingsDropdownRow, SettingsField, SettingsItem, SettingsSliderFill, SettingsSliderKnob,
    SettingsTab, SettingsText, SettingsTextKind, SettingsValueText, TOUCH_SETTINGS,
};

use crate::game::blocks::{BlockKind, PLAY_BLOCKS, edit_blocks};
use crate::game::state::{BuilderMode, WorldEntryMode};
use crate::shared::config::ActionKeyName;
use crate::shared::save::{FactoryBlockFilter, SavedAreaKind, SavedHotbar, SavedHotbarItem};
use oif_sim::blocks::{FALLBACK_MATERIAL_STRING_ID, material_catalog};

pub const HOTBAR_SLOTS: usize = 9;
pub(super) const BACKPACK_SLOTS: usize = 27;
pub type HotbarItems = [Option<InventoryItem>; HOTBAR_SLOTS];

const PLAY_HOTBAR_ITEMS: [InventoryItem; HOTBAR_SLOTS] = [
    InventoryItem::Block(BlockKind::Platform),
    InventoryItem::Block(BlockKind::Conveyor),
    InventoryItem::Block(BlockKind::Welder),
    InventoryItem::Block(BlockKind::Detector),
    InventoryItem::Block(BlockKind::Wire),
    InventoryItem::Block(BlockKind::Pusher),
    InventoryItem::Block(BlockKind::Rotator),
    InventoryItem::Block(BlockKind::Drill),
    InventoryItem::Area(AreaKind::Selection),
];

#[derive(Component)]
pub struct UiRoot;

#[derive(Component)]
pub struct PlayingUiRoot;

#[derive(Component)]
pub struct InGameHudStyle;

#[derive(Component)]
pub struct InGameHudVisibility;

#[derive(Component)]
pub struct GameplayHudVisibility;

#[derive(Component, Clone, Copy)]
pub struct KeyBindingButton(pub ActionKeyName);

#[derive(Component)]
pub struct Crosshair;

#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub struct StatusText(pub StatusTextKind);

/// 状态栏文本种类
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum StatusTextKind {
    /// 左上角建造信息（世界 / 手持 / 瞄准）
    Gameplay,
    /// 右下角模拟状态（回合 / 播放状态 / 快捷键提示）
    SimulationOverlay,
}

/// 绑定到当前游戏语言的静态标签，在组件插入时就填入文字。
#[derive(Component)]
#[component(on_insert = initialize_localized_text)]
pub struct LocalizedText {
    pub key: &'static str,
}

/// 在实体上取得文本和所属 World 的语言资源，避免依赖挂载调用栈。
fn initialize_localized_text(
    mut world: bevy::ecs::world::DeferredWorld,
    context: bevy::ecs::lifecycle::HookContext,
) {
    let key = world.get::<LocalizedText>(context.entity).unwrap().key;
    if let Some(locale) = world.get_resource::<I18n>() {
        let label = locale.t(key).to_owned();
        if let Some(mut text) = world.get_mut::<Text>(context.entity) {
            text.0 = label;
        }
    }
}

#[derive(Component)]
pub struct ItemTooltip;

/// 悬停提示的名称文字
#[derive(Component)]
pub struct ItemTooltipName;

/// 悬停提示的描述文字
#[derive(Component)]
pub struct ItemTooltipDescription;

/// 任意可悬停控件的提示文案（i18n key）；有此组件且 Hovered 时展示 ItemTooltip
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub struct HoverTooltip {
    pub name_key: &'static str,
    pub description_key: &'static str,
}

#[derive(Component)]
pub struct CarriedItemPreview;

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub struct InventorySlot {
    pub area: SlotArea,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AreaKind {
    Selection,
}

impl AreaKind {
    pub fn name_key(self) -> &'static str {
        match self {
            Self::Selection => "area.selection",
        }
    }

    pub fn description_key(self) -> &'static str {
        match self {
            Self::Selection => "desc.area.selection",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventoryItem {
    Block(BlockKind),
    Area(AreaKind),
    /// 灯面板：贴在电线表面，不占邻格
    LightPanel,
}

impl InventoryItem {
    pub fn name_key(self) -> &'static str {
        match self {
            Self::Block(kind) => kind.name_key(),
            Self::Area(kind) => kind.name_key(),
            Self::LightPanel => "item.light_panel",
        }
    }

    pub fn description_key(self) -> &'static str {
        match self {
            Self::Block(kind) => kind.description_key(),
            Self::Area(kind) => kind.description_key(),
            Self::LightPanel => "desc.item.light_panel",
        }
    }

    pub fn block(self) -> Option<BlockKind> {
        match self {
            Self::Block(kind) => Some(kind),
            Self::Area(_) | Self::LightPanel => None,
        }
    }

    pub fn area(self) -> Option<AreaKind> {
        match self {
            Self::Area(kind) => Some(kind),
            Self::Block(_) | Self::LightPanel => None,
        }
    }

    pub fn is_light_panel(self) -> bool {
        matches!(self, Self::LightPanel)
    }
}

/// 将游玩物品编码为存档中的快捷栏条目。
impl From<InventoryItem> for SavedHotbarItem {
    /// 保留方块种类和工具类型。
    fn from(item: InventoryItem) -> Self {
        match item {
            InventoryItem::Block(kind) => SavedHotbarItem::Block(kind),
            InventoryItem::Area(AreaKind::Selection) => {
                SavedHotbarItem::Area(SavedAreaKind::Selection)
            }
            InventoryItem::LightPanel => SavedHotbarItem::LightPanel,
        }
    }
}

#[derive(Resource)]
pub struct InventoryItems {
    pub hotbar: [Option<InventoryItem>; HOTBAR_SLOTS],
    pub(super) backpack: [Option<InventoryItem>; BACKPACK_SLOTS],
    /// 编辑→游玩时暂存快捷栏，切回编辑时恢复
    stashed_edit_hotbar: Option<HotbarItems>,
}

/// Free 模式下背包页签（编辑块 / 工厂块 / 材料）
#[derive(Resource, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FreeInventoryTab {
    #[default]
    Edit,
    Play,
    Material,
}

impl InventoryItems {
    /// 创建当前建造模式的默认物品栏。
    pub fn for_mode(mode: BuilderMode) -> Self {
        Self::for_mode_with_filter(mode, None)
    }

    /// 用可用方块填充背包和初始快捷栏。
    fn for_mode_with_filter(
        mode: BuilderMode,
        factory_filter: Option<&FactoryBlockFilter>,
    ) -> Self {
        let edit_catalog;
        let blocks: &[BlockKind] = match mode {
            BuilderMode::Edit => {
                edit_catalog = edit_blocks();
                &edit_catalog
            }
            BuilderMode::Play => &PLAY_BLOCKS,
        };

        let mut hotbar = [None; HOTBAR_SLOTS];
        match mode {
            BuilderMode::Edit => {
                for (index, kind) in blocks.iter().take(HOTBAR_SLOTS).enumerate() {
                    hotbar[index] = Some(InventoryItem::Block(*kind));
                }
            }
            BuilderMode::Play => {
                for (index, item) in PLAY_HOTBAR_ITEMS.iter().enumerate() {
                    if item
                        .block()
                        .is_none_or(|kind| factory_filter.is_none_or(|filter| filter.allows(kind)))
                    {
                        hotbar[index] = Some(*item);
                    }
                }
            }
        }

        let mut backpack = [None; BACKPACK_SLOTS];
        for (index, kind) in blocks
            .iter()
            .copied()
            .filter(|kind| factory_filter.is_none_or(|filter| filter.allows(*kind)))
            .take(BACKPACK_SLOTS)
            .enumerate()
        {
            backpack[index] = Some(InventoryItem::Block(kind));
        }
        if mode == BuilderMode::Edit {
            if let Some(slot) = backpack.iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(InventoryItem::Area(AreaKind::Selection));
            }
        } else {
            if let Some(slot) = backpack.iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(InventoryItem::Area(AreaKind::Selection));
            }
            if let Some(slot) = backpack.iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(InventoryItem::LightPanel);
            }
        }

        Self {
            hotbar,
            backpack,
            stashed_edit_hotbar: None,
        }
    }

    /// 按进入模式构建物品栏（Free 用三页签默认 Edit 页签）
    pub fn for_entry(entry: WorldEntryMode, builder_mode: BuilderMode) -> Self {
        if entry == WorldEntryMode::Free {
            let mut items = Self::for_mode(BuilderMode::Play);
            items.fill_free_backpack(FreeInventoryTab::Edit);
            items
        } else {
            Self::for_mode(builder_mode)
        }
    }

    /// 创建方案游玩物品栏，按谜题权限恢复指定槽位并保留空格。
    pub fn for_solution(filter: Option<&FactoryBlockFilter>, hotbar: Option<SavedHotbar>) -> Self {
        let mut inventory = Self::for_mode_with_filter(BuilderMode::Play, filter);
        if let Some(hotbar) = hotbar {
            inventory.apply_saved_solution_hotbar(hotbar);
        }
        inventory
    }

    /// 仅刷新 Free 背包页签内容，不改快捷栏
    pub fn fill_free_backpack(&mut self, tab: FreeInventoryTab) {
        self.backpack = [None; BACKPACK_SLOTS];
        match tab {
            FreeInventoryTab::Edit => {
                let edit_blocks = edit_blocks();
                for (index, kind) in edit_blocks.iter().take(BACKPACK_SLOTS).enumerate() {
                    self.backpack[index] = Some(InventoryItem::Block(*kind));
                }
                if let Some(slot) = self.backpack.iter_mut().find(|slot| slot.is_none()) {
                    *slot = Some(InventoryItem::Area(AreaKind::Selection));
                }
            }
            FreeInventoryTab::Play => {
                for (index, kind) in PLAY_BLOCKS.iter().take(BACKPACK_SLOTS).enumerate() {
                    self.backpack[index] = Some(InventoryItem::Block(*kind));
                }
                if let Some(slot) = self.backpack.iter_mut().find(|slot| slot.is_none()) {
                    *slot = Some(InventoryItem::Area(AreaKind::Selection));
                }
                if let Some(slot) = self.backpack.iter_mut().find(|slot| slot.is_none()) {
                    *slot = Some(InventoryItem::LightPanel);
                }
            }
            FreeInventoryTab::Material => {
                let materials: Vec<BlockKind> = material_catalog()
                    .iter()
                    .filter(|(_, def)| def.string_id != FALLBACK_MATERIAL_STRING_ID)
                    .map(|(id, _)| BlockKind::Material(id))
                    .collect();
                for (index, kind) in materials.iter().take(BACKPACK_SLOTS).enumerate() {
                    self.backpack[index] = Some(InventoryItem::Block(*kind));
                }
            }
        }
    }

    /// 编辑切游玩：暂存编辑快捷栏并换成游玩物品栏
    pub fn begin_play_from_edit(
        &mut self,
        factory_filter: Option<&FactoryBlockFilter>,
        hotbar: Option<SavedHotbar>,
    ) {
        let edit_hotbar = self.hotbar;
        *self = Self::for_solution(factory_filter, hotbar);
        self.stashed_edit_hotbar = Some(edit_hotbar);
    }

    /// 游玩切回编辑：恢复暂存的编辑快捷栏（无暂存则用默认）
    pub fn return_to_edit(&mut self) {
        let stash = self.stashed_edit_hotbar.take();
        *self = Self::for_mode(BuilderMode::Edit);
        if let Some(hotbar) = stash {
            self.hotbar = hotbar;
        }
    }

    pub fn can_take_block(&self, kind: BlockKind) -> bool {
        let item = Some(InventoryItem::Block(kind));
        self.hotbar.contains(&item) || self.backpack.contains(&item)
    }

    pub fn hotbar_index_of_block(&self, kind: BlockKind) -> Option<usize> {
        let item = Some(InventoryItem::Block(kind));
        self.hotbar.iter().position(|candidate| *candidate == item)
    }

    pub fn set_hotbar_block(&mut self, index: usize, kind: BlockKind) {
        if let Some(slot) = self.hotbar.get_mut(index) {
            *slot = Some(InventoryItem::Block(kind));
        }
    }

    /// 导出存档用快捷栏 DTO
    pub fn to_saved_hotbar(&self) -> SavedHotbar {
        self.hotbar.map(|slot| slot.map(SavedHotbarItem::from))
    }

    /// 恢复方案快捷栏时按当前背包权限清除旧存档中的禁用物品。
    pub fn apply_saved_solution_hotbar(&mut self, hotbar: SavedHotbar) {
        self.apply_saved_hotbar(hotbar);
        for slot in &mut self.hotbar {
            if !self.backpack.contains(slot) {
                *slot = None;
            }
        }
    }

    /// 从存档快捷栏 DTO 写回 UI
    pub fn apply_saved_hotbar(&mut self, hotbar: SavedHotbar) {
        self.hotbar = hotbar.map(|slot| {
            slot.map(|item| match item {
                SavedHotbarItem::Block(kind) => InventoryItem::Block(kind),
                SavedHotbarItem::Area(SavedAreaKind::Selection) => {
                    InventoryItem::Area(AreaKind::Selection)
                }
                SavedHotbarItem::LightPanel => InventoryItem::LightPanel,
            })
        });
    }
}

impl Default for InventoryItems {
    fn default() -> Self {
        Self::for_mode(BuilderMode::default())
    }
}

#[derive(Resource)]
pub struct CarriedItem(Option<InventoryItem>);

impl Default for CarriedItem {
    fn default() -> Self {
        Self(None)
    }
}

impl CarriedItem {
    pub fn clear(&mut self) {
        self.0 = None;
    }

    pub fn set(&mut self, item: Option<InventoryItem>) {
        self.0 = item;
    }

    pub fn take(&mut self) -> Option<InventoryItem> {
        self.0.take()
    }

    pub fn item(&self) -> Option<InventoryItem> {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotArea {
    Hotbar,
    Backpack,
}

/// 验证方案存档恢复后仍遵守当前谜题提供的背包权限。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::save::FactoryBlockFilterMode;

    /// 试玩采用谜题排布，空格和特殊工具保留原位，退出后恢复作者的快捷栏。
    #[test]
    fn playtest_uses_puzzle_hotbar_and_restores_editor_slots() {
        let mut inventory = InventoryItems::for_mode(BuilderMode::Edit);
        let editor_slots = inventory.hotbar;
        let mut custom = [None; HOTBAR_SLOTS];
        custom[7] = Some(SavedHotbarItem::LightPanel);
        inventory.begin_play_from_edit(None, Some(custom));
        assert_eq!(inventory.to_saved_hotbar(), custom);
        inventory.return_to_edit();
        assert_eq!(inventory.hotbar, editor_slots);
        assert_eq!(
            InventoryItems::for_solution(None, Some([None; HOTBAR_SLOTS])).hotbar,
            [None; HOTBAR_SLOTS]
        );
    }

    /// 旧快捷栏可保留允许的传送带和选区工具，不能带入焊接器或系统方块。
    #[test]
    fn saved_solution_hotbar_respects_current_inventory_permissions() {
        let filter = FactoryBlockFilter {
            mode: FactoryBlockFilterMode::Whitelist,
            kinds: vec![BlockKind::Conveyor],
        };
        let mut inventory = InventoryItems::for_solution(Some(&filter), None);
        let mut saved = [None; HOTBAR_SLOTS];
        saved[0] = Some(SavedHotbarItem::Block(BlockKind::Conveyor));
        saved[1] = Some(SavedHotbarItem::Block(BlockKind::Welder));
        saved[2] = Some(SavedHotbarItem::Area(SavedAreaKind::Selection));
        saved[3] = Some(SavedHotbarItem::Block(BlockKind::Generator));
        inventory.apply_saved_solution_hotbar(saved);

        assert_eq!(
            inventory.hotbar[0],
            Some(InventoryItem::Block(BlockKind::Conveyor))
        );
        assert_eq!(inventory.hotbar[1], None);
        assert_eq!(
            inventory.hotbar[2],
            Some(InventoryItem::Area(AreaKind::Selection))
        );
        assert_eq!(inventory.hotbar[3], None);
        assert!(!inventory.can_take_block(BlockKind::Welder));
        assert!(!inventory.can_take_block(BlockKind::Generator));
    }
}
