use crate::shared::i18n::I18n;
use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;

use crate::game::session::{LoadWorld, SessionBusy, SessionBusyCover};
use crate::game::state::{GameMode, WorldEntryMode};
use crate::game::ui::components::ButtonSkin;
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::core::{StartMenuPage, UiNavigation};
use crate::shared::save::{SaveKind, SaveState, toggle_save_favorite};

use super::confirm::open_delete_confirm;
use super::prompt::{open_new_free_prompt, open_new_puzzle_prompt, open_rename_prompt};
use super::types::{SaveListAction::*, *};

/// 将可用的存档列表点击转换为业务动作。
pub fn emit_save_list_actions(
    mut click: On<PointerClick>,
    mode: Res<State<GameMode>>,
    navigation: Res<UiNavigation>,
    mut save_state: ResMut<SaveState>,
    mut render: ResMut<SaveListRenderState>,
    mut tabs: Query<(&ArchiveFilter, &mut ButtonSkin)>,
    busy: Res<SessionBusy>,
    mut writer: MessageWriter<SaveListAction>,
    actions: Query<&SaveListAction>,
    tools: Query<&SolutionTool>,
) {
    if busy.is_busy()
        || navigation.modal().is_some()
        || !primary_click(&mut click)
        || *mode.get() != GameMode::StartMenu
        || navigation.start_menu() != StartMenuPage::SaveList
    {
        return;
    }
    if let Ok((&filter, _)) = tabs.get(click.entity) {
        click.propagate(false);
        render.filter = filter;
        render.paint_buttons = true;
        for (tab, mut skin) in &mut tabs {
            skin.selected = *tab == filter;
        }
        select_visible_archive(&mut save_state, filter);
        return;
    }
    let (action, follow_up) = if let Ok(tool) = tools.get(click.entity) {
        click.propagate(false);
        (SelectSolution(tool.0.clone()), Some(tool.1.clone()))
    } else {
        let Ok(action) = actions.get(click.entity) else {
            return;
        };
        if *action == NewSolution && click.count > 1 {
            return;
        }
        // 双击方案或自由世界时先选中该行，再沿用“开始游戏”的加载流程。
        let start = click.count >= 2
            && match action {
                SelectSolution(_) => true,
                SelectPuzzle(id) => save_state
                    .top_level_worlds()
                    .any(|entry| entry.slot.puzzle == *id && entry.kind == SaveKind::Free),
                _ => false,
            };
        (action.clone(), start.then_some(StartGame))
    };
    if !action.is_enabled(&save_state) {
        return;
    }
    click.propagate(false);
    writer.write_batch(std::iter::once(action).chain(follow_up));
}

/// 分发存档列表操作，并在执行前再次校验当前集合权限。
pub fn dispatch_save_list_actions(
    mut commands: Commands,
    locale: Res<I18n>,
    mut actions: MessageReader<SaveListAction>,
    mut navigation: ResMut<UiNavigation>,
    mut save_state: ResMut<SaveState>,
    mut busy_cover: ResMut<SessionBusyCover>,
    busy: Res<SessionBusy>,
    render_state: Res<SaveListRenderState>,
    mut load_requests: MessageWriter<LoadWorld>,
) {
    if busy.is_busy() {
        return;
    }
    for action in actions.read().cloned() {
        if !action.is_enabled(&save_state) {
            continue;
        }
        match action {
            NewPuzzle => open_new_puzzle_prompt(&locale, &mut commands),
            NewFree => open_new_free_prompt(&locale, &mut commands),
            NewSolution => {
                if let Some(puzzle) = save_state.selected_puzzle.clone() {
                    commands.queue(move |world: &mut World| {
                        crate::game::session::create_new_solution_in_world(world, puzzle);
                    });
                }
            }
            Back => {
                navigation.show_start_menu(StartMenuPage::Main);
            }
            SelectPuzzle(storage) => save_state.select_puzzle(Some(storage)),
            SelectSolution(storage) => save_state.select_solution(Some(storage)),
            ToggleFavorite(storage) => {
                let toggled = save_state
                    .top_level_worlds()
                    .find(|entry| entry.slot.puzzle == storage)
                    .is_some_and(|entry| toggle_save_favorite(&entry.slot));
                if toggled {
                    save_state.refresh();
                    select_visible_archive(&mut save_state, render_state.filter);
                }
            }
            StartGame | EditSelectedPuzzle => {
                let Some(world) = SaveTarget::World.selected(&save_state) else {
                    continue;
                };
                let (entry, slot) = if action == EditSelectedPuzzle {
                    (WorldEntryMode::EditPuzzle, world.slot.clone())
                } else if world.kind == SaveKind::Free {
                    (WorldEntryMode::Free, world.slot.clone())
                } else {
                    let Some(solution) = SaveTarget::Solution.selected(&save_state) else {
                        continue;
                    };
                    (WorldEntryMode::PlaySolution, solution.slot.clone())
                };
                // 同一帧连续选择并启动时不沿用上一条目的图片。
                busy_cover.image = render_state
                    .cover_image
                    .clone()
                    .filter(|_| render_state.cover_slot == super::view::cover_slot(&save_state));
                load_requests.write(LoadWorld { slot, entry });
            }
            Rename(target) | Delete(target) => {
                let Some(entry) = target.selected(&save_state) else {
                    continue;
                };
                if matches!(action, Rename(_)) {
                    open_rename_prompt(&mut commands, entry.slot.clone(), entry.name.clone());
                } else {
                    open_delete_confirm(&locale, &mut commands, entry.slot.clone());
                }
            }
        }
    }
}

/// 保留筛选后仍可见的选择，必要时选中列表第一项。
fn select_visible_archive(state: &mut SaveState, filter: ArchiveFilter) {
    let mut visible = filter.worlds(state).map(|entry| &entry.slot.puzzle);
    let first = visible.next().cloned();
    let keep = first == state.selected_puzzle
        || visible.any(|key| Some(key) == state.selected_puzzle.as_ref());
    drop(visible);
    if !keep {
        state.select_puzzle(first);
    }
}
