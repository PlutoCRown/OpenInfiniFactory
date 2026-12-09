use crate::shared::i18n::I18n;
use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;

use crate::game::session::{LoadWorld, SessionBusy, SessionBusyCover};
use crate::game::state::{GameMode, WorldEntryMode};
use crate::game::ui::core::host::{UiAction, UiInstanceId};
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::core::{StartMenuPage, UiNavigation};
use crate::game::ui::types::{SaveListCoverImage, SaveListRenderState};
use crate::shared::save::{SaveKind, SaveSlot, SaveState, toggle_save_favorite};

use super::confirm::open_delete_confirm;
use super::prompt::{
    open_new_free_prompt, open_new_puzzle_prompt, open_rename_puzzle_prompt,
    open_rename_solution_prompt,
};
use super::types::SaveListAction;
use super::view::selected_top_level_kind;

/// 将可用的存档列表点击转换为业务动作。
pub fn emit_save_list_actions(
    mut click: On<PointerClick>,
    mode: Res<State<GameMode>>,
    navigation: Res<UiNavigation>,
    save_state: Res<SaveState>,
    busy: Res<SessionBusy>,
    mut writer: MessageWriter<UiAction<SaveListAction>>,
    actions: Query<&SaveListAction>,
    tools: Query<&super::types::SolutionTool>,
) {
    if busy.is_busy()
        || navigation.modal().is_some()
        || !primary_click(&mut click)
        || *mode.get() != GameMode::StartMenu
        || navigation.start_menu() != StartMenuPage::SaveList
    {
        return;
    }
    if let Ok(tool) = tools.get(click.entity) {
        click.propagate(false);
        let select = SaveListAction::SelectSolution(tool.0.clone());
        if select.is_enabled(&save_state) {
            for kind in [select, tool.1.clone()] {
                writer.write(UiAction {
                    instance: UiInstanceId::SAVE_LIST,
                    kind,
                });
            }
        }
        return;
    }
    let Ok(action) = actions.get(click.entity).cloned() else {
        return;
    };
    if !action.is_enabled(&save_state) || (action == SaveListAction::NewSolution && click.count > 1)
    {
        return;
    }
    click.propagate(false);
    writer.write(UiAction {
        instance: UiInstanceId::SAVE_LIST,
        kind: action.clone(),
    });
    // 方案卡双击：选中后直接开始游戏
    if click.count >= 2 {
        if let SaveListAction::SelectSolution(storage) = &action {
            if save_state
                .selected_puzzle_solutions()
                .any(|entry| entry.slot.solution.as_deref() == Some(storage.as_str()))
            {
                writer.write(UiAction {
                    instance: UiInstanceId::SAVE_LIST,
                    kind: SaveListAction::StartGame,
                });
            }
        }
    }
}

/// 分发存档列表操作，并在执行前再次校验当前集合权限。
pub fn dispatch_save_list_actions(
    mut commands: Commands,
    locale: Res<I18n>,
    mut actions: MessageReader<UiAction<SaveListAction>>,
    mut navigation: ResMut<UiNavigation>,
    mut save_state: ResMut<SaveState>,
    mut busy_cover: ResMut<SessionBusyCover>,
    busy: Res<SessionBusy>,
    render_state: Res<SaveListRenderState>,
    mut load_requests: MessageWriter<LoadWorld>,
    cover_images: Query<(&ImageNode, &Node), With<SaveListCoverImage>>,
) {
    if busy.is_busy() {
        return;
    }
    for action in actions.read() {
        if action.instance != UiInstanceId::SAVE_LIST {
            continue;
        }
        let action = action.kind.clone();
        if !action.is_enabled(&save_state) {
            continue;
        }
        match action {
            SaveListAction::NewPuzzle => open_new_puzzle_prompt(&locale, &mut commands),
            SaveListAction::NewFree => open_new_free_prompt(&locale, &mut commands),
            SaveListAction::NewSolution => {
                if let Some(puzzle) = save_state.selected_puzzle.clone() {
                    commands.queue(move |world: &mut World| {
                        crate::game::session::create_new_solution_in_world(world, puzzle);
                    });
                }
            }
            SaveListAction::Back => {
                navigation.show_start_menu(StartMenuPage::Main);
            }
            SaveListAction::SelectPuzzle(storage) => {
                if save_state
                    .top_level_worlds()
                    .any(|entry| entry.slot.puzzle == storage)
                {
                    save_state.select_puzzle(Some(storage));
                }
            }
            SaveListAction::SelectSolution(storage) => {
                if save_state
                    .selected_puzzle_solutions()
                    .any(|entry| entry.slot.solution.as_deref() == Some(storage.as_str()))
                {
                    save_state.select_solution(Some(storage));
                }
            }
            SaveListAction::ToggleFavorite(storage) => {
                let Some(slot) = save_state
                    .top_level_worlds()
                    .find(|entry| entry.slot.puzzle == storage)
                    .map(|entry| entry.slot.clone())
                else {
                    continue;
                };
                if toggle_save_favorite(&slot) {
                    save_state.refresh();
                    select_visible_archive(&mut save_state, render_state.filter);
                }
            }
            SaveListAction::EditSelectedPuzzle => {
                let Some(puzzle) = save_state.selected_puzzle.clone() else {
                    continue;
                };
                if selected_top_level_kind(&save_state) != Some(SaveKind::Puzzle) {
                    continue;
                }
                capture_busy_cover(&cover_images, &render_state, &save_state, &mut busy_cover);
                load_requests.write(LoadWorld {
                    slot: SaveSlot::puzzle(puzzle),
                    entry: WorldEntryMode::EditPuzzle,
                });
            }
            SaveListAction::RenameSelectedPuzzle => {
                let Some(puzzle) = save_state.selected_puzzle.clone() else {
                    continue;
                };
                let Some(entry) = save_state
                    .top_level_worlds()
                    .find(|entry| entry.slot.puzzle == puzzle)
                    .map(|entry| (*entry).clone())
                else {
                    continue;
                };
                open_rename_puzzle_prompt(&mut commands, entry.slot.clone(), entry.name);
            }
            SaveListAction::DeleteSelectedPuzzle => {
                let Some(puzzle) = save_state.selected_puzzle.clone() else {
                    continue;
                };
                let Some(kind) = selected_top_level_kind(&save_state) else {
                    continue;
                };
                let slot = match kind {
                    SaveKind::Puzzle => SaveSlot::puzzle(puzzle),
                    SaveKind::Free => SaveSlot::free(puzzle),
                    SaveKind::Solution => continue,
                };
                open_delete_confirm(&locale, &mut commands, slot);
            }
            SaveListAction::RenameSelectedSolution => {
                let Some(puzzle) = save_state.selected_puzzle.clone() else {
                    continue;
                };
                let Some(solution) = save_state.selected_solution.clone() else {
                    continue;
                };
                let Some(entry) = save_state
                    .selected_puzzle_solutions()
                    .find(|entry| entry.slot.solution.as_deref() == Some(solution.as_str()))
                    .cloned()
                else {
                    continue;
                };
                if entry.slot.puzzle != puzzle {
                    continue;
                }
                open_rename_solution_prompt(&mut commands, entry.slot, entry.name);
            }
            SaveListAction::DeleteSelectedSolution => {
                let Some(puzzle) = save_state.selected_puzzle.clone() else {
                    continue;
                };
                let Some(solution) = save_state.selected_solution.clone() else {
                    continue;
                };
                if save_state
                    .selected_puzzle_solutions()
                    .any(|entry| entry.slot.solution.as_deref() == Some(solution.as_str()))
                {
                    open_delete_confirm(
                        &locale,
                        &mut commands,
                        SaveSlot::solution(puzzle, solution),
                    );
                }
            }
            SaveListAction::StartGame => {
                let Some(name) = save_state.selected_puzzle.clone() else {
                    continue;
                };
                match selected_top_level_kind(&save_state) {
                    Some(SaveKind::Free) => {
                        capture_busy_cover(
                            &cover_images,
                            &render_state,
                            &save_state,
                            &mut busy_cover,
                        );
                        load_requests.write(LoadWorld {
                            slot: SaveSlot::free(name),
                            entry: WorldEntryMode::Free,
                        });
                    }
                    Some(SaveKind::Puzzle) => {
                        let Some(solution) = save_state.selected_solution.clone() else {
                            continue;
                        };
                        if !save_state
                            .selected_puzzle_solutions()
                            .any(|entry| entry.slot.solution.as_deref() == Some(solution.as_str()))
                        {
                            continue;
                        }
                        capture_busy_cover(
                            &cover_images,
                            &render_state,
                            &save_state,
                            &mut busy_cover,
                        );
                        load_requests.write(LoadWorld {
                            slot: SaveSlot::solution(name, solution),
                            entry: WorldEntryMode::PlaySolution,
                        });
                    }
                    _ => continue,
                }
            }
        }
    }
}

/// 把存档列表当前封面接到加载遮罩（仅当封面已对上当前选中）
fn capture_busy_cover(
    cover_images: &Query<(&ImageNode, &Node), With<SaveListCoverImage>>,
    render_state: &SaveListRenderState,
    save_state: &SaveState,
    busy_cover: &mut SessionBusyCover,
) {
    let expected = match selected_top_level_kind(save_state) {
        Some(SaveKind::Free) => save_state
            .selected_puzzle
            .as_ref()
            .map(|name| SaveSlot::free(name.clone()).storage_path()),
        Some(SaveKind::Puzzle) => {
            if let Some(solution) = save_state.selected_solution.as_ref() {
                save_state.selected_puzzle.as_ref().map(|puzzle| {
                    SaveSlot::solution(puzzle.clone(), solution.clone()).storage_path()
                })
            } else {
                save_state
                    .selected_puzzle
                    .as_ref()
                    .map(|puzzle| SaveSlot::puzzle(puzzle.clone()).storage_path())
            }
        }
        _ => None,
    };
    let Some(expected) = expected else {
        busy_cover.clear();
        return;
    };
    if render_state.cover_key.as_deref() != Some(expected.as_str()) {
        busy_cover.clear();
        return;
    }
    busy_cover.image = cover_images
        .iter()
        .find(|(_, node)| node.display != Display::None)
        .map(|(image, _)| image.image.clone());
}

/// 按存档类型或收藏状态筛选，预览始终指向当前可见的存档。
pub(super) fn filter_archive(
    mut click: On<PointerClick>,
    navigation: Res<UiNavigation>,
    busy: Res<SessionBusy>,
    mut state: ResMut<SaveState>,
    mut render: ResMut<SaveListRenderState>,
    mut tabs: Query<(
        &super::types::ArchiveFilter,
        &mut crate::game::ui::components::ButtonSkin,
    )>,
) {
    if busy.is_busy() || navigation.modal().is_some() || !primary_click(&mut click) {
        return;
    }
    let Ok((&filter, _)) = tabs.get(click.entity) else {
        return;
    };
    click.propagate(false);
    render.filter = filter;
    render.paint_buttons = true;
    for (tab, mut skin) in &mut tabs {
        skin.selected = *tab == filter;
    }
    select_visible_archive(&mut state, filter);
}

/// 保留筛选后仍可见的选择，必要时选中列表第一项。
fn select_visible_archive(state: &mut SaveState, filter: super::types::ArchiveFilter) {
    let mut visible = state
        .top_level_worlds()
        .filter(|entry| filter.includes(entry))
        .map(|entry| entry.slot.puzzle.clone());
    let first = visible.next();
    let keep = first == state.selected_puzzle
        || visible.any(|key| Some(&key) == state.selected_puzzle.as_ref());
    drop(visible);
    if !keep {
        state.select_puzzle(first);
    }
}
