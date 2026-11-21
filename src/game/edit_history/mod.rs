mod input;
mod patch;

pub use input::edit_history_input;
pub use patch::{
    FacePanelDelta, WorldPatch, build_cell_patch, build_relocate_patch, build_rotation_patch,
    capture_cell, capture_welds_for_ids, weld_diff,
};

use std::collections::HashSet;

use bevy::prelude::*;

use crate::game::state::{SelectionSnapshot, SelectionState};
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;

use patch::{CellSnapshot, SettingsDelta};

const MAX_UNDO: usize = 128;

/// 单条可撤销编辑命令
#[derive(Clone, Debug)]
pub struct EditCommand {
    pub patch: WorldPatch,
    /// 选区状态前后快照（创建/取消/搬移/复制选区时写入）
    pub selection: Option<(SelectionSnapshot, SelectionSnapshot)>,
}

/// 连续旋转合并缓冲
#[derive(Clone, Debug)]
struct PendingRotation {
    pos: IVec3,
    original: CellSnapshot,
    current_facing: Facing,
}

/// 运行时编辑历史栈，不写入存档
#[derive(Resource, Default)]
pub struct EditHistory {
    undo: Vec<EditCommand>,
    redo: Vec<EditCommand>,
    pending_rotation: Option<PendingRotation>,
}

impl EditHistory {
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.pending_rotation = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.pending_rotation.is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// 提交一条补丁；会先冲刷未提交的旋转合并
    pub fn record(&mut self, patch: WorldPatch) {
        self.record_full(patch, None);
    }

    /// 提交补丁并附带选区状态变化
    pub fn record_with_selection(
        &mut self,
        patch: WorldPatch,
        before: SelectionSnapshot,
        after: SelectionSnapshot,
    ) {
        self.record_full(patch, Some((before, after)));
    }

    fn record_full(
        &mut self,
        patch: WorldPatch,
        selection: Option<(SelectionSnapshot, SelectionSnapshot)>,
    ) {
        self.flush_pending_rotation();
        if patch.is_empty() {
            match &selection {
                Some((before, after)) if before != after => {}
                _ => return,
            }
        }
        self.push_command(EditCommand { patch, selection });
    }

    /// 旋转前准备：必要时冲刷其它格的待合并旋转
    pub fn prepare_rotation(&mut self, world: &WorldBlocks, pos: IVec3) {
        if self
            .pending_rotation
            .as_ref()
            .is_some_and(|pending| pending.pos != pos)
        {
            self.flush_pending_rotation();
        }
        if self.pending_rotation.is_none() {
            if let Some(original) = capture_cell(world, pos) {
                let current_facing = original.block.facing;
                self.pending_rotation = Some(PendingRotation {
                    pos,
                    original,
                    current_facing,
                });
            }
        }
    }

    /// 旋转完成后更新合并缓冲
    pub fn finish_rotation(&mut self, pos: IVec3, facing: Facing) {
        if let Some(pending) = &mut self.pending_rotation {
            if pending.pos == pos {
                pending.current_facing = facing;
            }
        }
    }

    /// 将连续旋转合并为一条命令
    pub fn flush_pending_rotation(&mut self) {
        let Some(pending) = self.pending_rotation.take() else {
            return;
        };
        if let Some(patch) =
            build_rotation_patch(pending.pos, pending.original, pending.current_facing)
        {
            self.push_command(EditCommand {
                patch,
                selection: None,
            });
        }
    }

    pub fn undo(
        &mut self,
        world: &mut WorldBlocks,
        selection: &mut SelectionState,
    ) -> Option<&WorldPatch> {
        self.flush_pending_rotation();
        let command = self.undo.pop()?;
        command.patch.apply_inverse(world);
        if let Some((before, _)) = &command.selection {
            before.apply_to(selection);
        }
        self.redo.push(command);
        self.redo.last().map(|command| &command.patch)
    }

    pub fn redo(
        &mut self,
        world: &mut WorldBlocks,
        selection: &mut SelectionState,
    ) -> Option<&WorldPatch> {
        self.flush_pending_rotation();
        let command = self.redo.pop()?;
        command.patch.apply_forward(world);
        if let Some((_, after)) = &command.selection {
            after.apply_to(selection);
        }
        self.undo.push(command);
        self.undo.last().map(|command| &command.patch)
    }

    /// 追加已确认有变化的命令，限制历史长度并丢弃重做分支。
    fn push_command(&mut self, command: EditCommand) {
        self.undo.push(command);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

/// 应用单格设置变更并记入历史
pub fn apply_block_settings_with_history(
    history: &mut EditHistory,
    world: &mut WorldBlocks,
    pos: IVec3,
    apply: impl FnOnce(&mut WorldBlocks),
) -> bool {
    let before = world.block_settings().get(&pos).cloned();
    apply(world);
    let after = world.block_settings().get(&pos).cloned();
    if before == after {
        return false;
    }
    history.record(WorldPatch {
        settings: vec![SettingsDelta { pos, before, after }],
        ..default()
    });
    true
}

/// 传送门配对可能改动多个格子的设置
pub fn apply_teleport_pair_with_history(
    history: &mut EditHistory,
    world: &mut WorldBlocks,
    pos: IVec3,
    partner: Option<IVec3>,
    name: Option<String>,
) -> HashSet<IVec3> {
    let mut next = world.teleport_settings(pos);
    next.pair = partner;
    if let Some(name) = name {
        next.name = name;
    }
    let settings: Vec<_> = world
        .edit_teleport(pos, next)
        .into_iter()
        .map(|(pos, before)| SettingsDelta {
            pos,
            before,
            after: world.block_settings().get(&pos).cloned(),
        })
        .collect();
    let changed = settings.iter().map(|delta| delta.pos).collect();
    if settings.is_empty() {
        return changed;
    }
    history.record(WorldPatch {
        settings,
        ..Default::default()
    });
    changed
}

/// 选区操作保留自己的撤销记录，传送门只报告实际改动的端点。
#[test]
fn selection_and_teleport_history_report_world_changes() {
    use crate::game::blocks::{BlockData, BlockKind};
    let mut history = EditHistory::default();
    let mut world = WorldBlocks::default();
    let mut selection = SelectionState {
        first_corner: Some(IVec3::X),
        ..default()
    };
    history.record_with_selection(
        default(),
        default(),
        SelectionSnapshot::from_state(&selection),
    );
    assert!(history.undo(&mut world, &mut selection).unwrap().is_empty());
    assert!(!selection.is_active());
    assert!(history.redo(&mut world, &mut selection).unwrap().is_empty());
    assert_eq!(selection.first_corner, Some(IVec3::X));
    let [a, b, c, d] = [IVec3::ZERO, IVec3::X, IVec3::Y, IVec3::Z];
    for pos in [a, b, c, d] {
        world.insert(pos, BlockData::new(BlockKind::Teleport, Facing::North));
    }
    for (p, q) in [(a, b), (c, d)] {
        apply_teleport_pair_with_history(&mut history, &mut world, p, Some(q), None);
    }
    assert_eq!(
        apply_teleport_pair_with_history(&mut history, &mut world, a, Some(c), None),
        HashSet::from([a, b, c, d])
    );
    assert!(
        apply_teleport_pair_with_history(&mut history, &mut world, a, Some(c), None).is_empty()
    );
    history.undo(&mut world, &mut selection);
    assert_eq!(world.teleport_partner(a), Some(b));
    assert_eq!(world.teleport_partner(c), Some(d));
    history.redo(&mut world, &mut selection);
    assert_eq!(world.teleport_partner(a), Some(c));
    assert_eq!(world.teleport_partner(b), None);
    assert_eq!(world.teleport_partner(d), None);
}
