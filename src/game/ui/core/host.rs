//! 动态界面挂载。
use bevy::prelude::*;

/// 主菜单的界面根节点。
#[derive(Resource, Clone, Copy)]
pub struct UiRootEntity(pub Entity);

/// 游玩态的界面根节点。
#[derive(Resource, Clone, Copy)]
pub struct PlayingUiRootEntity(pub Entity);

/// 将动态页面或面板挂在指定根下，统一鼠标透传与全屏布局。
pub(crate) fn mount_view(
    commands: &mut Commands,
    root: Entity,
    build: impl FnOnce(&mut ChildSpawnerCommands),
) -> Entity {
    commands
        .spawn((
            crate::game::ui::components::root_node(),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .with_children(build)
        .id()
}

/// 仅在显示意图改变时创建或移除视图，返回挂载状态是否变化。
pub(crate) fn sync_view(
    commands: &mut Commands,
    mounted: &mut Option<Entity>,
    parent: Option<Entity>,
    build: impl FnOnce(&mut ChildSpawnerCommands),
) -> bool {
    match (*mounted, parent) {
        (None, Some(root)) => *mounted = Some(mount_view(commands, root, build)),
        (Some(entity), None) => {
            commands.entity(entity).try_despawn();
            *mounted = None;
        }
        _ => return false,
    }
    true
}
