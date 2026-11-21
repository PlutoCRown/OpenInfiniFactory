/// 关卡资源注册范围与存档解析顺序。
mod block_packs;
mod busy;
mod cover;
mod dispatch;
mod load;
mod messages;
mod navigation;
mod save;
mod solution;
mod world_access;
mod world_ops;

pub use busy::{SessionBusy, SessionBusyCover};
pub use dispatch::{
    create_new_free_in_world, create_new_puzzle_in_world, create_new_solution_in_world,
    exit_to_main_menu, exit_to_save_list_in_world, export_as_puzzle_in_world, load_world,
    puzzle_save_needs_confirm, reset_solution_in_world, save_current_world,
    save_current_world_in_world, save_current_world_invalidate_in_world,
    save_current_world_invalidate_resources, save_current_world_resources,
    save_world_as_new_puzzle_in_world, switch_to_edit_mode_in_world,
};
pub use messages::{BeginSolutionPlay, LoadWorld};
pub use world_access::{EditableWorldParams, PlayingWorldParams, SessionStateParams};
pub use world_ops::SaveCurrentWorldResult;

use cover::PendingMainMenuExit;
#[cfg(not(target_arch = "wasm32"))]
use cover::{CoverScreenshotComplete, on_screenshot_saved_for_exit};

use bevy::prelude::*;

use crate::game::cameras::GameplayViewImage;
use crate::game::schedule::GameSet;
use crate::game::simulation::structure_state::StructureState;
use crate::game::ui::PlayingUiRoot;
use crate::game::ui::core::UiMountState;
use crate::game::ui::core::UiNavigation;
use crate::game::ui::core::host::{PlayingUiRootEntity, UiHost};
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::{
    BlockIconRenderRoot, GameplayScene, WorldRenderAssets, teardown_playing_scene,
};

use load::{
    PendingWorldLoad, handle_create_new_free, handle_create_new_puzzle, handle_create_new_solution,
    handle_load_world, poll_pending_world_load, release_session_busy_after_playing,
};
use messages::{
    CreateNewFree, CreateNewPuzzle, CreateNewSolution, ExitToMenu, ExportAsPuzzle, ResetSolution,
    SaveCurrentWorld, SaveCurrentWorldInvalidateSolutions, SaveWorldAsNewPuzzle, SwitchToEditMode,
};
use navigation::{
    handle_exit_to_main_menu, process_deferred_main_menu_exit, release_session_busy_after_menu,
};
#[cfg(not(target_arch = "wasm32"))]
use save::on_save_cover_captured;
use save::{
    PendingSave, handle_export_as_puzzle, handle_save_current_world,
    handle_save_current_world_invalidate_solutions, handle_save_world_as_new_puzzle,
    process_pending_save,
};
use solution::{handle_begin_solution_play, handle_reset_solution, handle_switch_to_edit_mode};

/// 管理存档、会话世界与进入/退出请求。
pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldBlocks>()
            .init_resource::<crate::shared::save::SaveState>()
            .init_resource::<crate::shared::save::PuzzleLighting>()
            .init_resource::<crate::game::state::SolutionState>()
            .init_resource::<crate::game::state::PendingPlayerSpawn>()
            .init_resource::<SessionBusy>()
            .init_resource::<SessionBusyCover>()
            .init_resource::<PendingMainMenuExit>()
            .init_resource::<PendingWorldLoad>()
            .init_resource::<block_packs::ActiveBlockPacks>()
            .add_systems(
                OnEnter(crate::game::state::GameMode::StartMenu),
                (
                    block_packs::reset_block_packs,
                    navigation::open_requested_save_list,
                ),
            )
            .init_resource::<PendingSave>()
            .add_message::<SaveCurrentWorld>()
            .add_message::<SaveCurrentWorldInvalidateSolutions>()
            .add_message::<SaveWorldAsNewPuzzle>()
            .add_message::<ExportAsPuzzle>()
            .add_message::<ExitToMenu>()
            .add_message::<ResetSolution>()
            .add_message::<SwitchToEditMode>()
            .add_message::<BeginSolutionPlay>()
            .add_message::<LoadWorld>()
            .add_message::<CreateNewPuzzle>()
            .add_message::<CreateNewFree>()
            .add_message::<CreateNewSolution>();
        #[cfg(not(target_arch = "wasm32"))]
        app.add_message::<CoverScreenshotComplete>()
            .add_observer(on_screenshot_saved_for_exit)
            .add_observer(on_save_cover_captured);
        app.add_systems(
            Update,
            (
                handle_save_current_world,
                handle_save_current_world_invalidate_solutions,
                process_pending_save,
                handle_save_world_as_new_puzzle,
                handle_export_as_puzzle,
                handle_exit_to_main_menu,
                process_deferred_main_menu_exit,
                handle_reset_solution,
                handle_switch_to_edit_mode,
                handle_begin_solution_play,
                handle_load_world,
                poll_pending_world_load,
                release_session_busy_after_playing,
                release_session_busy_after_menu,
                handle_create_new_puzzle,
                handle_create_new_free,
                handle_create_new_solution,
                ApplyDeferred,
            )
                .chain()
                .in_set(crate::game::schedule::GameSet::Session),
        );
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            navigation::finish_pending_main_menu_exit
                .after(process_deferred_main_menu_exit)
                .in_set(GameSet::Session),
        );
    }
}

pub fn prepare_playing_session(mut ui_navigation: ResMut<UiNavigation>) {
    ui_navigation.reset_for_playing();
}

pub fn rebuild_playing_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    world: Res<WorldBlocks>,
    mut render_assets: ResMut<WorldRenderAssets>,
    builder_mode: Res<crate::game::state::BuilderMode>,
    mut structure_state: ResMut<StructureState>,
    mut index: ResMut<crate::game::world::rendering::BlockEntityIndex>,
    mut scene_chunks: ResMut<crate::game::world::rendering::SceneChunkMeshes>,
) {
    render_assets.set_goal_play_visual(*builder_mode == crate::game::state::BuilderMode::Play);
    structure_state.rebuild_for_runtime(&world);
    crate::game::world::rendering::rebuild_world(
        &mut commands,
        &mut meshes,
        &world,
        &render_assets,
        &mut index,
        &mut scene_chunks,
    );
}

pub fn on_exit_playing(
    mut commands: Commands,
    mut ui_navigation: ResMut<UiNavigation>,
    mut ui_host: ResMut<UiHost>,
    mut ui_mounts: ResMut<UiMountState>,
    gameplay_scene: Query<Entity, With<GameplayScene>>,
    icon_roots: Query<Entity, With<BlockIconRenderRoot>>,
    ui_navigation_roots: Query<Entity, With<PlayingUiRoot>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scene_chunks: ResMut<crate::game::world::rendering::SceneChunkMeshes>,
) {
    ui_navigation.reset_for_start_menu();

    for entity in &gameplay_scene {
        commands.entity(entity).despawn();
    }
    for entity in &icon_roots {
        commands.entity(entity).despawn();
    }
    for entity in &ui_navigation_roots {
        commands.entity(entity).despawn();
    }
    ui_host.unmount_all_panels(&mut ui_navigation, None);
    ui_mounts.inventory = None;
    ui_mounts.pause = None;
    ui_mounts.tutorial = None;
    commands.remove_resource::<PlayingUiRootEntity>();

    crate::game::world::rendering::forget_scene_chunks(&mut meshes, &mut scene_chunks);
    teardown_playing_scene(&mut commands);
    commands.remove_resource::<GameplayViewImage>();
}
