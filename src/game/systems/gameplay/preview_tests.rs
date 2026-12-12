//! 使用实际瞄准、输入和预览系统检查按键前后的实体变化。

use super::*;
use crate::game::audio::PlaySound;
use crate::game::blocks::{BlockData, BlockKind};
use crate::game::edit_history::EditHistory;
use crate::game::input::{ActionPulse, GameplayInputState};
use crate::game::player::controller::FlyCamera;
use crate::game::simulation::movement::PusherState;
use crate::game::simulation::structure_state::StructureState;
use crate::game::simulation::structures::MovementHistory;
use crate::game::state::{BuilderMode, PlacementState, SolutionState};
use crate::game::systems::debug::DebugState;
use crate::game::ui::features::GameplayToast;
use crate::game::ui::features::block_panels::OpenBlockPanelRequest;
use crate::game::ui::{InventoryItem, InventoryItems};
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::{
    BlockEntityIndex, EditPreview, HoverStructureBounds, SceneChunkMeshes, WorldRenderAssets,
};
use crate::shared::config::{ConfigSelectionMode, GameConfig};
use crate::shared::i18n::{DEFAULT_LANGUAGE, I18n};
use crate::shared::touch_profile::TouchProfile;

/// 执行一帧输入，返回全部预览根实体以检查是否发生了重建。
fn frame(app: &mut App, place: ActionPulse, cancel: bool) -> Vec<Entity> {
    app.insert_resource(GameplayInputState {
        place,
        cancel_edit_gesture: cancel,
        ..default()
    });
    app.update();
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<EditPreview>>()
        .iter(world)
        .collect()
}

/// 瞄准不生成模型，按住复用实体，取消和松开都清理预览。
#[test]
fn preview_only_during_placement() {
    let mut meshes = Assets::default();
    let assets = WorldRenderAssets::new(
        &mut meshes,
        &mut default(),
        &mut default(),
        &mut default(),
        &default(),
        &default(),
        &default(),
        &default(),
    );
    let mut inventory = InventoryItems::default();
    inventory.hotbar[0] = Some(InventoryItem::Block(BlockKind::Conveyor));
    let mut blocks = WorldBlocks::default();
    blocks.insert(
        IVec3::ZERO,
        BlockData::new(BlockKind::Conveyor, Facing::North),
    );
    let mut app = App::new();
    app.insert_resource(meshes)
        .insert_resource(assets)
        .insert_resource(inventory)
        .insert_resource(blocks)
        .insert_resource(State::new(GameMode::Playing))
        .insert_resource(BuilderMode::Play)
        .insert_resource(GameConfig {
            place_selection_mode: ConfigSelectionMode::Point,
            ..default()
        })
        .insert_resource(TouchProfile { enabled: false })
        .insert_resource(I18n::new(DEFAULT_LANGUAGE))
        .init_resource::<UiNavigation>()
        .init_resource::<SimulationState>()
        .init_resource::<PlacementState>()
        .init_resource::<SolutionState>()
        .init_resource::<DebugState>()
        .init_resource::<StructureState>()
        .init_resource::<HoverStructureBounds>()
        .init_resource::<AimFocus>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<EditHistory>()
        .init_resource::<MovementHistory>()
        .init_resource::<PusherState>()
        .init_resource::<BlockEntityIndex>()
        .init_resource::<SceneChunkMeshes>()
        .init_resource::<GameplayToast>()
        .init_resource::<EditBatchTiming>()
        .add_message::<PlaySound>()
        .add_message::<OpenBlockPanelRequest>()
        .add_systems(
            Update,
            (
                update_hover,
                placement_input,
                placement::sync_placement_preview,
            )
                .chain(),
        );
    let camera = app
        .world_mut()
        .spawn((FlyCamera::default(), Transform::from_xyz(0.5, 0.5, 4.5)))
        .id();

    let held = ActionPulse {
        pressed: true,
        ..default()
    };
    let press = ActionPulse {
        just_pressed: true,
        ..held
    };
    let release = ActionPulse {
        just_released: true,
        ..default()
    };
    assert!(frame(&mut app, default(), false).is_empty());
    assert_eq!(app.world().resource::<AimFocus>().place_at, Some(IVec3::Z));
    let first = frame(&mut app, press, false);
    assert_eq!(first.len(), 1);
    assert_eq!(frame(&mut app, held, false), first);
    // 点选格不变时，玩家走入和离开该格也要更新合法性。
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = 1.5;
    assert!(frame(&mut app, held, false).is_empty());
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = 4.5;
    assert_eq!(frame(&mut app, held, false).len(), 1);
    assert!(frame(&mut app, held, true).is_empty());
    assert!(frame(&mut app, release, false).is_empty());
    assert!(
        !app.world()
            .resource::<WorldBlocks>()
            .blocks()
            .contains_key(&IVec3::Z)
    );
    assert_eq!(frame(&mut app, press, false).len(), 1);
    assert!(frame(&mut app, release, false).is_empty());
    assert!(
        app.world()
            .resource::<WorldBlocks>()
            .blocks()
            .contains_key(&IVec3::Z)
    );
}
