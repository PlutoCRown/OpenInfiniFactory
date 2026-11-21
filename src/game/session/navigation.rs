use bevy::prelude::*;

use crate::game::edit_history::EditHistory;
use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::state::GameMode;

use super::busy::SessionBusy;
#[cfg(not(target_arch = "wasm32"))]
use super::cover::{CoverScreenshotComplete, begin_cover_capture};
use super::cover::{DeferredMainMenuExit, PendingMainMenuExit, should_capture_cover};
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
    mut busy: ResMut<SessionBusy>,
    mut pending_exit: ResMut<PendingMainMenuExit>,
) {
    for request in requests.read() {
        pending_exit.open_level_list = request.open_level_list;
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
    if pending_exit.waiting_cover {
        return;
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
                SaveCurrentWorldResult::Saved
            )
        };
        if !saved {
            pending_exit.open_level_list = false;
            *busy = SessionBusy::None;
            return;
        }
        // 封面只在本次真正写档后更新；不保存退出沿用磁盘上的旧封面
        if should_capture_cover(session.save_state.current.as_ref()) {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(view_image) = view_image.as_ref() {
                begin_cover_capture(
                    &mut playing.commands,
                    session.save_state.current.as_ref().unwrap(),
                    view_image,
                );
                pending_exit.waiting_cover = true;
                *busy = SessionBusy::Saving;
                return;
            }
        }
    }
    edit_history.clear();
    exit_to_main_menu(&mut playing, &mut session, &mut next_state);
    if deferred.save_first {
        // OnExit(Playing) 拆景在下一帧；等回 StartMenu 后再清 busy
        pending_exit.release_busy_after_menu = true;
    } else {
        *busy = SessionBusy::None;
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn finish_pending_main_menu_exit(
    mut complete: MessageReader<CoverScreenshotComplete>,
    mut playing: PlayingWorldParams,
    mut session: SessionStateParams,
    mut next_state: ResMut<NextState<GameMode>>,
    mut pending_exit: ResMut<PendingMainMenuExit>,
    mut edit_history: ResMut<EditHistory>,
) {
    if !pending_exit.waiting_cover {
        return;
    }
    for _ in complete.read() {
        pending_exit.waiting_cover = false;
        edit_history.clear();
        exit_to_main_menu(&mut playing, &mut session, &mut next_state);
        pending_exit.release_busy_after_menu = true;
    }
}

/// 游玩界面清理完毕后，消费退出请求中的关卡列表目的地。
pub(super) fn open_requested_level_list(
    mut pending: ResMut<PendingMainMenuExit>,
    mut commands: Commands,
) {
    if std::mem::take(&mut pending.open_level_list) {
        commands.run_system_cached(crate::game::ui::features::start_menu::open_level_list);
    }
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
    use crate::game::state::SolutionState;
    use crate::game::ui::core::{StartMenuPage, UiNavigation};
    use crate::shared::save::{SaveCollection, SaveState};

    /// 初次启动打开首页，暂停退出在拆景后进入关卡集合，随后仍能正常返回首页。
    #[test]
    fn pause_exit_opens_level_list_after_playing_teardown() {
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
            .add_systems(OnEnter(GameMode::StartMenu), open_requested_level_list);
        app.update();
        assert_eq!(
            app.world().resource::<UiNavigation>().start_menu(),
            StartMenuPage::Main
        );
        app.world_mut()
            .resource_mut::<NextState<GameMode>>()
            .set(GameMode::Playing);
        app.update();
        crate::game::session::exit_to_level_list_in_world(app.world_mut(), false, false);
        app.update();
        app.world_mut()
            .resource_mut::<NextState<GameMode>>()
            .set(GameMode::StartMenu);
        app.update();
        assert_eq!(
            app.world().resource::<UiNavigation>().start_menu(),
            StartMenuPage::SaveList
        );
        assert_eq!(
            app.world().resource::<SaveState>().collection,
            SaveCollection::Levels
        );
        assert!(
            !app.world()
                .resource::<PendingMainMenuExit>()
                .open_level_list
        );
    }
}
