//! 虚拟遥感 HUD：摇杆、动作键、横屏提示、布局编辑

mod editor;
mod spawn;
mod update;

use crate::shared::config::VirtualControlId;
use bevy::prelude::*;
use editor::{EDITOR_Z, exit_virtual_layout_editor};
pub use editor::{VirtualLayoutEditor, open_virtual_layout_editor};
pub use spawn::spawn_virtual_remote;
use update::*;

/// 游玩和预览共用的触控目标，编辑器工具栏只在编辑时挂载。
#[derive(Component, Clone, Copy, Eq, PartialEq)]
enum Target {
    Look,
    Button(VirtualControlId),
    Exit,
    Save,
    Reset,
    Scale,
}

/// 实际游玩时展示切换后的方块图标。
#[derive(Component)]
struct AlternatePreview;

/// 摇杆中心的可动圆点。
#[derive(Component)]
struct Knob;

/// 游玩时的控件和视角区共用显隐。
#[derive(Component)]
struct Hud;

/// 竖屏浏览器提示。
#[derive(Component)]
struct LandscapeHint;

/// 注册触控输入和布局编辑系统。
pub struct VirtualRemotePlugin;

impl Plugin for VirtualRemotePlugin {
    /// 先采集输入，再同步控件布局与可见性。
    fn build(&self, app: &mut App) {
        app.init_resource::<RemoteInput>()
            .init_resource::<ControlState>()
            .add_systems(
                OnExit(crate::game::state::GameMode::Playing),
                exit_virtual_layout_editor,
            )
            .add_observer(update::on_virtual_press)
            .add_observer(update::on_virtual_drag)
            .add_observer(update::on_virtual_release)
            .add_observer(update::on_virtual_cancel)
            .add_systems(
                Update,
                (
                    update_virtual_remote_input,
                    apply_virtual_control_layout,
                    sync_virtual_remote_visibility,
                    editor::update_layout_editor_ui,
                )
                    .chain()
                    .in_set(crate::game::schedule::GameSet::VirtualRemote),
            );
    }
}
