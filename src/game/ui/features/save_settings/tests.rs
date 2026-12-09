//! 关卡设置的交互、布局与渲染回归。
use super::*;
use crate::game::blocks::BlockKind;
use crate::game::state::{SolutionState, UiPanelId};
use crate::game::ui::core::host::{UiAction, UiInstanceId};
use crate::game::ui::core::runtime::UiPanelContext;
use crate::shared::persistent_storage;
use crate::shared::save::{PuzzleLighting, SaveSlot, read_save_settings};
use crate::shared::save_format::{BLOCKS_FILE, META_FILE, SKYBOX_FILE};

/// 建立表单状态与动作测试环境，不加载窗口、不触碰用户存档。
fn form_app() -> App {
    let mut app = App::new();
    app.insert_resource(I18n::new(crate::shared::i18n::Language::English))
        .init_resource::<UiNavigation>()
        .init_resource::<Assets<Image>>()
        .init_resource::<SolutionState>()
        .init_resource::<PuzzleLighting>()
        .add_plugins(SaveSettingsPlugin);
    app.world_mut()
        .resource_mut::<UiNavigation>()
        .open(UiPanelId::Settings, UiPanelContext::SaveSettingsFromPause);
    app
}

/// 用与真实按钮相同的消息通道分发表单动作。
fn action(app: &mut App, kind: SaveSettingsAction) {
    app.world_mut().write_message(UiAction {
        instance: UiInstanceId::SAVE_SETTINGS,
        kind,
    });
    app.update();
}

/// 黑白名单和清空仅修改草稿，保存前不改变存档和游戏状态。
#[test]
fn draft_changes_commit_together_and_marks_follow_mode() {
    let mut app = form_app();
    let slot = SaveSlot::puzzle("__test_save_settings_draft");
    let path = slot.storage_path();
    let meta = include_bytes!("../../../../../assets/save_templates/default/meta.json");
    let blocks = include_bytes!("../../../../../assets/save_templates/default/blocks.bin");
    let png = include_bytes!("../../../../../assets/save_templates/default/skybox.png");
    for (name, bytes) in [
        (META_FILE, meta.as_slice()),
        (BLOCKS_FILE, blocks.as_slice()),
        (SKYBOX_FILE, png.as_slice()),
    ] {
        persistent_storage::write_ephemeral_save(&path, name, bytes);
    }
    let data = read_save_settings(&slot).unwrap();
    let original_light = data.light_intensity;
    let original_illuminance = app.world().resource::<PuzzleLighting>().illuminance;
    *app.world_mut().resource_mut::<SaveSettingsUiState>() = SaveSettingsUiState {
        slot: Some(slot.clone()),
        data,
        skybox_bytes: Some(png.as_slice().into()),
        edit_mode: true,
        ..default()
    };
    let mark = app
        .world_mut()
        .spawn((
            SaveSettingsFilterMark(BlockKind::Conveyor),
            Text::default(),
            TextColor(Color::WHITE),
        ))
        .id();
    let preview = app
        .world_mut()
        .spawn((SaveSettingsSkyboxPreview, ImageNode::default()))
        .id();
    let slider = app.world_mut().spawn(SaveSettingsLightSlider).id();
    app.update();
    assert_eq!(app.world().get::<Text>(mark).unwrap().0, "");
    action(&mut app, SaveSettingsAction::TogglePaletteEdit);
    action(
        &mut app,
        SaveSettingsAction::ToggleFactoryBlock(BlockKind::Conveyor),
    );
    assert_eq!(app.world().get::<Text>(mark).unwrap().0, "✕");
    action(&mut app, SaveSettingsAction::ToggleFactoryFilterMode);
    assert_eq!(app.world().get::<Text>(mark).unwrap().0, "");
    action(&mut app, SaveSettingsAction::TogglePaletteEdit);
    action(&mut app, SaveSettingsAction::SelectHotbarSlot(4));
    action(
        &mut app,
        SaveSettingsAction::AssignHotbarItem(Some(InventoryItem::LightPanel)),
    );
    action(&mut app, SaveSettingsAction::ResetHotbar);
    assert!(
        app.world()
            .resource::<SaveSettingsUiState>()
            .data
            .solution_hotbar
            .is_none()
    );
    action(
        &mut app,
        SaveSettingsAction::AssignHotbarItem(Some(InventoryItem::LightPanel)),
    );
    action(
        &mut app,
        SaveSettingsAction::AssignHotbarItem(Some(InventoryItem::Block(BlockKind::Welder))),
    );
    action(&mut app, SaveSettingsAction::SelectHotbarSlot(4));
    action(&mut app, SaveSettingsAction::SelectHotbarSlot(1));
    action(&mut app, SaveSettingsAction::AssignHotbarItem(None));
    assert!(read_save_settings(&slot).unwrap().solution_hotbar.is_none());
    app.world_mut().trigger(bevy::ui_widgets::ValueChange {
        source: slider,
        value: 12.0f32,
        is_final: false,
    });
    action(&mut app, SaveSettingsAction::ClearSkybox);
    assert_eq!(
        app.world().get::<ImageNode>(preview).unwrap().color,
        Color::NONE
    );
    assert!(persistent_storage::read_save_asset(&path, SKYBOX_FILE).is_some());
    assert_eq!(
        read_save_settings(&slot).unwrap().factory_block_filter.mode,
        FactoryBlockFilterMode::Blacklist
    );
    assert_eq!(
        read_save_settings(&slot).unwrap().light_intensity,
        original_light
    );
    assert!(
        app.world()
            .resource::<SolutionState>()
            .factory_block_filter
            .is_none()
    );
    assert_eq!(
        app.world().resource::<PuzzleLighting>().illuminance,
        original_illuminance
    );
    action(&mut app, SaveSettingsAction::Save);
    let saved = read_save_settings(&slot).unwrap();
    assert_eq!(
        saved.factory_block_filter.mode,
        FactoryBlockFilterMode::Whitelist
    );
    assert_eq!(saved.factory_block_filter.kinds, vec![BlockKind::Conveyor]);
    assert!(!saved.factory_block_filter.allows(BlockKind::Welder));
    let hotbar = saved.solution_hotbar.unwrap();
    assert_eq!(
        hotbar[4],
        Some(crate::shared::save::SavedHotbarItem::LightPanel)
    );
    assert_eq!(hotbar[1], None);
    assert_eq!(
        app.world().resource::<SolutionState>().solution_hotbar,
        Some(hotbar)
    );
    assert_eq!(saved.light_intensity, 12000.0);
    assert!(persistent_storage::read_save_asset(&path, SKYBOX_FILE).is_none());
    assert_eq!(
        app.world().resource::<PuzzleLighting>().illuminance,
        12000.0
    );
    let feedback = app.world().resource::<SaveSettingsUiState>();
    assert!(!feedback.status_error && !feedback.status.is_empty());
    assert!(crate::shared::save::save_puzzle(
        &crate::game::world::grid::WorldBlocks::default(),
        &slot,
        &crate::shared::save::SavedHotbar::default(),
        None,
    ));
    let loaded = crate::shared::save::load_world(&mut Default::default(), &slot).unwrap();
    assert_eq!(loaded.solution_hotbar, Some(hotbar));
    assert_ne!(loaded.hotbar, loaded.solution_hotbar);
    assert!(persistent_storage::read_save_asset(&path, SKYBOX_FILE).is_none());
    action(
        &mut app,
        SaveSettingsAction::ToggleFactoryBlock(BlockKind::Conveyor),
    );
    assert_eq!(app.world().get::<Text>(mark).unwrap().0, "");
    use crate::shared::save::SkyPreset;
    action(
        &mut app,
        SaveSettingsAction::ApplySkyPreset(SkyPreset::Nebula),
    );
    let direction = app
        .world()
        .resource::<SaveSettingsUiState>()
        .data
        .light_direction;
    assert_eq!(
        app.world()
            .resource::<SaveSettingsUiState>()
            .data
            .light_intensity,
        5200.0
    );
    assert_eq!(read_save_settings(&slot).unwrap().sky_preset, None);
    action(
        &mut app,
        SaveSettingsAction::SetSkyBackground(Some(SkyPreset::DeepSpace)),
    );
    assert_eq!(
        app.world()
            .resource::<SaveSettingsUiState>()
            .data
            .light_direction,
        direction
    );
    assert_eq!(
        app.world()
            .resource::<SaveSettingsUiState>()
            .data
            .light_intensity,
        5200.0
    );
    app.world_mut().trigger(bevy::ui_widgets::ValueChange {
        source: slider,
        value: 7.0f32,
        is_final: true,
    });
    action(&mut app, SaveSettingsAction::Save);
    let saved = read_save_settings(&slot).unwrap();
    assert_eq!(saved.light_intensity, 7000.0);
    assert_eq!(saved.sky_preset, Some(SkyPreset::DeepSpace));
    assert_eq!(
        app.world().resource::<PuzzleLighting>().sky_preset,
        saved.sky_preset
    );
    // 测试环境没有 StoragePlugin，不会落盘；移除内存中的独立测试槽位。
    persistent_storage::remove_save_folder(&path);
}

/// 文件取消和错误不覆盖草稿，有效 PNG 只解码一次并复用预览句柄。
#[test]
fn file_selection_validates_without_reloading_unchanged_preview() {
    let mut app = form_app();
    let preview = app
        .world_mut()
        .spawn((SaveSettingsSkyboxPreview, ImageNode::default()))
        .id();
    let mut first = None;
    for selection in [
        Ok(Some(
            include_bytes!("../../../../../assets/skybox.png").to_vec(),
        )),
        Ok(None),
        Ok(Some(vec![1, 2, 3])),
    ] {
        let (sender, receiver) = std::sync::mpsc::channel();
        app.world_mut()
            .resource_mut::<SaveSettingsUiState>()
            .file_picker = Some(std::sync::Mutex::new(receiver));
        sender.send(selection).unwrap();
        app.update();
        let current = app
            .world()
            .resource::<SaveSettingsSkyboxPreviewCache>()
            .handle
            .clone();
        assert!(current.is_some());
        if let Some(first) = &first {
            assert_eq!(Some(first), current.as_ref());
        } else {
            first = current;
        }
    }
    assert!(app.world().resource::<SaveSettingsUiState>().status_error);
    let before = app.world().get::<ImageNode>(preview).unwrap().image.clone();
    action(&mut app, SaveSettingsAction::ToggleFactoryFilterMode);
    assert_eq!(before, app.world().get::<ImageNode>(preview).unwrap().image);
}

/// 真实布局验证窄屏换行、4:3 预览、图标上的过滤标记和始终可见的总保存按钮。
#[test]
fn responsive_form_keeps_preview_ratio_and_footer_visible() {
    use super::view::{SaveSettingsNumberField, SaveSettingsSpawnCtx, spawn_save_settings_panel};
    use crate::game::ui::access::enter_ui_world;
    use bevy::asset::{AssetApp, AssetPlugin};
    use bevy::camera::{ComputedCameraValues, RenderTarget, RenderTargetInfo, Viewport};
    for (width, height) in [(1200, 900), (390, 700)] {
        let mut app = form_app();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::input::InputPlugin,
            bevy::window::WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            },
            bevy::transform::TransformPlugin,
            bevy::image::ImagePlugin::default(),
            bevy::mesh::MeshPlugin,
            bevy::camera::visibility::VisibilityPlugin,
            bevy::text::TextPlugin,
            bevy::ui::UiPlugin,
            bevy::input_focus::InputFocusPlugin,
            bevy::input_focus::InputDispatchPlugin,
            bevy::picking::DefaultPickingPlugins,
            bevy::ui_widgets::TextInputPlugin,
        ))
        .init_asset::<TextureAtlasLayout>()
        .insert_resource(crate::game::ui::components::UiIconAssets {
            rules: Handle::default(),
            close: Handle::default(),
            crosshair: Handle::default(),
            edit: Handle::default(),
            delete: Handle::default(),
        })
        .insert_resource(crate::game::ui::systems::UiFont(Handle::default()));
        app.world_mut().spawn((
            Camera2d,
            bevy::ui::IsDefaultUiCamera,
            RenderTarget::None {
                size: UVec2::new(width, height),
            },
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(width, height),
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: UVec2::new(width, height),
                    ..default()
                }),
                ..default()
            },
        ));
        app.world_mut()
            .resource_mut::<SaveSettingsUiState>()
            .data
            .factory_block_filter
            .kinds
            .push(BlockKind::Conveyor);
        let view = SaveSettingsSpawnCtx {
            data: default(),
            edit_mode: true,
        };
        {
            let _scope = enter_ui_world(app.world());
            let locale = app.world().resource::<I18n>().clone();
            app.world_mut()
                .commands()
                .spawn(Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                })
                .with_children(|root| spawn_save_settings_panel(root, &view, &locale));
            app.world_mut().flush();
        }
        app.finish();
        app.cleanup();
        for _ in 0..4 {
            app.update();
        }
        let world = app.world_mut();
        let preview = world
            .query_filtered::<&ComputedNode, With<SaveSettingsSkyboxPreview>>()
            .single(world)
            .unwrap();
        assert!(
            preview.size().x > 100.0,
            "preview has no width: {:?}",
            preview.size()
        );
        assert!((preview.size().x / preview.size().y - 4.0 / 3.0).abs() < 0.02);
        assert_eq!(
            world
                .query::<&SaveSettingsNumberField>()
                .iter(world)
                .count(),
            8
        );
        for page in [types::ScenePage::Environment, types::ScenePage::Spawn] {
            app.world_mut().resource_mut::<SaveSettingsUiState>().page = page;
            app.update();
            let world = app.world_mut();
            for (field, computed, transform) in world
                .query::<(&SaveSettingsNumberField, &ComputedNode, &UiGlobalTransform)>()
                .iter(world)
            {
                let light = matches!(
                    field,
                    SaveSettingsNumberField::LightX
                        | SaveSettingsNumberField::LightY
                        | SaveSettingsNumberField::LightZ
                );
                if light != (page == types::ScenePage::Environment) {
                    continue;
                }
                assert!(computed.size().x > 40.0, "input {field:?} collapsed");
                let bounds = transform.translation.x + computed.size().x / 2.0;
                assert!(
                    bounds <= width as f32,
                    "input {field:?} outside viewport: {bounds}"
                );
            }
        }
        app.world_mut().resource_mut::<SaveSettingsUiState>().page = types::ScenePage::Loadout;
        app.update();
        let world = app.world_mut();
        let (node, transform) = world
            .query::<(&SaveSettingsAction, &ComputedNode, &UiGlobalTransform)>()
            .iter(world)
            .find(|(action, _, _)| **action == SaveSettingsAction::Save)
            .map(|(_, node, transform)| (node, transform))
            .unwrap();
        assert!(node.size().y >= 30.0);
        assert!(transform.translation.y + node.size().y / 2.0 <= height as f32);
        assert!(transform.translation.y - node.size().y / 2.0 >= 0.0);
        let (mark, parent, mark_pos, mark_node) = world
            .query::<(
                &SaveSettingsFilterMark,
                &ChildOf,
                &UiGlobalTransform,
                &bevy::ui::ComputedStackIndex,
            )>()
            .iter(world)
            .find(|(mark, ..)| mark.0 == BlockKind::Conveyor)
            .unwrap();
        let (kind, parent, center, mark_order) =
            (mark.0, parent.parent(), mark_pos.translation, mark_node.0);
        let (_, _, icon, icon_pos) = world
            .query::<(
                &SaveSettingsItemIcon,
                &ChildOf,
                &bevy::ui::ComputedStackIndex,
                &UiGlobalTransform,
            )>()
            .iter(world)
            .find(|(icon, owner, _, _)| {
                **icon == SaveSettingsItemIcon::Item(InventoryItem::Block(kind))
                    && owner.parent() == parent
            })
            .unwrap();
        assert!(center.distance(icon_pos.translation) < 2.0);
        assert!(mark_order > icon.0);
    }
}
/// GPU 回读真实表单，按环境变量导出顶部和底部画面供排版检查。
#[test]
#[ignore = "需要原生 GPU，用于存档设置的文字和布局截图"]
#[cfg(not(target_arch = "wasm32"))]
fn save_settings_gpu_preview() {
    use super::view::{SaveSettingsSpawnCtx, spawn_save_settings_panel};
    use crate::game::ui::access::enter_ui_world;
    use bevy::audio::AudioPlugin;
    use bevy::camera::RenderTarget;
    use bevy::render::{
        RenderPlugin,
        pipelined_rendering::PipelinedRenderingPlugin,
        render_resource::TextureFormat,
        renderer::RenderDevice,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    };
    use bevy::winit::WinitPlugin;
    let mut app = form_app();
    app.add_plugins(
        DefaultPlugins
            .set(bevy::window::WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .disable::<AudioPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(crate::game::ui::components::UiSurfacePlugin)
    .insert_resource(I18n::new(crate::shared::i18n::Language::ChineseSimplified))
    .init_resource::<crate::shared::config::GameConfig>()
    .insert_resource(crate::shared::touch_profile::TouchProfile { enabled: false })
    .add_plugins(crate::game::ui::features::settings::SettingsPlugin)
    .add_systems(
        Update,
        (
            crate::game::ui::systems::apply_ui_font,
            crate::game::ui::components::update_button_styles,
            crate::game::ui::components::update_input_surfaces,
        ),
    );
    let font = app
        .world()
        .resource::<AssetServer>()
        .load("fonts/MiSansVF.ttf");
    app.insert_resource(crate::game::ui::systems::UiFont(font));
    let close = app
        .world()
        .resource::<AssetServer>()
        .load("ui/icons/close.png");
    let rules = crate::game::ui::components::create_ui_rules(
        &mut app.world_mut().resource_mut::<Assets<Image>>(),
    );
    app.insert_resource(crate::game::ui::components::UiIconAssets {
        rules,
        close,
        crosshair: Handle::default(),
        edit: Handle::default(),
        delete: Handle::default(),
    });
    app.world_mut()
        .resource_mut::<SaveSettingsUiState>()
        .skybox_bytes = Some(
        include_bytes!("../../../../../assets/skybox.png")
            .as_slice()
            .into(),
    );
    app.world_mut()
        .resource_mut::<SaveSettingsUiState>()
        .data
        .factory_block_filter
        .kinds = vec![BlockKind::Conveyor, BlockKind::Welder];
    app.finish();
    app.cleanup();
    let target = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            1280,
            1000,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    app.world_mut().spawn((
        Camera2d,
        bevy::ui::IsDefaultUiCamera,
        RenderTarget::Image(target.clone().into()),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.08, 0.10, 0.12)),
            ..default()
        },
    ));
    let view = SaveSettingsSpawnCtx {
        data: app.world().resource::<SaveSettingsUiState>().data.clone(),
        edit_mode: true,
    };
    let locale = app.world().resource::<I18n>().clone();
    {
        let _scope = enter_ui_world(app.world());
        app.world_mut()
            .commands()
            .spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            })
            .with_children(|root| spawn_save_settings_panel(root, &view, &locale));
        app.world_mut().flush();
    }
    // 使用项目现有的预烘焙图标，避免测试依赖整个世界场景初始化。
    let icons: Vec<_> = app
        .world_mut()
        .query::<(Entity, &SaveSettingsItemIcon)>()
        .iter(app.world())
        .filter_map(|(entity, marker)| match marker {
            SaveSettingsItemIcon::Item(InventoryItem::Block(kind)) => Some((entity, *kind)),
            _ => None,
        })
        .collect();
    app.update();
    for (entity, kind) in icons {
        if let Some(path) = crate::game::world::rendering::baked_block_icon_relpath(kind) {
            let handle = app.world().resource::<AssetServer>().load(path);
            app.world_mut()
                .entity_mut(entity)
                .insert(ImageNode::new(handle));
        }
    }
    // 保存 GPU 回读结果，供截图验证与导出使用。
    #[derive(Resource, Default)]
    struct Capture(Option<Image>);
    app.init_resource::<Capture>();
    // 原生焦点驱动输入框状态，不靠截图专用样式替换。
    let input = app
        .world_mut()
        .query_filtered::<Entity, With<super::view::SaveSettingsNumberField>>()
        .iter(app.world())
        .next()
        .unwrap();
    app.world_mut()
        .resource_mut::<bevy::input_focus::InputFocus>()
        .set(input, bevy::input_focus::FocusCause::Navigated);
    for page in [
        "top",
        "bottom",
        "tabs",
        "tabs-active",
        "inventory",
        "inventory-touch",
    ] {
        if page.starts_with("inventory") {
            use crate::game::ui::components::ButtonSkin;
            use crate::game::ui::features::inventory::InventoryTabButton;
            use crate::game::ui::types::{FreeInventoryTab, InventorySlot, SlotArea};
            let panels: Vec<_> = app
                .world_mut()
                .query_filtered::<Entity, With<crate::game::ui::types::PanelWindow>>()
                .iter(app.world())
                .collect();
            for panel in panels {
                app.world_mut().despawn(panel);
            }
            {
                let _scope = enter_ui_world(app.world());
                app.world_mut()
                    .commands()
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    })
                    .with_children(|root| {
                        crate::game::ui::screens::spawn_inventory_panel(
                            &locale,
                            root,
                            crate::game::state::BuilderMode::Edit,
                            crate::game::state::WorldEntryMode::Free,
                            crate::shared::touch_profile::TouchProfile {
                                enabled: page == "inventory-touch",
                            },
                        );
                    });
                app.world_mut().flush();
            }
            for (mut node, mut visibility) in app
                .world_mut()
                .query_filtered::<(&mut Node, &mut Visibility), With<crate::game::ui::types::PanelWindow>>()
                .iter_mut(app.world_mut())
            {
                node.display = Display::Flex;
                *visibility = Visibility::Visible;
            }
            for (tab, mut skin) in app
                .world_mut()
                .query::<(&InventoryTabButton, &mut ButtonSkin)>()
                .iter_mut(app.world_mut())
            {
                skin.selected = tab.0 == FreeInventoryTab::Play;
            }
            for _ in 0..4 {
                app.update();
            }
            // 用同一份方块目录和预烘焙 PNG 校验图标在两种背包布局中的实际占位。
            let items = crate::game::ui::types::InventoryItems::for_solution(None, None);
            let icons = app
                .world_mut()
                .query::<(&InventorySlot, &Children)>()
                .iter(app.world())
                .filter_map(|(slot, children)| {
                    let item = match slot.area {
                        SlotArea::Hotbar => items.hotbar[slot.index],
                        SlotArea::Backpack => items.backpack[slot.index],
                    }?;
                    use crate::game::world::rendering::{
                        LIGHT_PANEL_ICON_RELPATH, SELECTION_ICON_RELPATH, baked_block_icon_relpath,
                    };
                    let path = match item {
                        InventoryItem::Block(kind) => baked_block_icon_relpath(kind)?,
                        InventoryItem::Area(_) => SELECTION_ICON_RELPATH,
                        InventoryItem::LightPanel => LIGHT_PANEL_ICON_RELPATH,
                    };
                    Some((children[0], path))
                })
                .collect::<Vec<_>>();
            for (entity, path) in icons {
                let handle = app.world().resource::<AssetServer>().load(path);
                app.world_mut()
                    .entity_mut(entity)
                    .insert(ImageNode::new(handle));
            }
            let columns = if page == "inventory-touch" { 9 } else { 10 };
            let mut slots: Vec<_> = app
                .world_mut()
                .query::<(&InventorySlot, &UiGlobalTransform)>()
                .iter(app.world())
                .filter(|(slot, _)| slot.area == SlotArea::Backpack)
                .map(|(slot, transform)| (slot.index, transform.translation.y))
                .collect();
            slots.sort_by_key(|(index, _)| *index);
            assert_eq!(slots.len(), 27);
            for (index, y) in &slots {
                if *index < columns {
                    assert!((y - slots[0].1).abs() < 1.0);
                } else {
                    assert!(*y > slots[0].1 + 1.0);
                }
            }
        }
        if page == "tabs" {
            let panels: Vec<_> = app
                .world_mut()
                .query_filtered::<Entity, With<crate::game::ui::types::PanelWindow>>()
                .iter(app.world())
                .collect();
            for panel in panels {
                app.world_mut().despawn(panel);
            }
            app.world_mut()
                .resource_mut::<UiNavigation>()
                .open(UiPanelId::Settings, UiPanelContext::SettingsFromPause);
            let config = app
                .world()
                .resource::<crate::shared::config::GameConfig>()
                .clone();
            {
                let _scope = enter_ui_world(app.world());
                app.world_mut()
                    .commands()
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    })
                    .with_children(|root| {
                        crate::game::ui::screens::spawn_settings_panel(
                            &locale, root, &config, false,
                        )
                    });
                app.world_mut().flush();
            }
            let hovered: Vec<_> = app
                .world_mut()
                .query::<(Entity, &crate::game::ui::features::settings::SettingsAction)>()
                .iter(app.world())
                .filter(|(_, action)| {
                    **action == crate::game::ui::features::settings::SettingsAction::TabGraphics
                })
                .map(|(entity, _)| entity)
                .collect();
            for entity in hovered {
                app.world_mut()
                    .entity_mut(entity)
                    .insert(bevy::picking::hover::Hovered(true));
            }
        }
        if page == "bottom" {
            app.world_mut().resource_mut::<SaveSettingsUiState>().page = types::ScenePage::Loadout;
            for mut scroll in app
                .world_mut()
                .query_filtered::<&mut ScrollPosition, With<bevy::ui_widgets::ScrollArea>>()
                .iter_mut(app.world_mut())
            {
                scroll.y = 100_000.0;
            }
        }
        for _ in 0..50 {
            app.update();
            app.world()
                .resource::<RenderDevice>()
                .poll(bevy::render::render_resource::PollType::Wait {
                    submission_index: None,
                    timeout: None,
                })
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if page.starts_with("tabs") {
            use bevy::picking::pointer::{Location, PointerAction, PointerId, PointerInput};
            let hovered_action = if page == "tabs-active" {
                crate::game::ui::features::settings::SettingsAction::TabAudio
            } else {
                crate::game::ui::features::settings::SettingsAction::TabGraphics
            };
            if page == "tabs-active" {
                let position = app
                    .world_mut()
                    .query::<(
                        &crate::game::ui::features::settings::SettingsAction,
                        &UiGlobalTransform,
                    )>()
                    .iter(app.world())
                    .find(|(action, _)| {
                        **action == crate::game::ui::features::settings::SettingsAction::TabGraphics
                    })
                    .unwrap()
                    .1
                    .translation;
                for action in [
                    PointerAction::Press(bevy::picking::pointer::PointerButton::Primary),
                    PointerAction::Release(bevy::picking::pointer::PointerButton::Primary),
                ] {
                    app.world_mut().write_message(PointerInput::new(
                        PointerId::Mouse,
                        Location {
                            target: RenderTarget::Image(target.clone().into())
                                .normalize(None)
                                .unwrap(),
                            position,
                        },
                        action,
                    ));
                    app.update();
                }
                assert!(
                    *app.world()
                        .resource::<crate::game::ui::features::settings::SettingsTab>()
                        == crate::game::ui::features::settings::SettingsTab::Graphics
                );
            }
            let (entity, position) = app
                .world_mut()
                .query::<(
                    Entity,
                    &crate::game::ui::features::settings::SettingsAction,
                    &UiGlobalTransform,
                )>()
                .iter(app.world())
                .find(|(_, action, _)| **action == hovered_action)
                .map(|(entity, _, transform)| (entity, transform.translation))
                .unwrap();
            app.world_mut().write_message(PointerInput::new(
                PointerId::Mouse,
                Location {
                    target: RenderTarget::Image(target.clone().into())
                        .normalize(None)
                        .unwrap(),
                    position,
                },
                PointerAction::Move { delta: Vec2::ZERO },
            ));
            for _ in 0..4 {
                app.update();
            }
            assert_eq!(
                app.world()
                    .get::<crate::game::ui::components::FaceColor>(entity)
                    .unwrap()
                    .0,
                crate::game::ui::components::BUTTON_HOVER_BG
            );
        }
        app.world_mut().resource_mut::<Capture>().0 = None;
        app.world_mut()
            .spawn(Screenshot::image(target.clone()))
            .observe(
                |event: On<ScreenshotCaptured>, mut capture: ResMut<Capture>| {
                    capture.0 = Some(event.image.clone());
                },
            );
        for _ in 0..20 {
            app.update();
            app.world()
                .resource::<RenderDevice>()
                .poll(bevy::render::render_resource::PollType::Wait {
                    submission_index: None,
                    timeout: None,
                })
                .unwrap();
            if app.world().resource::<Capture>().0.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let image = app
            .world()
            .resource::<Capture>()
            .0
            .clone()
            .expect("UI screenshot timed out")
            .try_into_dynamic()
            .unwrap()
            .to_rgba8();
        assert!(
            image
                .pixels()
                .filter(|pixel| pixel[0] > 100 && pixel[1] > 100 && pixel[2] > 100)
                .count()
                > 1000,
            "UI text was not rendered"
        );
        if let Ok(base) = std::env::var("OIF_SAVE_SETTINGS_TEST_IMAGE") {
            image.save(format!("{base}-{page}.png")).unwrap();
        }
    }
}
