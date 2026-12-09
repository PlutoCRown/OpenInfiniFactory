use bevy::prelude::{Commands, IVec3, Mut};

use crate::game::edit_history::{EditHistory, apply_block_settings_with_history};
use crate::game::state::SolutionState;
use crate::game::world::grid::WorldBlocks;

pub fn open_teleport_rename_prompt(commands: &mut Commands, pos: IVec3, current_name: String) {
    crate::game::ui::core::text_input::edit_name(
        commands,
        crate::game::ui::core::text_input::NameField::Teleport,
        current_name,
        Some(24),
        move |requested, world| {
            let trimmed = requested.trim();
            if trimmed.is_empty() {
                return;
            }
            let name = trimmed.chars().take(24).collect::<String>();
            let changed = world.resource_scope(|world, mut history: Mut<EditHistory>| {
                let mut blocks = world.resource_mut::<WorldBlocks>();
                apply_block_settings_with_history(&mut history, &mut blocks, pos, |world| {
                    let mut portal = world.teleport_settings(pos);
                    portal.name = name;
                    world.set_teleport_settings(pos, portal);
                })
            });
            if changed {
                world.resource_mut::<SolutionState>().dirty = true;
            }
        },
    );
}
