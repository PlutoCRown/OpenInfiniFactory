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
    pub fn from_corners(a: IVec3, b: IVec3) -> Self {
        Self {
            min: IVec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
            max: IVec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
        }
    }

    pub fn contains(self, pos: IVec3) -> bool {
        (self.min.x..=self.max.x).contains(&pos.x)
            && (self.min.y..=self.max.y).contains(&pos.y)
            && (self.min.z..=self.max.z).contains(&pos.z)
    }

    pub fn moved(self, offset: IVec3) -> Self {
        Self {
            min: self.min + offset,
            max: self.max + offset,
        }
    }

    pub fn positions(self) -> Vec<IVec3> {
        let mut positions = Vec::new();
        for x in self.min.x..=self.max.x {
            for y in self.min.y..=self.max.y {
                for z in self.min.z..=self.max.z {
                    positions.push(IVec3::new(x, y, z));
                }
            }
        }
        positions
    }

    pub fn from_positions(positions: &[IVec3]) -> Option<Self> {
        let first = *positions.first()?;
        let mut min = first;
        let mut max = first;
        for pos in positions.iter().copied().skip(1) {
            min = IVec3::new(min.x.min(pos.x), min.y.min(pos.y), min.z.min(pos.z));
            max = IVec3::new(max.x.max(pos.x), max.y.max(pos.y), max.z.max(pos.z));
        }
        Some(Self { min, max })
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
    Generator,
    Goal,
    Stamper,
    Roller,
    Converter,
    Teleport,
    Sign,
}

impl UiPanelId {
    pub fn is_settings(self) -> bool {
        self == Self::Settings
    }

    pub fn is_closable(self) -> bool {
        matches!(
            self,
            Self::Settings
                | Self::Generator
                | Self::Goal
                | Self::Stamper
                | Self::Roller
                | Self::Converter
                | Self::Teleport
                | Self::Sign
        )
    }

    pub fn is_blocking_gameplay(self) -> bool {
        true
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
    /// 自上次提交以来尚未排队的编辑。
    pub dirty: bool,
    /// 最近一次游戏存档在后台队列中的位置。
    pub save_checkpoint: crate::shared::persistent_storage::SaveCheckpoint,
    pub save_list_entry: WorldEntryMode,
    pub solution_spawn: Option<crate::shared::save::PlayerSave>,
    pub factory_block_filter: Option<crate::shared::save::FactoryBlockFilter>,
    /// 从当前谜题进入新方案时使用的初始快捷栏。
    pub solution_hotbar: Option<crate::shared::save::SavedHotbar>,
}

impl SolutionState {
    /// 记录已排队的快照，此后的编辑仍能独立触发保存提醒。
    pub fn save_queued(&mut self) {
        self.save_checkpoint = crate::shared::persistent_storage::SaveCheckpoint::current();
        self.dirty = false;
    }

    /// 按最新快照是否落盘和提交后的编辑判断是否应提醒保存。
    pub fn has_unsaved_changes(&self) -> bool {
        self.dirty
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
