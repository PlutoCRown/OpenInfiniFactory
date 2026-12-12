//! 玩法输入与放置/悬停系统模块

mod edit_ops;
mod hover;
mod input;
mod placement;
mod selection;

/// 无窗口验证瞄准与放置手势的预览生命周期。
#[cfg(test)]
mod preview_tests;

pub use hover::{
    AimFocus, apply_fov, draw_hover_structure_bounds, sync_factory_activity_debug_overlays,
    update_hover,
};
pub use input::{BlockSettingsClipboard, SelectionToolSwap, clipboard_input, gameplay_input};
pub use placement::placement_input;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::game::state::{GameMode, SimulationState};
use crate::game::ui::UiNavigation;

/// Playing 态输入门控：模式 / UI 挡操作 / 模拟是否在跑
#[derive(SystemParam)]
pub struct GameplayPlayGate<'w> {
    pub mode: Res<'w, State<GameMode>>,
    pub ui_navigation: Res<'w, UiNavigation>,
    pub simulation: Res<'w, SimulationState>,
}

impl GameplayPlayGate<'_> {
    /// Playing 且未暂停，且 UI 未挡住玩法
    pub fn allows_active_play(&self) -> bool {
        *self.mode.get() == GameMode::Playing && self.ui_navigation.active_play()
    }

    /// 允许改世界（active play 且模拟未跑）
    pub fn allows_world_edit(&self) -> bool {
        self.allows_active_play() && !self.simulation.is_active()
    }
}

/// 上一批放置/删除的墙钟耗时
#[derive(Resource, Default)]
pub struct EditBatchTiming {
    pub last_place_ms: Option<f64>,
    pub last_delete_ms: Option<f64>,
}

/// 玩法插件：拥有编辑输入、目标选择和玩家操作的资源与执行顺序。
pub struct GameplayPlugin;

impl Plugin for GameplayPlugin {
    /// 注册玩法资源和系统之间的执行顺序。
    fn build(&self, app: &mut App) {
        use crate::game::edit_history::{EditHistory, edit_history_input};
        use crate::game::input::{GameplayInputState, VirtualInput, gather_gameplay_input};
        use crate::game::player::controller::{
            camera_look, camera_move, follow_new_block_motion, sync_cursor_grab,
        };
        use crate::game::schedule::GameSet;
        app.init_resource::<crate::game::state::BuilderMode>()
            .init_resource::<crate::game::player::controller::MouseLookBaseline>()
            .init_resource::<crate::game::systems::debug::DebugState>()
            .init_resource::<crate::game::state::PlacementState>()
            .init_resource::<crate::game::world::rendering::HoverStructureBounds>()
            .init_resource::<GameplayInputState>()
            .init_resource::<VirtualInput>()
            .init_resource::<AimFocus>()
            .init_resource::<EditBatchTiming>()
            .init_resource::<EditHistory>()
            .init_resource::<BlockSettingsClipboard>()
            .init_resource::<SelectionToolSwap>()
            .add_systems(
                Startup,
                crate::game::systems::debug::load_debug_font
                    .in_set(crate::game::schedule::GameStartupSet::Presentation),
            )
            .add_systems(
                Update,
                (
                    crate::game::systems::debug::toggle_debug,
                    crate::game::systems::debug::update_debug_ui,
                    crate::game::systems::debug::draw_player_collider,
                )
                    .chain()
                    .in_set(GameSet::Debug),
            )
            .add_systems(
                Update,
                (
                    sync_cursor_grab,
                    gather_gameplay_input,
                    camera_look,
                    gameplay_input,
                )
                    .chain()
                    .in_set(GameSet::InputGather),
            )
            .add_systems(
                Update,
                (
                    camera_move.in_set(GameSet::PlayerMove),
                    follow_new_block_motion
                        .after(GameSet::Presentation)
                        .before(GameSet::View)
                        .run_if(on_message::<crate::sim_bridge::TurnCommitted>),
                    (edit_history_input, clipboard_input)
                        .before(placement_input)
                        .in_set(GameSet::Placement),
                    (update_hover, sync_factory_activity_debug_overlays)
                        .chain()
                        .in_set(GameSet::Hover),
                    (placement_input, placement::sync_placement_preview)
                        .chain()
                        .in_set(GameSet::Placement),
                    selection::sync_edit_bounds_overlays
                        .after(placement_input)
                        .in_set(GameSet::Menus),
                    (apply_fov, draw_hover_structure_bounds).in_set(GameSet::View),
                ),
            );
    }
}
