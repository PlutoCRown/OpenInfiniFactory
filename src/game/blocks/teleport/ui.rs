use crate::game::block_editing::spec::Action;
use crate::game::ui::components::{menu_button, text};
use crate::game::world::grid::WorldBlocks;
use bevy::prelude::*;

/// 按名称列出当前传送口以外的候选项，首项允许取消配对。
pub(crate) fn spawn_pairs(
    parent: &mut ChildSpawnerCommands,
    world: &WorldBlocks,
    pos: IVec3,
    none: &str,
) {
    let mut candidates: Vec<_> = world
        .system_blocks()
        .iter()
        .filter_map(|(&target, block)| {
            (target != pos && block.kind.material_processor()?.is_teleport())
                .then(|| (world.teleport_settings(target).name, target))
        })
        .collect();
    candidates.sort_by(|a, b| a.0.cmp(&b.0));
    let mut add = |label: String, pair| {
        parent
            .spawn((menu_button(32.0), Action::SetPair(pair)))
            .with_children(|button| {
                button.spawn(text(label, 13.0, Color::WHITE));
            });
    };
    add(none.to_owned(), None);
    for (name, candidate) in candidates {
        add(name, Some(candidate));
    }
}
