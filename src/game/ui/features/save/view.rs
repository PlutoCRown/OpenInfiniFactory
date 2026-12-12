use crate::shared::i18n::I18n;

use crate::shared::save::{SaveCollection, SaveEntry, SaveKind, SaveSlot, SaveState};

use super::types::{SaveListAction, SaveListAction::*, SaveTarget, SaveTarget::*};

impl SaveTarget {
    /// 点击、加载和标题都从当前集合取真实条目，避免使用过期的选中项。
    pub(super) fn selected(self, state: &SaveState) -> Option<&SaveEntry> {
        match self {
            World => state
                .top_level_worlds()
                .find(|e| Some(&e.slot.puzzle) == state.selected_puzzle.as_ref()),
            Solution => {
                let key = state.selected_solution.as_ref()?;
                state
                    .selected_puzzle_solutions()
                    .find(|e| e.slot.solution.as_ref() == Some(key))
            }
        }
    }
}

impl SaveListAction {
    /// 行按钮直接按存档目录判定选中，工具按钮不继承所在行的高亮。
    pub(super) fn selected(&self, state: &SaveState) -> bool {
        match self {
            SelectPuzzle(id) => state.selected_puzzle.as_ref() == Some(id),
            SelectSolution(id) => state.selected_solution.as_ref() == Some(id),
            _ => false,
        }
    }

    /// 点击和执行时都从当前集合复核条目是否存在。
    pub fn is_enabled(&self, state: &SaveState) -> bool {
        match self {
            SelectPuzzle(id) | ToggleFavorite(id) => {
                state.top_level_worlds().any(|e| e.slot.puzzle == *id)
            }
            SelectSolution(id) => state
                .selected_puzzle_solutions()
                .any(|e| e.slot.solution.as_ref() == Some(id)),
            _ => self.access(state, World.selected(state).map(|e| e.kind)) == Some(true),
        }
    }

    /// None 表示隐藏，其余按钮按相同规则决定是否允许点击。
    pub(super) fn access(&self, state: &SaveState, kind: Option<SaveKind>) -> Option<bool> {
        let editable = state.collection.allows_puzzle_editing();
        let free = kind == Some(SaveKind::Free);
        let puzzle = kind == Some(SaveKind::Puzzle);
        let solution = state.selected_solution.is_some();
        match self {
            SelectPuzzle(_) | SelectSolution(_) | ToggleFavorite(_) => Some(true),
            NewPuzzle | NewFree => editable.then_some(true),
            EditSelectedPuzzle => (editable && !free).then_some(puzzle),
            NewSolution => (!free).then_some(puzzle),
            Rename(World) | Delete(World) => editable.then_some(puzzle || free),
            Rename(Solution) | Delete(Solution) => (!free).then_some(solution),
            StartGame => Some(start_disabled_reason(state, kind).is_none()),
            Back => Some(true),
        }
    }
}

/// 开始游戏的可用状态和提示共用同一套选择规则。
pub(super) fn start_disabled_reason(
    state: &SaveState,
    kind: Option<SaveKind>,
) -> Option<&'static str> {
    match kind {
        Some(SaveKind::Free) => None,
        Some(SaveKind::Puzzle) if state.selected_solution.is_some() => None,
        Some(SaveKind::Puzzle) => Some("save.choose_solution_prompt"),
        _ => Some("save.choose_puzzle_prompt"),
    }
}

/// 返回存档最近游玩的相对时间。
pub(super) fn button_meta(locale: &I18n, entry: &SaveEntry, now: u64) -> Option<String> {
    let last_played = entry.last_play_time.map(|last_play_time| {
        let minutes = now.saturating_sub(last_play_time) / 60;
        let (value, key) = match minutes {
            0..60 => (minutes, "save.ago.minutes"),
            60..1440 => (minutes / 60, "save.ago.hours"),
            _ => (minutes / 1440, "save.ago.days"),
        };
        locale.fmt(key, &[("value", &value.to_string())])
    });
    if entry.kind == SaveKind::Solution {
        return last_played;
    }
    Some(last_played.unwrap_or_else(|| "—".to_string()))
}

/// 封面加载和切换世界时只认同一份当前选择。
pub(super) fn cover_slot(state: &SaveState) -> Option<SaveSlot> {
    let world = World.selected(state)?;
    Some(match (&state.selected_solution, world.kind) {
        (Some(solution), SaveKind::Puzzle) => SaveSlot::solution(&world.slot.puzzle, solution),
        _ => world.slot.clone(),
    })
}

/// 根据普通存档或内置关卡集合生成列表标题。
pub fn save_list_title(locale: &I18n, collection: SaveCollection) -> &str {
    locale.t(match collection {
        SaveCollection::User => "save.title.play_solution",
        SaveCollection::Levels => "save.title.levels",
    })
}
