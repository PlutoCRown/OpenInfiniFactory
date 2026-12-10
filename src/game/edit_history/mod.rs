//! 世界变更统一记录、刷新和回放。
mod patch;

use crate::game::session::EditableWorldParams;
use crate::game::simulation::markers::refresh_edited_markers;
use crate::game::state::{PlacementState, SelectionSnapshot, SolutionState};
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::ui::core::text_input::InlineTextEditState;
use crate::game::world::{animation::BlockAnimation, grid::WorldBlocks};
use crate::shared::config::{ActionKeyName, GameConfig};
use bevy::prelude::*;
use patch::WorldPatch;
use std::collections::{HashMap, HashSet};

/// 编辑命令可以只变更选区，也可以同时变更世界。
struct EditCommand {
    patch: WorldPatch,
    selection: Option<(SelectionSnapshot, SelectionSnapshot)>,
}

/// 运行时编辑历史栈，不写入存档。
#[derive(Resource, Default)]
pub struct EditHistory {
    undo: Vec<EditCommand>,
    redo: Vec<EditCommand>,
    rotation: Option<(IVec3, WorldPatch)>,
}

impl EditHistory {
    /// 切换世界时清空本地撤销记录。
    pub fn clear(&mut self) {
        *self = default();
    }

    /// 仅连续旋转同一格时保留合并窗口，切换目标或操作时先入栈。
    pub(crate) fn finish_rotation_unless(&mut self, target: Option<IVec3>) {
        if let Some((_, patch)) = self.rotation.take_if(|(pos, _)| Some(*pos) != target) {
            self.push(patch, None);
        }
    }

    /// 所有编辑共用入栈顺序，旋转只累积最后一份结果。
    pub(crate) fn record(&mut self, patch: WorldPatch, kind: EditKind) {
        let selection = match kind {
            EditKind::Rotation(pos) => {
                self.finish_rotation_unless(Some(pos));
                if let Some((_, pending)) = &mut self.rotation {
                    pending.merge_rotation(patch);
                } else {
                    self.rotation = Some((pos, patch));
                }
                return;
            }
            EditKind::Cells => None,
            EditKind::Selection(before, after) => Some((before, after)),
        };
        self.finish_rotation_unless(None);
        self.push(patch, selection);
    }

    /// 丢弃重做分支并限制撤销栈大小。
    fn push(
        &mut self,
        patch: WorldPatch,
        selection: Option<(SelectionSnapshot, SelectionSnapshot)>,
    ) {
        if patch.is_empty() && selection.as_ref().is_none_or(|(a, b)| a == b) {
            return;
        }
        self.undo.push(EditCommand { patch, selection });
        if self.undo.len() > 128 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

/// 处理撤销与重做快捷键，选区和世界沿同一方向回放。
pub fn edit_history_input(
    keys: Res<ButtonInput<KeyCode>>,
    config: Res<GameConfig>,
    gate: GameplayPlayGate,
    inline_edit: Res<InlineTextEditState>,
    mut placement: ResMut<PlacementState>,
    mut history: ResMut<EditHistory>,
    mut edit: EditableWorldParams,
    mut solution: ResMut<SolutionState>,
) {
    if !gate.allows_world_edit() || inline_edit.is_active() {
        return;
    }
    let pressed = |action| config.chord(action).just_triggered(&keys);
    let forward = pressed(ActionKeyName::Redo);
    if !forward && !pressed(ActionKeyName::Undo) {
        return;
    }
    history.finish_rotation_unless(None);
    let EditHistory { undo, redo, .. } = &mut *history;
    let (src, dst) = if forward { (redo, undo) } else { (undo, redo) };
    let Some(command) = src.pop() else { return };
    command
        .patch
        .apply(edit.world.bypass_change_detection(), forward);
    if let Some((before, after)) = &command.selection {
        (if forward { after } else { before }).apply_to(&mut placement.selection);
    }
    if command.patch.refresh(&mut edit, None) != 0 {
        solution.dirty = true;
    }
    dst.push(command);
}

/// 决定本次编辑是立即提交、随选区提交，还是并入连续旋转。
pub(crate) enum EditKind {
    Cells,
    Selection(SelectionSnapshot, SelectionSnapshot),
    Rotation(IVec3),
}

/// 组合当前玩家的历史和 ECS 世界访问，所有编辑共享一次提交和刷新。
pub(crate) struct EditTx<'a, 'w, 's> {
    pub history: &'a mut EditHistory,
    pub edit: &'a mut EditableWorldParams<'w, 's>,
}

impl EditTx<'_, '_, '_> {
    /// 记录修改前后的格子及附件，并统一刷新标记、结构、静态与动画实体。
    pub fn apply(
        &mut self,
        positions: impl IntoIterator<Item = IVec3>,
        kind: EditKind,
        change: impl FnOnce(&mut WorldBlocks, &mut HashMap<IVec3, BlockAnimation>),
    ) -> usize {
        let mut animations = HashMap::new();
        let patch = WorldPatch::edit(
            self.edit.world.bypass_change_detection(),
            positions,
            |world| change(world, &mut animations),
        );
        let count = patch.refresh(self.edit, Some(&animations));
        self.history.record(patch, kind);
        count
    }

    /// 面板和粘贴共用单格历史，只有配置改变才刷新模型。
    pub fn settings(&mut self, pos: IVec3, apply: impl FnOnce(&mut WorldBlocks)) -> bool {
        apply_block_settings_with_history(
            self.history,
            self.edit.world.bypass_change_detection(),
            pos,
            apply,
        ) && refresh_settings(self.edit, HashSet::from([pos]))
    }

    /// 传送配对可能断开原有连接，所有变动端点共用一次撤销和刷新。
    pub fn pair(&mut self, pos: IVec3, partner: Option<IVec3>, name: Option<String>) -> bool {
        let world = self.edit.world.bypass_change_detection();
        let mut next = world.teleport_settings(pos);
        next.pair = partner;
        if let Some(name) = name {
            next.name = name;
        }
        let previous = world.edit_teleport(pos, next);
        let patch = WorldPatch::settings(world, previous);
        if patch.is_empty() {
            return false;
        }
        let changed = patch.affected_positions();
        self.history.record(patch, EditKind::Cells);
        refresh_settings(self.edit, changed)
    }
}

impl WorldPatch {
    /// 提交和回放共用标记重建及刷新范围，回放还要清空过期的运动状态。
    fn refresh(
        &self,
        edit: &mut EditableWorldParams,
        animations: Option<&HashMap<IVec3, BlockAnimation>>,
    ) -> usize {
        if self.is_empty() {
            return 0;
        }
        let mut changed = self.affected_positions();
        if let Some(moves) = animations {
            changed.extend(moves.values().map(|a| a.from_pos));
        }
        if self.refresh_markers() {
            refresh_edited_markers(&mut edit.world, changed.iter().copied());
        }
        let count = changed.len();
        if let Some(moves) = animations {
            edit.world.set_changed();
            edit.refresh_animated_edit(&changed, moves);
        } else {
            refresh_settings(edit, changed);
        }
        count
    }
}

/// 配置变化或历史回放后，清理不再适用的运动状态。
fn refresh_settings(edit: &mut EditableWorldParams, changed: HashSet<IVec3>) -> bool {
    if changed.is_empty() {
        return false;
    }
    edit.world.set_changed();
    edit.movement_history.clear();
    edit.pusher_state.clear();
    edit.refresh_edit_changes(&changed);
    true
}

/// 应用单格设置变更并记入历史。
pub fn apply_block_settings_with_history(
    history: &mut EditHistory,
    world: &mut WorldBlocks,
    pos: IVec3,
    apply: impl FnOnce(&mut WorldBlocks),
) -> bool {
    let before = world.block_settings().get(&pos).cloned();
    apply(world);
    let patch = WorldPatch::settings(world, [(pos, before)]);
    if patch.is_empty() {
        return false;
    }
    history.record(patch, EditKind::Cells);
    true
}
