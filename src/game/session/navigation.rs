use bevy::prelude::*;

use crate::game::edit_history::EditHistory;
use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::state::{GameMode, SolutionState, WorldEntryMode};
use crate::game::ui::core::{StartMenuPage, UiNavigation};
use crate::shared::save::SaveState;

use super::busy::SessionBusy;
use super::cover::{DeferredMainMenuExit, PendingMainMenuExit, PendingSnapshot};
use super::messages::ExitToMenu;
use super::world_access::{PlayingWorldParams, SessionStateParams};
use super::world_ops::{
    SaveCurrentWorldResult, exit_to_main_menu, save_current_world,
    save_current_world_invalidate_solutions,
};

#[cfg(not(target_arch = "wasm32"))]
use crate::game::cameras::GameplayViewImage;

/// 收到退出请求：不保存则立刻回菜单；要保存则先亮「保存中」再写档
pub fn handle_exit_to_main_menu(
    mut requests: MessageReader<ExitToMenu>,
    saves: Res<SaveState>,
    mut busy: ResMut<SessionBusy>,
    mut pending_exit: ResMut<PendingMainMenuExit>,
) {
    for request in requests.read() {
        pending_exit.save_list = request
            .open_save_list
            .then(|| (saves.current_collection(), saves.current.clone()));
        if request.save_first {
            *busy = SessionBusy::Saving;
            pending_exit.deferred = Some(DeferredMainMenuExit {
                save_first: true,
                invalidate_solutions: request.invalidate_solutions,
                hold_frames: 2,
            });
        } else {
            // 不保存退出：不显示「保存中」，也不截封面
            pending_exit.deferred = Some(DeferredMainMenuExit {
                save_first: false,
                invalidate_solutions: false,
                hold_frames: 0,
            });
        }
    }
}

/// 消耗延后的退出：可选存档/封面截图，再回主菜单
pub fn process_deferred_main_menu_exit(
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    player: Query<(&FlyCamera, &Transform)>,
    mut next_state: ResMut<NextState<GameMode>>,
    mut pending_exit: ResMut<PendingMainMenuExit>,
    mut edit_history: ResMut<EditHistory>,
    mut busy: ResMut<SessionBusy>,
    #[cfg(not(target_arch = "wasm32"))] view_image: Option<Res<GameplayViewImage>>,
) {
    if let Some(checkpoint) = &pending_exit.checkpoint {
        use crate::shared::persistent_storage::WriteStatus;
        match checkpoint.status() {
            WriteStatus::Pending => return,
            WriteStatus::Failed => {
                pending_exit.checkpoint = None;
                pending_exit.save_list = None;
                *busy = SessionBusy::None;
                return;
            }
            WriteStatus::Committed => {
                pending_exit.checkpoint = None;
                edit_history.clear();
                exit_to_main_menu(&mut playing, &mut session, &mut next_state);
                pending_exit.release_busy_after_menu = true;
                return;
            }
        }
    }
    let Some(mut deferred) = pending_exit.deferred else {
        return;
    };
    if deferred.hold_frames > 0 {
        deferred.hold_frames -= 1;
        pending_exit.deferred = Some(deferred);
        return;
    }
    pending_exit.deferred = None;

    let player_save = player
        .single()
        .ok()
        .map(|(camera, transform)| capture_player_save(camera, transform));
    if deferred.save_first {
        let saved = if deferred.invalidate_solutions {
            save_current_world_invalidate_solutions(
                &playing.world,
                &session.inventory,
                &mut session.save_state,
                &mut session.solution_state,
                &session.simulation,
                player_save,
            )
        } else {
            matches!(
                save_current_world(
                    &playing.world,
                    &session.inventory,
                    &mut session.save_state,
                    &mut session.solution_state,
                    &session.simulation,
                    player_save,
                ),
                SaveCurrentWorldResult::Queued
            )
        };
        if !saved {
            pending_exit.save_list = None;
            *busy = SessionBusy::None;
            return;
        }
        let snapshot = PendingSnapshot::new(session.solution_state.save_checkpoint);
        #[cfg(not(target_arch = "wasm32"))]
        let snapshot = snapshot.with_cover(
            &mut playing.commands,
            session.save_state.current.as_ref(),
            view_image.as_deref(),
        );
        pending_exit.checkpoint = Some(snapshot);
        return;
    }
    edit_history.clear();
    exit_to_main_menu(&mut playing, &mut session, &mut next_state);
    *busy = SessionBusy::None;
}

/// 拆景后回到刚离开的存档或关卡列表，并在存档仍存在时恢复选中项。
pub(super) fn open_requested_save_list(
    mut pending: ResMut<PendingMainMenuExit>,
    mut saves: ResMut<SaveState>,
    mut navigation: ResMut<UiNavigation>,
    mut solution: ResMut<SolutionState>,
) {
    let Some((collection, slot)) = pending.save_list.take() else {
        return;
    };
    if let Some(slot) = slot {
        saves.collection = collection;
        saves.select_puzzle(Some(slot.puzzle));
        saves.select_solution(slot.solution);
        saves.refresh();
    } else {
        saves.set_collection(collection);
    }
    solution.save_list_entry = WorldEntryMode::PlaySolution;
    navigation.show_start_menu(StartMenuPage::SaveList);
}

/// OnExit(Playing) 完成并回到主菜单后再关掉「保存中」
pub fn release_session_busy_after_menu(
    mut pending_exit: ResMut<PendingMainMenuExit>,
    mut busy: ResMut<SessionBusy>,
    mode: Res<State<GameMode>>,
) {
    if !pending_exit.release_busy_after_menu || *mode.get() != GameMode::StartMenu {
        return;
    }
    pending_exit.release_busy_after_menu = false;
    if *busy == SessionBusy::Saving {
        *busy = SessionBusy::None;
    }
}

/// 验证退出目的地跨越游玩界面清理，而且只在这次返回时生效。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::save::{self, SaveCollection, SaveSlot};

    /// 两类存档退出后恢复各自的列表，关卡保留选中的关次。
    #[test]
    fn pause_exit_restores_the_current_saves_list_after_playing_teardown() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<GameMode>()
            .init_resource::<UiNavigation>()
            .init_resource::<SaveState>()
            .init_resource::<SolutionState>()
            .init_resource::<SessionBusy>()
            .init_resource::<PendingMainMenuExit>()
            .add_message::<ExitToMenu>()
            .add_systems(Update, handle_exit_to_main_menu)
            .add_systems(
                OnExit(GameMode::Playing),
                |mut navigation: ResMut<UiNavigation>| navigation.reset_for_start_menu(),
            )
            .add_systems(OnEnter(GameMode::StartMenu), open_requested_save_list);
        app.update();
        assert_eq!(
            app.world().resource::<UiNavigation>().start_menu(),
            StartMenuPage::Main
        );
        let level = crate::shared::levels::LEVELS[1].id;
        let free = save::create_free_from_default_template("pause-navigation-free-test").unwrap();
        let puzzle =
            save::create_puzzle_from_default_template("pause-navigation-puzzle-test").unwrap();
        let design =
            save::save_solution_as(&default(), &puzzle.puzzle, "design", &default(), None).unwrap();
        for (slot, expected) in [
            (
                SaveSlot::solution(level, "missing-pause-navigation-design"),
                SaveCollection::Levels,
            ),
            (free.clone(), SaveCollection::User),
            (puzzle.clone(), SaveCollection::User),
            (design.clone(), SaveCollection::User),
        ] {
            app.world_mut()
                .resource_mut::<NextState<GameMode>>()
                .set(GameMode::Playing);
            app.update();
            app.world_mut().resource_mut::<SaveState>().current = Some(slot.clone());
            crate::game::session::exit_to_save_list_in_world(app.world_mut(), false, false);
            app.update();
            app.world_mut().resource_mut::<SaveState>().current = None;
            app.world_mut()
                .resource_mut::<NextState<GameMode>>()
                .set(GameMode::StartMenu);
            app.update();
            let saves = app.world().resource::<SaveState>();
            assert_eq!(
                app.world().resource::<UiNavigation>().start_menu(),
                StartMenuPage::SaveList
            );
            assert_eq!(saves.collection, expected);
            assert_eq!(saves.selected_puzzle.as_ref(), Some(&slot.puzzle));
            if expected == SaveCollection::User {
                assert_eq!(saves.selected_solution, slot.solution);
            }
            assert!(
                app.world()
                    .resource::<PendingMainMenuExit>()
                    .save_list
                    .is_none()
            );
        }
        assert!(save::delete_save(&free));
        assert!(save::delete_save(&puzzle));
    }
}
