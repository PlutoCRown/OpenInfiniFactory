use crate::shared::i18n::I18n;
use bevy::prelude::*;
use std::collections::HashMap;

use crate::shared::save::{SaveCollection, SaveEntry, SaveKind, SaveState};

use super::types::SaveListAction;

/// 存档列表按钮使用当前集合及选择状态生成视图。
pub struct SaveListViewCtx<'a> {
    save_state: &'a SaveState,
    puzzles: HashMap<&'a str, &'a SaveEntry>,
    solutions: HashMap<&'a str, &'a SaveEntry>,
    pub(super) selected_kind: Option<SaveKind>,
}

impl<'a> SaveListViewCtx<'a> {
    /// 本轮刷新只索引一次条目，按钮共用借用并在绘制结束后释放。
    pub fn new(save_state: &'a SaveState) -> Self {
        let puzzles: HashMap<_, _> = save_state
            .top_level_worlds()
            .map(|entry| (entry.slot.puzzle.as_str(), entry))
            .collect();
        let solutions = save_state
            .selected_puzzle_solutions()
            .filter_map(|entry| Some((entry.slot.solution.as_deref()?, entry)))
            .collect();
        let selected_kind = save_state
            .selected_puzzle
            .as_deref()
            .and_then(|key| puzzles.get(key))
            .map(|entry| entry.kind);
        Self {
            save_state,
            puzzles,
            solutions,
            selected_kind,
        }
    }
}

/// 按钮视图统一描述标签、选择状态、权限和显隐。
pub struct ActionButtonView {
    pub label: String,
    pub kind: Option<String>,
    /// 名字旁灰色相对时间（仅存档行）
    pub meta: Option<String>,
    pub favorite: bool,
    pub enabled: bool,
    pub selected: bool,
    /// 非 None 时强制显隐（Free 选中时隐藏方案/编辑谜题相关按钮）
    pub display: Option<Display>,
}

impl SaveListAction {
    /// 根据存档集合和当前选择生成按钮外观及操作权限。
    pub fn button_view(&self, locale: &I18n, ctx: &SaveListViewCtx<'_>) -> ActionButtonView {
        let entry = match self {
            Self::SelectPuzzle(id) | Self::ToggleFavorite(id) => {
                ctx.puzzles.get(id.as_str()).copied()
            }
            Self::SelectSolution(id) => ctx.solutions.get(id.as_str()).copied(),
            _ => None,
        };
        ActionButtonView {
            label: self.button_label(locale, entry),
            kind: self.button_kind(locale, entry, ctx.save_state.collection),
            meta: if matches!(self, Self::SelectPuzzle(_) | Self::SelectSolution(_)) {
                entry.and_then(|entry| Self::button_meta(locale, entry))
            } else {
                None
            },
            favorite: matches!(self, Self::SelectPuzzle(_)) && entry.is_some_and(|e| e.favorite),
            enabled: self.enabled_for(ctx.save_state, ctx.selected_kind, entry.is_some()),
            selected: self.button_selected(ctx),
            display: self.button_display(
                ctx.selected_kind == Some(SaveKind::Free),
                ctx.save_state.collection,
            ),
        }
    }

    /// 是否可点（不碰 i18n，observer 里也能用）
    pub fn is_enabled(&self, save_state: &SaveState) -> bool {
        let row_exists = match self {
            Self::SelectPuzzle(id) | Self::ToggleFavorite(id) => save_state
                .top_level_worlds()
                .any(|entry| entry.slot.puzzle == *id),
            Self::SelectSolution(id) => save_state
                .selected_puzzle_solutions()
                .any(|entry| entry.slot.solution.as_deref() == Some(id)),
            _ => false,
        };
        self.enabled_for(save_state, selected_top_level_kind(save_state), row_exists)
    }

    /// 让点击校验与按钮外观共用同一组权限规则。
    fn enabled_for(
        &self,
        save_state: &SaveState,
        selected_kind: Option<SaveKind>,
        row_exists: bool,
    ) -> bool {
        if !save_state.collection.allows_puzzle_editing()
            && matches!(
                self,
                Self::NewPuzzle
                    | Self::NewFree
                    | Self::EditSelectedPuzzle
                    | Self::RenameSelectedPuzzle
                    | Self::DeleteSelectedPuzzle
            )
        {
            return false;
        }
        match self {
            Self::SelectPuzzle(_) | Self::SelectSolution(_) | Self::ToggleFavorite(_) => row_exists,
            Self::NewPuzzle | Self::NewFree | Self::Back => true,
            Self::NewSolution => selected_kind == Some(SaveKind::Puzzle),
            Self::EditSelectedPuzzle => selected_kind == Some(SaveKind::Puzzle),
            Self::RenameSelectedPuzzle | Self::DeleteSelectedPuzzle => {
                save_state.selected_puzzle.is_some()
                    && selected_kind
                        .is_some_and(|kind| matches!(kind, SaveKind::Puzzle | SaveKind::Free))
            }
            Self::RenameSelectedSolution | Self::DeleteSelectedSolution => {
                selected_kind != Some(SaveKind::Free) && save_state.selected_solution.is_some()
            }
            Self::StartGame => match selected_kind {
                Some(SaveKind::Free) => save_state.selected_puzzle.is_some(),
                Some(SaveKind::Puzzle) => save_state.selected_solution.is_some(),
                _ => false,
            },
        }
    }

    /// 返回当前动作或存档对应的显示名称。
    fn button_label(&self, locale: &I18n, entry: Option<&SaveEntry>) -> String {
        match self {
            Self::SelectPuzzle(id) | Self::SelectSolution(id) => {
                entry.map(|e| &e.name).unwrap_or(id).clone()
            }
            Self::NewPuzzle => locale.t("button.new_puzzle").to_owned(),
            Self::NewFree => locale.t("button.new_free").to_owned(),
            Self::NewSolution => locale.t("button.new_solution").to_owned(),
            Self::ToggleFavorite(_) => String::new(),
            Self::EditSelectedPuzzle => locale.t("button.edit_puzzle").to_owned(),
            Self::RenameSelectedPuzzle | Self::RenameSelectedSolution => String::new(),
            Self::DeleteSelectedPuzzle | Self::DeleteSelectedSolution => String::new(),
            Self::StartGame => locale.t("button.start_game").to_owned(),
            Self::Back => locale.t("button.back").to_owned(),
        }
    }

    /// 返回存档最近游玩的相对时间。
    fn button_meta(locale: &I18n, entry: &SaveEntry) -> Option<String> {
        let last_played = entry.last_play_time.map(|last_play_time| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(last_play_time);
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

    /// 在内置集合中将谜题显示为关卡，其余集合保留存档种类。
    fn button_kind(
        &self,
        locale: &I18n,
        entry: Option<&SaveEntry>,
        collection: SaveCollection,
    ) -> Option<String> {
        let entry = entry?;
        let key = match self {
            Self::SelectPuzzle(_) => match entry.kind {
                SaveKind::Puzzle if collection == SaveCollection::Levels => "save.kind.level",
                SaveKind::Puzzle => "save.kind.puzzle",
                SaveKind::Free => "save.kind.free",
                SaveKind::Solution => "save.kind.solution",
            },
            Self::SelectSolution(_) if entry.completed => "level.completed",
            _ => return None,
        };
        Some(locale.t(key).to_owned())
    }

    /// 返回存档行或方案卡片是否选中。
    fn button_selected(&self, ctx: &SaveListViewCtx<'_>) -> bool {
        match self {
            Self::SelectPuzzle(storage) => {
                ctx.save_state.selected_puzzle.as_deref() == Some(storage.as_str())
            }
            Self::SelectSolution(storage) => {
                ctx.save_state.selected_solution.as_deref() == Some(storage.as_str())
            }
            _ => false,
        }
    }

    /// 关卡隐藏谜题管理操作，自由世界隐藏方案相关操作。
    fn button_display(&self, free_selected: bool, collection: SaveCollection) -> Option<Display> {
        if !collection.allows_puzzle_editing()
            && matches!(
                self,
                Self::NewPuzzle
                    | Self::NewFree
                    | Self::EditSelectedPuzzle
                    | Self::RenameSelectedPuzzle
                    | Self::DeleteSelectedPuzzle
            )
        {
            return Some(Display::None);
        }
        match self {
            Self::EditSelectedPuzzle
            | Self::RenameSelectedSolution
            | Self::DeleteSelectedSolution
            | Self::NewSolution => free_selected.then_some(Display::None),
            _ => None,
        }
    }
}

/// 当前选中顶层世界的种类
pub fn selected_top_level_kind(save_state: &SaveState) -> Option<SaveKind> {
    let name = save_state.selected_puzzle.as_deref()?;
    save_state
        .top_level_worlds()
        .find(|entry| entry.slot.puzzle == name)
        .map(|entry| entry.kind)
}

/// 按当前集合的顺序生成左侧列表行。
pub fn save_list_puzzle_rows(
    save_state: &SaveState,
    filter: super::types::ArchiveFilter,
) -> Vec<String> {
    save_state
        .top_level_worlds()
        .filter(|entry| filter.includes(entry))
        .map(|entry| entry.slot.puzzle.clone())
        .collect()
}

/// 根据普通存档或内置关卡集合生成列表标题。
pub fn save_list_title(locale: &I18n, collection: SaveCollection) -> String {
    locale
        .t(match collection {
            SaveCollection::User => "save.title.play_solution",
            SaveCollection::Levels => "save.title.levels",
        })
        .to_owned()
}

/// 验证关卡集合的谜题权限和玩家方案权限彼此独立。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::save::{SaveEntry, SaveSlot};

    /// 构建一关及其玩家方案，不读取或修改持久化存档。
    fn level_state() -> SaveState {
        let mut state = SaveState::default();
        state.collection = SaveCollection::Levels;
        state.entries = [
            SaveSlot::puzzle("level-test"),
            SaveSlot::solution("level-test", "my-solution"),
        ]
        .into_iter()
        .map(|slot| SaveEntry {
            kind: slot.kind(),
            name: slot.storage_path(),
            slot,
            created_at: None,
            updated_at: None,
            last_play_time: None,
            favorite: false,
            completed: false,
        })
        .collect();
        state.select_puzzle(Some("level-test".into()));
        state.select_solution(Some("my-solution".into()));
        state
    }

    /// 条目原地更新或跨谜题同名时，下一轮绘制和点击校验应读取当前选择。
    #[test]
    fn solution_views_follow_live_entries_and_selection() {
        let mut state = level_state();
        let id = "my-solution";
        let mut other = state.entries[1].clone();
        other.slot = SaveSlot::solution("another", id);
        other.name = "other".into();
        state.entries.push(other);
        state.entries[1].completed = true;
        assert!(SaveListViewCtx::new(&state).solutions[id].completed);
        state.select_puzzle(Some("another".into()));
        assert_eq!(SaveListViewCtx::new(&state).solutions[id].name, "other");
        state.entries.pop();
        assert!(!SaveListAction::SelectSolution(id.into()).is_enabled(&state));
        assert!(SaveListViewCtx::new(&state).solutions.is_empty());
    }

    /// 关卡谜题的管理按钮不可见且不可执行，方案仍能新建、管理和开始游玩。
    #[test]
    fn level_puzzles_are_read_only_while_solutions_remain_editable() {
        let state = level_state();
        for action in [
            SaveListAction::NewPuzzle,
            SaveListAction::NewFree,
            SaveListAction::EditSelectedPuzzle,
            SaveListAction::RenameSelectedPuzzle,
            SaveListAction::DeleteSelectedPuzzle,
        ] {
            assert!(!action.is_enabled(&state), "{action:?}");
            assert_eq!(
                action.button_display(false, SaveCollection::Levels),
                Some(Display::None),
                "{action:?}"
            );
        }
        for action in [
            SaveListAction::NewSolution,
            SaveListAction::RenameSelectedSolution,
            SaveListAction::DeleteSelectedSolution,
            SaveListAction::StartGame,
        ] {
            assert!(action.is_enabled(&state), "{action:?}");
            assert_ne!(
                action.button_display(false, SaveCollection::Levels),
                Some(Display::None),
                "{action:?}"
            );
        }
    }
}
