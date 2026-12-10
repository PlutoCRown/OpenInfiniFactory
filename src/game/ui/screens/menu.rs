use bevy::prelude::*;

use crate::game::ui::core::StartMenuPage;
use crate::game::ui::features::menu::{spawn_pause_menu_buttons, spawn_start_menu_buttons};

use super::super::components::{PanelOptions, centered_node, spawn_panel, transparent_node};
use super::super::types::PanelVisibility;

/// 主菜单在宽屏占左侧区域，窄屏自动退回全宽布局。
pub fn spawn_main_menu(root: &mut ChildSpawnerCommands) {
    root.spawn((
        transparent_node(Node {
            max_width: px(640),
            // 使用固定逻辑像素留白，避免百分比按整个窗口宽度计算而挤窄菜单。
            padding: UiRect::horizontal(px(24)),
            ..centered_node(percent(100))
        }),
        Pickable::IGNORE,
    ))
    .with_children(|column| {
        // 独立内容区不带 padding，让流式和拖动后的绝对布局共享同一宽度约束。
        column
            .spawn((
                Node {
                    min_width: Val::ZERO,
                    ..centered_node(percent(100))
                },
                Pickable::IGNORE,
            ))
            .with_children(|menu| {
                spawn_panel(
                    menu,
                    PanelOptions {
                        flow: true,
                        ..PanelOptions::new(Val::Px(420.0), "main.title").flat_content()
                    },
                    PanelVisibility::StartMenuPage(StartMenuPage::Main),
                    spawn_start_menu_buttons,
                );
            });
    });
}

/// 暂停菜单保留与主菜单相同的宽度。
pub fn spawn_pause_panel(root: &mut ChildSpawnerCommands) {
    spawn_panel(
        root,
        PanelOptions::new(Val::Px(420.0), "state.paused"),
        PanelVisibility::PauseMenu,
        spawn_pause_menu_buttons,
    );
}
