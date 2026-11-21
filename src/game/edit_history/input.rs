use bevy::prelude::*;

use crate::game::block_editing::world_refresh::refresh_world_after_edit_many;
use crate::game::session::EditableWorldParams;
use crate::game::simulation::markers::refresh_edited_markers;
use crate::game::state::SolutionState;
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::ui::core::text_input::InlineTextEditState;
use crate::shared::config::{ActionKeyName, GameConfig};

/// 处理 Undo / Redo 快捷键并刷新受影响的方块
pub fn edit_history_input(
    keys: Res<ButtonInput<KeyCode>>,
    config: Res<GameConfig>,
    gate: GameplayPlayGate,
    inline_edit: Res<InlineTextEditState>,
    mut placement: ResMut<crate::game::state::PlacementState>,
    mut edit_history: ResMut<crate::game::edit_history::EditHistory>,
    mut edit: EditableWorldParams,
    mut solution_state: ResMut<SolutionState>,
) {
    if !gate.allows_world_edit() || inline_edit.is_active() {
        return;
    }

    let patch = if config.chord(ActionKeyName::Redo).just_triggered(&keys) {
        edit_history.redo(
            edit.world.bypass_change_detection(),
            &mut placement.selection,
        )
    } else if config.chord(ActionKeyName::Undo).just_triggered(&keys) {
        edit_history.undo(
            edit.world.bypass_change_detection(),
            &mut placement.selection,
        )
    } else {
        return;
    };

    let Some(patch) = patch.filter(|patch| !patch.is_empty()) else {
        return;
    };

    edit.world.set_changed();
    let changed = patch.affected_positions();
    // 格子变更后重建焊点等虚方块；验收/生成器仍走同一刷新
    if !patch.cells.is_empty() || patch.touches_goal_or_generator() {
        refresh_edited_markers(&mut edit.world, changed.iter().copied());
    }
    refresh_world_after_edit_many(&mut edit, changed);
    solution_state.dirty = true;
}

/// 真实快捷键只恢复选区时，保持世界、结构和存档的变更标志。
#[test]
fn selection_undo_shortcut_leaves_world_clean() {
    use crate::game::{
        edit_history::EditHistory,
        simulation::{
            movement::PusherState, structure_state::StructureState, structures::MovementHistory,
        },
        state::{GameMode, PlacementState, SelectionSnapshot, SimulationState},
        ui::UiNavigation,
        world::{
            grid::WorldBlocks,
            rendering::{BlockEntityIndex, SceneChunkMeshes},
        },
    };
    let mut app = App::new();
    app.init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<GameConfig>()
        .insert_resource(State::new(GameMode::Playing))
        .init_resource::<SimulationState>()
        .init_resource::<PlacementState>()
        .init_resource::<UiNavigation>()
        .init_resource::<InlineTextEditState>()
        .init_resource::<EditHistory>()
        .init_resource::<SolutionState>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<WorldBlocks>()
        .init_resource::<BlockEntityIndex>()
        .init_resource::<SceneChunkMeshes>()
        .init_resource::<MovementHistory>()
        .init_resource::<PusherState>()
        .init_resource::<StructureState>()
        .add_systems(Update, edit_history_input);
    let mut placement = app.world_mut().resource_mut::<PlacementState>();
    placement.selection.first_corner = Some(IVec3::X);
    let selected = SelectionSnapshot::from_state(&placement.selection);
    app.world_mut()
        .resource_mut::<EditHistory>()
        .record_with_selection(default(), default(), selected);
    let mut config = app.world_mut().resource_mut::<GameConfig>();
    config.key_bindings.undo.primary_modifier = false;
    let key = config.key_bindings.undo.key.key_code();
    app.update();
    let changed = |app: &App| {
        (
            app.world()
                .get_resource_ref::<WorldBlocks>()
                .unwrap()
                .last_changed(),
            app.world()
                .get_resource_ref::<StructureState>()
                .unwrap()
                .last_changed(),
        )
    };
    let before = changed(&app);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    app.update();
    assert_eq!(changed(&app), before);
    assert!(!app.world().resource::<SolutionState>().dirty);
    assert!(
        !app.world()
            .resource::<PlacementState>()
            .selection
            .is_active()
    );
    assert!(app.world().resource::<EditHistory>().can_redo());
}
