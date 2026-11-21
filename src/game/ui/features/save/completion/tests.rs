use super::*;
use crate::game::ui::systems::UiFont;
use crate::shared::i18n::Language;
use crate::shared::persistent_storage;
use crate::shared::save::{SaveSlot, delete_save};
use crate::shared::save_format::{BLOCKS_FILE, META_FILE, decode_blocks};
use bevy::camera::NormalizedRenderTarget;
use bevy::picking::{
    backend::HitData,
    pointer::{Location, PointerButton, PointerId},
    prelude::Pointer,
};
use oif_sim::session::SimSession;

/// 从界面树找到实际按钮并触发点击，覆盖禁用态与页面切换。
fn click(app: &mut App, choice: Choice) {
    let entity = app
        .world_mut()
        .query::<(Entity, &CompletionButton)>()
        .iter(app.world())
        .find(|(_, button)| button.choice == choice)
        .unwrap()
        .0;
    app.world_mut().trigger(PointerClick {
        entity,
        pointer: Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::None {
                    width: 1280,
                    height: 720,
                },
                position: Vec2::ZERO,
            },
        ),
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        count: 1,
        duration: std::time::Duration::from_millis(100),
    });
    // 此界面测试使用内存存档；先验证提交不会提前显示成功，再模拟后端确认。
    for mut dialog in app
        .world_mut()
        .query::<&mut CompletionDialog>()
        .iter_mut(app.world_mut())
    {
        if let Some((_, action)) = dialog.pending_save {
            assert!(!dialog.saved);
            dialog.pending_save = Some((Default::default(), action));
        }
    }
    app.update();
}

/// 运行实际焊接参考产线到第十件交付，并挂载可交互的通关弹窗。
fn complete_run(slot: &SaveSlot) -> (App, crate::shared::save_format::SaveBlocksData) {
    let reference = decode_blocks(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tools/levels/reference_saves/reference-campaign-02-welder/blocks.bin"
    )))
    .unwrap();
    let layout = crate::shared::save::world_from_free_blocks(reference.clone());
    let mut session = SimSession::new();
    session.world = layout;
    session.request_continuous_run();
    let mut saves = SaveState::default();
    saves.current = Some(slot.clone());
    let mut app = App::new();
    app.insert_resource(session.control.clone())
        .insert_resource(session.structure_state.clone())
        .insert_resource(saves)
        .insert_resource(SolutionState {
            entry: WorldEntryMode::PlaySolution,
            ..default()
        })
        .init_resource::<InventoryItems>()
        .init_resource::<UiNavigation>()
        .insert_resource(UiFont(default()))
        .insert_resource(I18n::new(Language::ChineseSimplified))
        .add_message::<session::LoadWorld>()
        .add_observer(handle_completion_choice)
        .add_systems(Update, (check_level_completion, sync_dialog).chain());
    let root = app.world_mut().spawn(Node::default()).id();
    app.insert_resource(PlayingUiRootEntity(root));
    // 给参考产线足够的回合达标，容许调整传送距离或出料间隔。
    let mut reached_nine = false;
    for _ in 0..1000 {
        session.simulate_next_turn_with_logging(false);
        let count = session.structure_state.acceptor_structures()[0].count;
        app.insert_resource(session.control.clone())
            .insert_resource(session.structure_state.clone());
        if count < 10 {
            app.update();
            assert!(
                app.world().resource::<UiNavigation>().modal().is_none(),
                "交付 {count} 件时提前通关"
            );
            reached_nine |= count == 9;
        } else {
            assert_eq!(count, 10);
            app.world_mut().resource_mut::<SaveState>().current =
                Some(SaveSlot::solution("custom", "player"));
            app.update();
            assert!(app.world().resource::<UiNavigation>().modal().is_none());
            app.world_mut().resource_mut::<SaveState>().current = Some(slot.clone());
            app.update();
            break;
        }
    }
    assert!(reached_nine);
    assert_eq!(
        app.world().resource::<UiNavigation>().modal(),
        Some(UiModal::LevelComplete)
    );
    assert!(!app.world().resource::<SimulationState>().running);
    (app, reference)
}

/// 保存在当前窗口完成，正常保存保留通关标记，关闭后同轮不会再弹窗。
#[test]
fn save_keeps_dialog_open_and_disables_repeat_saves() {
    let slot = SaveSlot::solution("campaign-02-welder", "test-completion-threshold");
    let path = slot.storage_path();
    assert!(save_solution(
        &Default::default(),
        &slot,
        &[None; 9],
        None,
        false
    ));
    let original_meta = persistent_storage::read_save_bytes(&path, META_FILE).unwrap();
    let original_layout = persistent_storage::read_save_bytes(&path, BLOCKS_FILE).unwrap();
    let (mut app, reference) = complete_run(&slot);
    let layout = crate::shared::save::world_from_free_blocks(reference.clone());
    assert_eq!(
        persistent_storage::read_save_bytes(&path, META_FILE).unwrap(),
        original_meta
    );
    click(&mut app, Choice::Next);
    assert_eq!(
        app.world().resource::<UiNavigation>().modal(),
        Some(UiModal::ConfirmNextLevel)
    );
    let actions: Vec<_> = app
        .world_mut()
        .query::<&CompletionButton>()
        .iter(app.world())
        .map(|button| button.choice)
        .collect();
    assert_eq!(actions.len(), 2);
    assert!(actions.contains(&Choice::Cancel) && actions.contains(&Choice::SaveAndNext));
    click(&mut app, Choice::Cancel);
    assert_eq!(
        app.world().resource::<UiNavigation>().modal(),
        Some(UiModal::LevelComplete)
    );
    assert_eq!(
        persistent_storage::read_save_bytes(&path, BLOCKS_FILE).unwrap(),
        original_layout
    );
    click(&mut app, Choice::Save);
    assert_eq!(
        app.world().resource::<UiNavigation>().modal(),
        Some(UiModal::LevelComplete)
    );
    let (_, children) = app
        .world_mut()
        .query_filtered::<(&CompletionButton, &Children), With<DisabledButton>>()
        .iter(app.world())
        .find(|(button, _)| button.choice == Choice::Save)
        .unwrap();
    assert!(children.iter().any(|child| {
        app.world()
            .get::<Text>(child)
            .is_some_and(|label| label.0 == app.world().resource::<I18n>().t("level.saved"))
    }));
    let blocks = persistent_storage::read_save_bytes(&path, BLOCKS_FILE).unwrap();
    let saved_blocks = decode_blocks(&blocks).unwrap().factory_blocks;
    assert_eq!(saved_blocks.len(), reference.factory_blocks.len());
    for expected in reference.factory_blocks {
        assert!(
            saved_blocks
                .iter()
                .any(|block| block.pos() == expected.pos()
                    && block.kind == expected.kind
                    && block.facing == expected.facing)
        );
    }
    click(&mut app, Choice::Close);
    app.world_mut().resource_mut::<SimulationState>().running = true;
    app.update();
    assert!(app.world().resource::<SimulationState>().running);
    assert!(app.world().resource::<UiNavigation>().modal().is_none());
    assert!(save_solution(&layout, &slot, &[None; 9], None, false));
    let meta: serde_json::Value =
        serde_json::from_str(&persistent_storage::read_save_text(&path, META_FILE).unwrap())
            .unwrap();
    assert_eq!(meta["completed"], true);
    assert!(delete_save(&slot));
}

/// 未保存时可关闭；选择下一关时必须确认保存，成功后才请求加载。
#[test]
fn leaving_requires_saving_and_targets_the_next_level() {
    let another = SaveSlot::solution("campaign-02-welder", "test-save-and-next");
    let next_slot = SaveSlot::solution("campaign-03-detector", "test-next-target");
    assert!(save_solution(
        &Default::default(),
        &next_slot,
        &[None; 9],
        None,
        false
    ));
    let (mut app, _) = complete_run(&another);
    click(&mut app, Choice::Close);
    assert!(!persistent_storage::save_exists(&another.storage_path()));
    let (mut app, _) = complete_run(&another);
    click(&mut app, Choice::Next);
    assert!(!persistent_storage::save_exists(&another.storage_path()));
    click(&mut app, Choice::SaveAndNext);
    let meta: serde_json::Value = serde_json::from_str(
        &persistent_storage::read_save_text(&another.storage_path(), META_FILE).unwrap(),
    )
    .unwrap();
    assert_eq!(meta["completed"], true);
    assert_eq!(app.world().resource::<UiNavigation>().modal(), None);
    let requests = app.world().resource::<Messages<session::LoadWorld>>();
    assert_eq!(
        requests.get_cursor().read(requests).next().unwrap().slot,
        next_slot
    );
    assert!(delete_save(&another));
    let direct = SaveSlot::solution("campaign-02-welder", "test-next-after-save");
    let (mut app, _) = complete_run(&direct);
    click(&mut app, Choice::Save);
    click(&mut app, Choice::Next);
    assert_eq!(app.world().resource::<UiNavigation>().modal(), None);
    let requests = app.world().resource::<Messages<session::LoadWorld>>();
    assert_eq!(
        requests.get_cursor().read(requests).next().unwrap().slot,
        next_slot
    );
    assert!(delete_save(&direct));
    assert!(delete_save(&next_slot));
}

/// 保存失败时留在确认页，最后一关的下一关按钮不可点击。
#[test]
fn failed_save_and_final_level_stay_in_place() {
    let (mut app, _) = complete_run(&SaveSlot::solution("campaign-02-welder", ""));
    click(&mut app, Choice::Next);
    click(&mut app, Choice::SaveAndNext);
    assert_eq!(
        app.world().resource::<UiNavigation>().modal(),
        Some(UiModal::ConfirmNextLevel)
    );
    assert!(
        app.world()
            .resource::<Messages<session::LoadWorld>>()
            .is_empty()
    );
    let (mut app, _) = complete_run(&SaveSlot::solution(LEVELS.last().unwrap().id, "last-level"));
    assert!(
        app.world_mut()
            .query_filtered::<&CompletionButton, With<DisabledButton>>()
            .iter(app.world())
            .any(|button| button.choice == Choice::Next)
    );
    click(&mut app, Choice::Next);
    assert_eq!(
        app.world().resource::<UiNavigation>().modal(),
        Some(UiModal::LevelComplete)
    );
}
