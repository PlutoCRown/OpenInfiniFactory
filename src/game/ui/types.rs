//! Shared UI types and re-exports from modular subsystems.
use crate::shared::i18n::I18n;
use bevy::prelude::*;

pub use crate::game::block_editing::OpenBlockPanelDropdown;
pub use crate::game::ui::core::{
    DropdownSurface, InlineTextEditState, PanelCloseButton, PanelDragState, PanelTitleBar,
    PanelVisibility, PanelWindow, UiNavigation,
};
pub use crate::game::ui::features::settings::types::{
    AUDIO_SETTINGS, GAMEPLAY_SETTINGS, GRAPHICS_SETTINGS, OpenSettingsDropdown, PendingKeyBind,
    SettingsAction, SettingsControl, SettingsDropdown, SettingsDropdownList, SettingsField,
    SettingsItem, SettingsPage, SettingsTab, SettingsText, TOUCH_SETTINGS,
};

use crate::game::blocks::{BlockKind, PLAY_BLOCKS, edit_blocks};
use crate::game::state::{BuilderMode, WorldEntryMode};

use crate::shared::save::{FactoryBlockFilter, SavedHotbar};
pub use crate::shared::save::{
    HOTBAR_SLOTS, SavedAreaKind as AreaKind, SavedHotbarItem as InventoryItem,
};
use oif_sim::blocks::{FALLBACK_MATERIAL_STRING_ID, material_catalog};

/// 背包界面最多显示三排物品。
pub(super) const BACKPACK_SLOTS: usize = 27;

/// 输出本帧按下的快捷栏数字键，背包和游玩模式按相同顺序处理。
pub(crate) fn pressed_slots(keys: &ButtonInput<KeyCode>) -> impl Iterator<Item = usize> + '_ {
    use KeyCode::*;
    let digits: [KeyCode; HOTBAR_SLOTS] = [
        Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    digits
        .into_iter()
        .enumerate()
        .filter_map(|(i, key)| keys.just_pressed(key).then_some(i))
}

/// 未指定存档配置时的游玩快捷栏。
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
pub struct PlayingUiRoot;

/// 常驻 HUD 区域各自的显示条件。
#[derive(Component)]
pub enum HudPart {
    Crosshair,
    Status,
    Hotbar,
    /// 背包打开时只隐藏底部物品托盘，保留其上方的消息。
    Tray,
}

/// 状态栏文本种类。
#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub enum StatusText {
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

impl InventoryItem {
    /// 从当前图标资产中统一解析背包、拖拽和设置页图标。
    pub(super) fn icon(
        self,
        assets: Option<&crate::game::world::rendering::BlockIconAssets>,
    ) -> Option<Handle<Image>> {
        let assets = assets?;
        match self {
            Self::Block(kind) => assets.get(kind),
            Self::Area(_) => assets.selection(),
            Self::LightPanel => assets.light_panel(),
        }
    }

    /// 用物品的名称和描述生成悬停提示。
    pub(super) fn tooltip(self) -> HoverTooltip {
        HoverTooltip {
            name_key: self.name_key(),
            description_key: self.description_key(),
        }
    }

    pub fn name_key(self) -> &'static str {
        match self {
            Self::Block(kind) => kind.name_key(),
            Self::Area(AreaKind::Selection) => "area.selection",
            Self::LightPanel => "item.light_panel",
        }
    }

    pub fn description_key(self) -> &'static str {
        match self {
            Self::Block(kind) => kind.description_key(),
            Self::Area(AreaKind::Selection) => "desc.area.selection",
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

/// 当前模式的快捷栏和背包，快捷栏与存档共用同一种物品。
#[derive(Resource)]
pub struct InventoryItems {
    pub hotbar: SavedHotbar,
    pub(super) backpack: [Option<InventoryItem>; BACKPACK_SLOTS],
    /// 编辑→游玩时暂存快捷栏，切回编辑时恢复
    stashed_edit_hotbar: Option<SavedHotbar>,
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
    /// 依据槽位所在区域读取当前物品。
    pub(super) fn item(&self, slot: &InventorySlot) -> Option<InventoryItem> {
        match slot.area {
            SlotArea::Hotbar => self.hotbar[slot.index],
            SlotArea::Backpack => self.backpack[slot.index],
        }
    }

    /// 将目录及其附加工具按顺序装入背包，剩余格子留空。
    fn backpack_for(
        tab: FreeInventoryTab,
        filter: Option<&FactoryBlockFilter>,
    ) -> [Option<InventoryItem>; BACKPACK_SLOTS] {
        use InventoryItem::{Area, Block, LightPanel};
        let selection = Area(AreaKind::Selection);
        // 按需拉取目录条目，超出页容量的物品不再遍历。
        fn fill(
            mut items: impl Iterator<Item = InventoryItem>,
        ) -> [Option<InventoryItem>; BACKPACK_SLOTS] {
            std::array::from_fn(|_| items.next())
        }
        match tab {
            FreeInventoryTab::Edit => fill(edit_blocks().into_iter().map(Block).chain([selection])),
            FreeInventoryTab::Play => fill(
                PLAY_BLOCKS
                    .into_iter()
                    .filter(|kind| filter.is_none_or(|f| f.allows(*kind)))
                    .map(Block)
                    .chain([selection, LightPanel]),
            ),
            FreeInventoryTab::Material => fill(
                material_catalog()
                    .iter()
                    .filter(|(_, def)| def.string_id != FALLBACK_MATERIAL_STRING_ID)
                    .map(|(id, _)| Block(BlockKind::Material(id))),
            ),
        }
    }

    /// 编辑模式初始快捷栏仅排列方块，不把末尾的框选工具补进去。
    pub fn for_mode(mode: BuilderMode) -> Self {
        if mode == BuilderMode::Play {
            return Self::for_solution(None, None);
        }
        let backpack = Self::backpack_for(FreeInventoryTab::Edit, None);
        Self {
            hotbar: std::array::from_fn(|i| backpack[i].filter(|item| item.block().is_some())),
            backpack,
            stashed_edit_hotbar: None,
        }
    }

    /// 自由模式沿用游玩快捷栏，但默认展示编辑页签。
    pub fn for_entry(entry: WorldEntryMode, builder_mode: BuilderMode) -> Self {
        if entry != WorldEntryMode::Free {
            return Self::for_mode(builder_mode);
        }
        Self {
            hotbar: PLAY_HOTBAR_ITEMS.map(Some),
            backpack: Self::backpack_for(FreeInventoryTab::Edit, None),
            stashed_edit_hotbar: None,
        }
    }

    /// 方案的默认栏和存档栏均按谜题权限过滤，禁用物品的位置留空。
    pub fn for_solution(filter: Option<&FactoryBlockFilter>, hotbar: Option<SavedHotbar>) -> Self {
        let backpack = Self::backpack_for(FreeInventoryTab::Play, filter);
        Self {
            hotbar: hotbar
                .unwrap_or_else(|| PLAY_HOTBAR_ITEMS.map(Some))
                .map(|slot| slot.filter(|item| backpack.contains(&Some(*item)))),
            backpack,
            stashed_edit_hotbar: None,
        }
    }

    /// 只切换自由模式的背包内容。
    pub fn fill_free_backpack(&mut self, tab: FreeInventoryTab) {
        self.backpack = Self::backpack_for(tab, None);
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
}

impl Default for InventoryItems {
    fn default() -> Self {
        Self::for_mode(BuilderMode::default())
    }
}

/// 背包中随指针移动的物品。
#[derive(Resource, Default)]
pub struct CarriedItem(Option<InventoryItem>);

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
