use bevy::prelude::*;

use crate::game::state::{BuilderMode, GameMode, SimulationState};
use crate::game::ui::{HudPart, UiNavigation, components::form::show_if};
use crate::shared::save::SaveState;

/// 状态栏随世界显示，准星只在操作时可见，游玩模拟时收起快捷栏。
pub fn update_hud_visibility(
    mode: Res<State<GameMode>>,
    navigation: Res<UiNavigation>,
    builder: Res<BuilderMode>,
    simulation: Res<SimulationState>,
    save: Res<SaveState>,
    mut parts: Query<(&HudPart, &mut Visibility, &mut Node)>,
) {
    let has_world = save.current.is_some();
    for (part, mut visibility, mut node) in &mut parts {
        let visible = match part {
            HudPart::Crosshair => *mode.get() == GameMode::Playing && navigation.active_play(),
            HudPart::Status => true,
            HudPart::Tray => {
                show_if(&mut node, !navigation.is_inventory_open());
                continue;
            }
            HudPart::Hotbar => {
                show_if(&mut node, has_world);
                *builder != BuilderMode::Play || !simulation.is_active()
            }
        };
        visibility.set_if_neq(if has_world && visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}
