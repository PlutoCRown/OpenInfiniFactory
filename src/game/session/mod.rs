//! 会话系统注册与菜单、调试器使用的请求入口。
mod lifecycle;
mod navigation;
mod world_ops;

use crate::game::state::{GameMode, WorldEntryMode};
use crate::shared::save::SaveSlot;
use bevy::prelude::*;
use lifecycle::*;
use navigation::*;
pub use world_ops::{
    EditableWorldParams, PlayingWorldParams, SessionStateParams, puzzle_save_needs_confirm,
};

use crate::game::cameras::GameplayViewImage;
use crate::game::simulation::structure_state::StructureState;
use crate::game::ui::PlayingUiRoot;
use crate::game::ui::core::UiMountState;
use crate::game::ui::core::UiNavigation;
use crate::game::ui::core::host::PlayingUiRootEntity;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::{
    BlockIconRenderRoot, GameplayScene, WorldRenderAssets, teardown_playing_scene,
};

/// 会话级忙碌提示（加载中 / 保存中）
#[derive(Resource, Default, Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionBusy {
    #[default]
    None,
    Loading,
    Saving,
}

impl SessionBusy {
    /// 当前是否需要遮罩。
    pub fn is_busy(self) -> bool {
        self != Self::None
    }

    /// 获取遮罩使用的本地化键。
    pub fn label_key(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Loading => Some("status.session_loading"),
            Self::Saving => Some("status.session_saving"),
        }
    }
}

/// 加载遮罩用的封面（进档前从存档列表截取）
#[derive(Resource, Default)]
pub struct SessionBusyCover {
    pub image: Option<Handle<Image>>,
}

impl SessionBusyCover {
    /// 释放已显示的读档封面。
    pub fn clear(&mut self) {
        self.image = None;
    }
}

/// 编辑谜题后直接开始试玩。
#[derive(Clone, Message)]
pub struct BeginSolutionPlay;

/// 从存档列表或调试入口加载指定世界。
#[derive(Clone, Message)]
pub struct LoadWorld {
    pub slot: SaveSlot,
    pub entry: WorldEntryMode,
}

/// 将会话命令的负载和发起函数放在一起，保持消息与调用参数一致。
macro_rules! session_requests {
    ($($name:ident => $send:ident($($arg:ident: $ty:ty),*);)*) => {
        $(
            /// 会话阶段消费的操作参数。
            #[derive(Message)]
            struct $name { $($arg: $ty),* }

            /// 向会话阶段投递操作请求。
            pub fn $send(world: &mut World, $($arg: $ty),*) {
                world.write_message($name { $($arg),* });
            }
        )*
        /// 注册每个会话请求的消息队列。
        fn register_requests(app: &mut App) {
            $(app.add_message::<$name>();)*
        }
    };
}

session_requests! {
    SaveWorldAsNewPuzzle => save_world_as_new_puzzle_in_world(name: String, return_to_list: bool);
    ExportAsPuzzle => export_as_puzzle_in_world(name: String);
    ResetSolution => reset_solution_in_world();
    SwitchToEditMode => switch_to_edit_mode_in_world(save_first: bool);
    CreateNewPuzzle => create_new_puzzle_in_world(name: String);
    CreateNewFree => create_new_free_in_world(name: String);
    CreateNewSolution => create_new_solution_in_world(puzzle: String);
}

/// 普通保存不能跳过谜题变更确认，只有用户明确选择才能清除方案。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SolutionPolicy {
    RequireConfirmation,
    Keep,
    Clear,
}

/// 当前世界的保存请求携带本次确认结果。
#[derive(Message)]
struct SaveCurrentWorld(SolutionPolicy);

/// 退出世界时保留保存和导航意图。
#[derive(Message, Clone, Copy)]
struct ExitToMenu {
    open_save_list: bool,
    save_first: bool,
    policy: SolutionPolicy,
}

/// 将普通保存请求交给会话系统。
pub fn save_current_world(commands: &mut Commands) {
    commands.write_message(SaveCurrentWorld(SolutionPolicy::RequireConfirmation));
}

/// 保存谜题时将明确选择的方案处理方式传给当前保存或保存退出流程。
pub fn save_puzzle_in_world(world: &mut World, policy: SolutionPolicy, return_to_list: bool) {
    if return_to_list {
        exit_to_save_list_in_world(world, Some(policy));
    } else {
        world.write_message(SaveCurrentWorld(policy));
    }
}

/// 请求读档，由会话阶段负责显示遮罩和安装资源。
pub fn load_world(commands: &mut Commands, slot: SaveSlot, entry: WorldEntryMode) {
    commands.write_message(LoadWorld { slot, entry });
}

/// 调试入口退出世界后返回主菜单。
pub fn exit_to_main_menu(commands: &mut Commands, save_first: bool) {
    commands.write_message(ExitToMenu {
        open_save_list: false,
        save_first,
        policy: SolutionPolicy::RequireConfirmation,
    });
}

/// 暂停菜单确认退出后，待存档流程结束再返回当前存档所属列表。
pub fn exit_to_save_list_in_world(world: &mut World, save: Option<SolutionPolicy>) {
    world.write_message(ExitToMenu {
        open_save_list: true,
        save_first: save.is_some(),
        policy: save.unwrap_or(SolutionPolicy::RequireConfirmation),
    });
}

/// 管理存档、会话世界与进入/退出请求。
pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    /// 注册存档与导航资源，并按原有优先级串行执行。
    fn build(&self, app: &mut App) {
        register_requests(app);
        app.init_resource::<WorldBlocks>()
            .init_resource::<crate::shared::save::SaveState>()
            .init_resource::<crate::shared::save::PuzzleLighting>()
            .init_resource::<crate::game::state::SolutionState>()
            .init_resource::<crate::game::state::PendingPlayerSpawn>()
            .init_resource::<SessionBusy>()
            .init_resource::<SessionBusyCover>()
            .init_resource::<PendingMainMenuExit>()
            .init_resource::<PendingWorldLoad>()
            .init_resource::<ActiveBlockPacks>()
            .add_systems(
                OnEnter(GameMode::StartMenu),
                (reset_block_packs, navigation::open_requested_save_list),
            )
            .init_resource::<PendingSave>()
            .add_message::<SaveCurrentWorld>()
            .add_message::<ExitToMenu>()
            .add_message::<BeginSolutionPlay>()
            .add_message::<LoadWorld>();
        app.add_systems(
            Update,
            (
                world_ops::sync_save_changes,
                process_pending_save,
                handle_save_as,
                handle_exit_to_main_menu,
                process_deferred_main_menu_exit,
                handle_reset_solution,
                handle_switch_to_edit_mode,
                handle_begin_solution_play,
                handle_load_world,
                poll_pending_world_load,
                release_session_busy_after_playing,
                release_session_busy_after_menu,
                handle_create_world,
                ApplyDeferred,
            )
                .chain()
                .in_set(crate::game::schedule::GameSet::Session),
        );
    }
}

/// 切换到游玩界面时清理菜单导航。
pub fn prepare_playing_session(mut ui_navigation: ResMut<UiNavigation>) {
    *ui_navigation = default();
}

/// 进入世界时重新生成结构和场景。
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

/// 离开世界时释放场景、面板和相机目标。
pub fn on_exit_playing(
    mut commands: Commands,
    mut ui_navigation: ResMut<UiNavigation>,
    mut ui_mounts: ResMut<UiMountState>,
    roots: Query<
        Entity,
        Or<(
            With<GameplayScene>,
            With<BlockIconRenderRoot>,
            With<PlayingUiRoot>,
        )>,
    >,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scene_chunks: ResMut<crate::game::world::rendering::SceneChunkMeshes>,
) {
    *ui_navigation = default();

    for entity in &roots {
        commands.entity(entity).despawn();
    }
    ui_mounts.pause = None;
    ui_mounts.tutorial = None;
    commands.remove_resource::<PlayingUiRootEntity>();

    crate::game::world::rendering::forget_scene_chunks(&mut meshes, &mut scene_chunks);
    teardown_playing_scene(&mut commands);
    commands.remove_resource::<GameplayViewImage>();
}
