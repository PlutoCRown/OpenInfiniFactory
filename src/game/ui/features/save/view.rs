use bevy::prelude::*;

use crate::game::ui::access::i18n;
use crate::shared::save::{SaveCollection, SaveKind, SaveState};

use super::types::SaveListAction;

/// 存档列表按钮使用当前集合及选择状态生成视图。
pub struct SaveListViewCtx<'a> {
    pub save_state: &'a SaveState,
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
    pub fn button_view(&self, ctx: &SaveListViewCtx<'_>) -> ActionButtonView {
        let free_selected = selected_is_free(ctx.save_state);
        ActionButtonView {
            label: self.button_label(ctx),
            kind: self.button_kind(ctx),
            meta: self.button_meta(ctx),
            favorite: self.button_favorite(ctx),
            enabled: self.is_enabled(ctx.save_state),
            selected: self.button_selected(ctx),
            display: self.button_display(free_selected, ctx.save_state.collection),
        }
    }

    /// 是否可点（不碰 i18n，observer 里也能用）
    pub fn is_enabled(&self, save_state: &SaveState) -> bool {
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
            Self::SelectPuzzle(storage) => save_state
                .top_level_worlds()
                .any(|entry| entry.slot.puzzle == *storage),
            Self::SelectSolution(storage) => save_state
                .selected_puzzle_solutions()
                .iter()
                .any(|entry| entry.slot.solution.as_deref() == Some(storage.as_str())),
            Self::NewPuzzle | Self::NewFree | Self::Back => true,
            Self::NewSolution => selected_top_level_kind(save_state) == Some(SaveKind::Puzzle),
            Self::ToggleFavorite(storage) => save_state
                .top_level_worlds()
                .any(|entry| entry.slot.puzzle == *storage),
            Self::EditSelectedPuzzle => {
                selected_top_level_kind(save_state) == Some(SaveKind::Puzzle)
            }
            Self::RenameSelectedPuzzle | Self::DeleteSelectedPuzzle => {
                save_state.selected_puzzle.is_some()
                    && selected_top_level_kind(save_state)
                        .is_some_and(|kind| matches!(kind, SaveKind::Puzzle | SaveKind::Free))
            }
            Self::RenameSelectedSolution | Self::DeleteSelectedSolution => {
                !selected_is_free(save_state) && save_state.selected_solution.is_some()
            }
            Self::StartGame => match selected_top_level_kind(save_state) {
                Some(SaveKind::Free) => save_state.selected_puzzle.is_some(),
                Some(SaveKind::Puzzle) => save_state.selected_solution.is_some(),
                _ => false,
            },
        }
    }

    /// 返回当前动作或存档对应的显示名称。
    fn button_label(&self, ctx: &SaveListViewCtx<'_>) -> String {
        let save_state = ctx.save_state;
        match self {
            Self::SelectPuzzle(storage) => save_state
                .top_level_worlds()
                .find(|entry| entry.slot.puzzle == *storage)
                .map(|entry| entry.name.clone())
                .unwrap_or_else(|| storage.to_string()),
            Self::SelectSolution(storage) => solution_display_name(save_state, storage),
            Self::NewPuzzle => i18n.t("button.new_puzzle"),
            Self::NewFree => i18n.t("button.new_free"),
            Self::NewSolution => i18n.t("button.new_solution"),
            Self::ToggleFavorite(_) => String::new(),
            Self::EditSelectedPuzzle => i18n.t("button.edit_puzzle"),
            Self::RenameSelectedPuzzle | Self::RenameSelectedSolution => String::new(),
            Self::DeleteSelectedPuzzle | Self::DeleteSelectedSolution => String::new(),
            Self::StartGame => i18n.t("button.start_game"),
            Self::Back => i18n.t("button.back"),
        }
    }

    /// 返回存档最近游玩的相对时间。
    fn button_meta(&self, ctx: &SaveListViewCtx<'_>) -> Option<String> {
        let entry = match self {
            Self::SelectPuzzle(storage) => ctx
                .save_state
                .top_level_worlds()
                .find(|entry| entry.slot.puzzle == *storage),
            Self::SelectSolution(storage) => ctx
                .save_state
                .selected_puzzle_solutions()
                .iter()
                .find(|entry| entry.slot.solution.as_deref() == Some(storage.as_str())),
            _ => None,
        }?;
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
            i18n.fmt(key, &[("value", &value.to_string())])
        });
        if entry.kind == SaveKind::Solution {
            return last_played;
        }
        Some(last_played.unwrap_or_else(|| "—".to_string()))
    }

    /// 在内置集合中将谜题显示为关卡，其余集合保留存档种类。
    fn button_kind(&self, ctx: &SaveListViewCtx<'_>) -> Option<String> {
        match self {
            Self::SelectPuzzle(storage) => {
                let entry = ctx
                    .save_state
                    .top_level_worlds()
                    .find(|entry| entry.slot.puzzle == *storage)?;
                let kind_key = match entry.kind {
                    SaveKind::Puzzle if ctx.save_state.collection == SaveCollection::Levels => {
                        "save.kind.level"
                    }
                    SaveKind::Puzzle => "save.kind.puzzle",
                    SaveKind::Free => "save.kind.free",
                    SaveKind::Solution => "save.kind.solution",
                };
                Some(i18n.t(kind_key))
            }
            Self::SelectSolution(storage) => ctx
                .save_state
                .selected_puzzle_solutions()
                .iter()
                .find(|entry| entry.slot.solution.as_deref() == Some(storage) && entry.completed)
                .map(|_| i18n.t("level.completed")),
            _ => None,
        }
    }

    /// 返回存档行的收藏状态。
    fn button_favorite(&self, ctx: &SaveListViewCtx<'_>) -> bool {
        match self {
            Self::SelectPuzzle(storage) => ctx
                .save_state
                .top_level_worlds()
                .find(|entry| entry.slot.puzzle == *storage)
                .is_some_and(|entry| entry.favorite),
            _ => false,
        }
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

/// 判断选中存档是否为自由世界。
fn selected_is_free(save_state: &SaveState) -> bool {
    selected_top_level_kind(save_state) == Some(SaveKind::Free)
}

/// 将方案存储标识转换成玩家设置的显示名称。
fn solution_display_name(save_state: &SaveState, storage: &str) -> String {
    save_state
        .selected_puzzle_solutions()
        .iter()
        .find(|entry| entry.slot.solution.as_deref() == Some(storage))
        .map(|entry| entry.name.clone())
        .unwrap_or_else(|| storage.to_string())
}

/// 按当前集合的顺序生成左侧列表行。
pub fn save_list_puzzle_rows(save_state: &SaveState) -> Vec<String> {
    save_state
        .top_level_worlds()
        .map(|entry| entry.slot.puzzle.clone())
        .collect()
}

/// 根据普通存档或内置关卡集合生成列表标题。
pub fn save_list_title(collection: SaveCollection) -> String {
    i18n.t(match collection {
        SaveCollection::User => "save.title.play_solution",
        SaveCollection::Levels => "save.title.levels",
    })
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
