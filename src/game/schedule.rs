//! 应用调度契约：业务插件声明所属阶段，性能观测不决定业务顺序。
use bevy::prelude::*;

/// 启动阶段的依赖：配置先就绪，再加载内容，最后挂载界面和音频。
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameStartupSet {
    Configuration,
    Content,
    Presentation,
}

/// 每帧的业务阶段；会话替换在模拟推进前完成，表现只消费当前会话结果。
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameSet {
    PreUpdateRest,
    VirtualRemote,
    InputGather,
    PlayerMove,
    Hover,
    Placement,
    Menus,
    Session,
    SimulationControls,
    Simulation,
    Presentation,
    View,
    Animation,
    UiInventory,
    UiStatus,
    UiChrome,
    UiFeat,
    Debug,
}

/// 安装应用阶段顺序；可在没有性能插件的无窗口 App 中使用。
pub struct GameSchedulePlugin;

impl Plugin for GameSchedulePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Startup,
            (
                GameStartupSet::Configuration,
                GameStartupSet::Content,
                GameStartupSet::Presentation,
            )
                .chain(),
        );
        app.configure_sets(
            Update,
            (
                GameSet::PreUpdateRest,
                GameSet::VirtualRemote,
                GameSet::InputGather,
                GameSet::PlayerMove,
                GameSet::Hover,
                GameSet::Placement,
                GameSet::Menus,
                GameSet::Session,
                GameSet::SimulationControls,
                GameSet::Simulation,
                GameSet::Presentation,
                GameSet::View,
                GameSet::Animation,
                GameSet::UiInventory,
                GameSet::UiStatus,
                GameSet::UiChrome,
                GameSet::UiFeat,
                GameSet::Debug,
            )
                .chain(),
        );
    }
}
