use crate::game::block_editing::spec::Slot;
use bevy::prelude::*;

/// 保持输入、箭头、输出的水平布局。
pub(crate) fn content(panel: &mut ChildSpawnerCommands, layer: Entity) {
    panel
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(16.0),
            ..default()
        })
        .with_children(|flow| {
            Slot::Input.spawn(flow, layer);
            flow.spawn(crate::game::ui::components::text(
                "→",
                26.0,
                crate::game::ui::components::CONTROL_TEXT,
            ));
            Slot::Output.spawn(flow, layer);
        });
}
