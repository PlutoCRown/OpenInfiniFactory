use crate::shared::i18n::I18n;
use bevy::prelude::{Commands, IVec3, Mut};

use crate::game::edit_history::{EditHistory, apply_block_settings_with_history};
use crate::game::state::SolutionState;
use crate::game::ui::access::ui;
use crate::game::ui::core::text_prompt::{TextPromptProps, TextPromptResult};
use crate::game::world::grid::WorldBlocks;

pub fn open_teleport_rename_prompt(
    locale: &I18n,
    commands: &mut Commands,
    pos: IVec3,
    current_name: String,
) {
    let spec = TextPromptProps {
        title: locale.t("teleport.prompt.rename").to_owned(),
        default_value: current_name,
        save_text: locale.t("button.confirm").to_owned(),
        cancel_text: locale.t("button.cancel").to_owned(),
        max_characters: Some(24),
    };
    ui.open_text_prompt_then(commands, spec, move |result, world| {
        let TextPromptResult::Saved(requested) = result else {
            return;
        };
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
    });
}
