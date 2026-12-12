use bevy::prelude::*;

use crate::game::blocks::{BlockData, BlockKind};
use crate::game::world::direction::Facing;
use crate::game::world::grid::TargetHit;

#[derive(Resource)]
pub struct PlacementState {
    pub selected: usize,
    pub target: Option<TargetHit>,
    pub preview_facing: Facing,
    pub edit_gesture: Option<EditGesture>,
    pub selection: SelectionState,
    /// 最近一次成功复制配置的机器，仅用于当前世界的短暂高亮。
    pub(crate) copied_machine: Option<CopiedMachine>,
    /// 放置/删除框选音效用：上一帧选区格数（变化时播轻微咔哒）
    pub gesture_audio_cells: Option<usize>,
}

impl PlacementState {
    /// 快捷栏切换到另一格时取消当前框选和编辑手势。
    pub(crate) fn select_slot(&mut self, slot: usize) {
        if self.selected != slot {
            self.selection.clear();
            self.edit_gesture = None;
            self.selected = slot;
        }
    }
}

impl Default for PlacementState {
    fn default() -> Self {
        Self {
            selected: 0,
            target: None,
            preview_facing: Facing::North,
            edit_gesture: None,
            selection: SelectionState::default(),
            copied_machine: None,
            gesture_audio_cells: None,
        }
    }
}

/// 配置复制的来源格和复制时刻，独立于剪贴板内容与准星。
#[derive(Clone, Copy)]
pub(crate) struct CopiedMachine {
    pub pos: IVec3,
    pub kind: BlockKind,
    pub copied_at: std::time::Duration,
}

impl CopiedMachine {
    /// 高亮保持十秒，再用一秒平滑淡出。
    pub fn opacity(self, now: std::time::Duration) -> f32 {
        let age = now.saturating_sub(self.copied_at).as_secs_f32();
        let t = (age - 10.0).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

#[derive(Clone)]
pub struct EditGesture {
    pub kind: EditGestureKind,
    pub start: IVec3,
    pub canceled: bool,
    pub plane_normal: IVec3,
}

#[derive(Clone)]
pub enum EditGestureKind {
    Place { block: BlockData },
    Delete,
}

#[derive(Clone, Default)]
pub struct SelectionState {
    pub first_corner: Option<IVec3>,
    pub bounds: Option<SelectionBounds>,
    pub drag: Option<SelectionDrag>,
}

impl SelectionState {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// 是否仍有选区相关状态（可被右键清空）
    pub fn is_active(&self) -> bool {
        self.first_corner.is_some() || self.bounds.is_some() || self.drag.is_some()
    }
}

/// 选区状态快照，用于撤销/重做
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SelectionSnapshot {
    pub first_corner: Option<IVec3>,
    pub bounds: Option<SelectionBounds>,
}

impl SelectionSnapshot {
    pub fn from_state(state: &SelectionState) -> Self {
        Self {
            first_corner: state.first_corner,
            bounds: state.bounds,
        }
    }

    pub fn apply_to(&self, state: &mut SelectionState) {
        state.first_corner = self.first_corner;
        state.bounds = self.bounds;
        state.drag = None;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SelectionBounds {
    pub min: IVec3,
    pub max: IVec3,
}

impl SelectionBounds {
    /// 将任意对角点归一为闭区间。
    pub fn from_corners(a: IVec3, b: IVec3) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// 判断格子是否在选区内，包含边界。
    pub fn contains(self, pos: IVec3) -> bool {
        pos.cmpge(self.min).all() && pos.cmple(self.max).all()
    }

    /// 保持选区大小，平移两个角点。
    pub fn moved(self, offset: IVec3) -> Self {
        Self {
            min: self.min + offset,
            max: self.max + offset,
        }
    }

    /// 按 X、Y、Z 的原顺序遍历选区，预览无需分配所有格子。
    pub fn positions(self) -> impl Iterator<Item = IVec3> {
        let Self { min, max } = self;
        (min.x..=max.x).flat_map(move |x| {
            (min.y..=max.y).flat_map(move |y| (min.z..=max.z).map(move |z| IVec3::new(x, y, z)))
        })
    }

    /// 从筛选后的格子直接得到最小包围盒。
    pub fn from_positions(mut cells: impl Iterator<Item = IVec3>) -> Option<Self> {
        let first = cells.next()?;
        Some(
            cells.fold(Self::from_corners(first, first), |bounds, p| Self {
                min: bounds.min.min(p),
                max: bounds.max.max(p),
            }),
        )
    }
}

#[derive(Clone, Copy)]
pub struct SelectionDrag {
    /// 按下时抓住的选区内格子（该格方块应落到拖拽终点）
    pub start: IVec3,
    /// 终点相对起点的位移
    pub offset: IVec3,
    /// 按下时瞄准面法线（接入放置/删除拖拽求交）
    pub plane_normal: IVec3,
}

#[derive(States, Debug, Clone, Copy, Default, Eq, PartialEq, Hash)]
pub enum GameMode {
    #[default]
    StartMenu,
    Playing,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum UiPanelId {
    Settings,
    SaveSettings,
    Generator,
    Goal,
    Stamper,
    Roller,
    Converter,
    Teleport,
    Sign,
}

impl UiPanelId {
    /// 普通设置与存档草稿共用一个面板层。
    pub fn is_settings(self) -> bool {
        matches!(self, Self::Settings | Self::SaveSettings)
    }
}

#[derive(Resource, Clone, Copy, Eq, PartialEq)]
pub enum BuilderMode {
    Edit,
    Play,
}

impl Default for BuilderMode {
    fn default() -> Self {
        Self::Edit
    }
}

/// 游戏与无头调试共用的权威模拟控制状态
pub use oif_sim::SimulationControl as SimulationState;

#[derive(Resource, Default)]
pub struct SolutionState {
    /// 本轮达标的模拟身份，只有玩家明确保存时才写入方案。
    pub completed_run: Option<oif_sim::session::SessionEpoch>,
    pub puzzle_snapshot: Option<crate::game::world::grid::WorldBlocks>,
    pub puzzle_id: Option<String>,
    pub entry: WorldEntryMode,
    /// 方块、方块配置或通关记录有未提交的编辑。
    pub dirty: bool,
    /// 快捷栏单独比较，避免调整物品顺序时清除谜题方案。
    pub saved_hotbar: crate::shared::save::SavedHotbar,
    pub hotbar_dirty: bool,
    /// 试玩使用独立的保存进度，返回编辑时恢复原有改动。
    pub paused_puzzle: Option<PuzzleSaveProgress>,
    /// 最近一次游戏存档在后台队列中的位置。
    pub save_checkpoint: crate::shared::persistent_storage::SaveCheckpoint,
    pub save_list_entry: WorldEntryMode,
    pub solution_spawn: Option<crate::shared::save::PlayerSave>,
    pub factory_block_filter: Option<crate::shared::save::FactoryBlockFilter>,
    /// 从当前谜题进入新方案时使用的初始快捷栏。
    pub solution_hotbar: Option<crate::shared::save::SavedHotbar>,
}

/// 试玩时暂存编辑中的谜题状态，与新方案的写入分开。
pub struct PuzzleSaveProgress {
    pub dirty: bool,
    pub saved_hotbar: crate::shared::save::SavedHotbar,
    pub checkpoint: crate::shared::persistent_storage::SaveCheckpoint,
}

impl SolutionState {
    /// 记录已排队的快照，此后的编辑仍能独立触发保存提醒。
    pub fn save_queued(&mut self, hotbar: crate::shared::save::SavedHotbar) {
        self.saved_hotbar = hotbar;
        self.hotbar_dirty = false;
        self.save_checkpoint = crate::shared::persistent_storage::SaveCheckpoint::current();
        self.dirty = false;
    }

    /// 按最新快照是否落盘和提交后的编辑判断是否应提醒保存。
    pub fn has_unsaved_changes(&self) -> bool {
        self.dirty
            || self.hotbar_dirty
            || self.save_checkpoint.status()
                != crate::shared::persistent_storage::WriteStatus::Committed
    }
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub enum WorldEntryMode {
    #[default]
    EditPuzzle,
    PlaySolution,
    /// Free 世界：Play 建造模式，无父谜题
    Free,
}

use crate::shared::save::PlayerSave;

#[derive(Resource, Default)]
pub struct PendingPlayerSpawn(pub Option<PlayerSave>);
