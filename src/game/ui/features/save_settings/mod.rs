mod mount;
pub(crate) use mount::mount_save_settings;
mod actions;
pub mod types;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageFormat, ImageSampler, ImageType};
use bevy::prelude::*;

pub use actions::{dispatch_save_settings_actions, emit_save_settings_actions};
pub use types::{SaveSettingsSkyboxPreviewCache, SaveSettingsUiState};

use crate::game::ui::components::position_slider_thumb;
use crate::game::ui::core::runtime::UiNavigation;
use crate::game::ui::screens::SKY_PRESETS;
use crate::game::ui::screens::{
    MAX_LIGHT_INTENSITY, SaveSettingsFilterMark, SaveSettingsItemIcon, SaveSettingsLightSlider,
    SaveSettingsSkyboxPreview, SaveSettingsSliderPart, SaveSettingsValueText,
};
use crate::game::ui::types::{InventoryItem, InventoryItems};
use crate::game::world::rendering::BlockIconAssets;
use crate::shared::i18n::I18n;
use crate::shared::save::FactoryBlockFilterMode;
use types::SaveSettingsAction;

/// 存档设置页功能插件，草稿和原生控件由单向状态驱动。
pub struct SaveSettingsPlugin;

impl Plugin for SaveSettingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<crate::game::ui::core::host::UiAction<SaveSettingsAction>>()
            .init_resource::<SaveSettingsUiState>()
            .init_resource::<SaveSettingsSkyboxPreviewCache>()
            .add_observer(emit_save_settings_actions)
            .add_observer(actions::light_slider_changed)
            .add_systems(
                Update,
                (dispatch_save_settings_actions, update_save_settings_ui)
                    .chain()
                    .in_set(crate::game::schedule::GameSet::Menus),
            );
    }
}

/// 从草稿更新预览、模式、选中标记与操作反馈，图片只在内容变化时解码。
pub fn update_save_settings_ui(
    mut commands: Commands,
    locale: Res<I18n>,
    navigation: Res<UiNavigation>,
    mut state: ResMut<SaveSettingsUiState>,
    mut preview_cache: ResMut<SaveSettingsSkyboxPreviewCache>,
    block_icons: Option<Res<BlockIconAssets>>,
    mut preview: Query<&mut ImageNode, With<SaveSettingsSkyboxPreview>>,
    mut images: ResMut<Assets<Image>>,
    mut values: Query<
        (Ref<SaveSettingsValueText>, &mut Text, &mut TextColor),
        Without<SaveSettingsFilterMark>,
    >,
    mut block_images: Query<
        (Ref<SaveSettingsItemIcon>, &mut ImageNode),
        Without<SaveSettingsSkyboxPreview>,
    >,
    mut marks: Query<
        (Ref<SaveSettingsFilterMark>, &mut Text, &mut TextColor),
        Without<SaveSettingsValueText>,
    >,
    mut buttons: Query<(
        Entity,
        &SaveSettingsAction,
        &mut Node,
        &mut BorderColor,
        Has<bevy::ui::InteractionDisabled>,
    )>,
    mut slider_parts: Query<(&SaveSettingsSliderPart, &mut Node), Without<SaveSettingsAction>>,
    added_preview: Query<(), Added<SaveSettingsSkyboxPreview>>,
    edited_inputs: Query<(), Changed<bevy::text::EditableText>>,
    slider: Query<&bevy::ui_widgets::SliderValue, With<SaveSettingsLightSlider>>,
) {
    let locale_changed = locale.is_changed();
    if !navigation.is_save_settings_open() {
        return;
    }
    if let Some(checkpoint) = state.checkpoint {
        use crate::shared::persistent_storage::WriteStatus;
        match checkpoint.status() {
            WriteStatus::Pending => {}
            WriteStatus::Committed => {
                state.checkpoint = None;
                state.status = locale.t("save_settings.saved").into();
                state.status_error = false;
            }
            WriteStatus::Failed if !state.status_error => {
                state.status = locale.t("toast.storage_write_failed").into();
                state.status_error = true;
            }
            WriteStatus::Failed => {}
        }
    }
    // 新面板替换接收端后，旧对话框返回的文件不会落入另一个存档。
    let selection =
        state
            .file_picker
            .as_ref()
            .and_then(|receiver| match receiver.lock().ok()?.try_recv() {
                Ok(result) => Some(result),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some(Err(locale.t("save_settings.picker_failed").to_owned()))
                }
            });
    if let Some(selection) = selection {
        state.file_picker = None;
        state.status.clear();
        state.status_error = false;
        match selection {
            Ok(Some(bytes)) => {
                let image = Image::from_buffer(
                    &bytes,
                    ImageType::Format(ImageFormat::Png),
                    CompressedImageFormats::NONE,
                    true,
                    ImageSampler::Default,
                    RenderAssetUsages::default(),
                );
                match image {
                    Ok(image)
                        if image.width() > 0
                            && image.width() % 4 == 0
                            && image.height() % 3 == 0
                            && image.width() / 4 == image.height() / 3 =>
                    {
                        let bytes: std::sync::Arc<[u8]> = bytes.into();
                        preview_cache.source = Some(bytes.clone());
                        preview_cache.handle = Some(images.add(image));
                        state.skybox_bytes = Some(bytes);
                        state.data.sky_preset = None;
                        state.skybox_dirty = true;
                    }
                    _ => {
                        state.status = locale.t("save_settings.invalid_skybox").to_owned();
                        state.status_error = true;
                    }
                }
            }
            Err(error) => {
                state.status = format!("{} {error}", locale.t("save_settings.picker_failed"));
                state.status_error = true;
            }
            Ok(None) => {}
        }
    } else if !edited_inputs.is_empty() && !state.status_error && !state.status.is_empty() {
        state.status.clear();
    }
    let source_changed = match (&preview_cache.source, &state.skybox_bytes) {
        (Some(cached), Some(current)) => !std::sync::Arc::ptr_eq(cached, current),
        (None, None) => false,
        _ => true,
    };
    if source_changed {
        preview_cache.source.clone_from(&state.skybox_bytes);
        preview_cache.handle = state.skybox_bytes.as_deref().and_then(|bytes| {
            Image::from_buffer(
                bytes,
                ImageType::Format(ImageFormat::Png),
                CompressedImageFormats::NONE,
                true,
                ImageSampler::Default,
                RenderAssetUsages::default(),
            )
            .ok()
            .map(|image| images.add(image))
        });
    }
    if preview_cache.is_changed() || state.is_changed() || !added_preview.is_empty() {
        for mut image in &mut preview {
            *image = preview_cache
                .handle
                .as_ref()
                .filter(|_| state.data.sky_preset.is_none())
                .cloned()
                .map(ImageNode::new)
                .unwrap_or(ImageNode {
                    color: Color::NONE,
                    ..default()
                });
        }
    }
    let icons_changed = block_icons.as_ref().is_some_and(|icons| icons.is_changed());
    let state_changed = state.is_changed();
    let mut hotbar = None;
    for (marker, mut image) in &mut block_images {
        let item = match *marker {
            SaveSettingsItemIcon::Item(item) if icons_changed || marker.is_added() => Some(item),
            SaveSettingsItemIcon::Slot(index)
                if state_changed || icons_changed || marker.is_added() =>
            {
                hotbar.get_or_insert_with(|| {
                    InventoryItems::for_solution(
                        Some(&state.data.factory_block_filter),
                        state.data.solution_hotbar,
                    )
                    .hotbar
                })[index]
            }
            _ => continue,
        };
        *image = block_icons
            .as_deref()
            .and_then(|icons| match item? {
                InventoryItem::Block(kind) => icons.get(kind),
                InventoryItem::Area(_) => icons.selection(),
                InventoryItem::LightPanel => icons.light_panel(),
            })
            .map(ImageNode::new)
            .unwrap_or(ImageNode {
                color: Color::NONE,
                ..default()
            });
    }
    let whitelist = state.data.factory_block_filter.mode == FactoryBlockFilterMode::Whitelist;
    for (marker, mut text, mut color) in &mut marks {
        if !state_changed && !marker.is_added() {
            continue;
        }
        let selected = state.data.factory_block_filter.kinds.contains(&marker.0);
        text.set_if_neq(Text::new(if !selected {
            ""
        } else if whitelist {
            "✓"
        } else {
            "✕"
        }));
        color.set_if_neq(TextColor(if whitelist {
            Color::srgb(0.35, 0.92, 0.52)
        } else {
            Color::srgb(1.0, 0.35, 0.35)
        }));
    }
    for (marker, mut text, mut color) in &mut values {
        if !state_changed && !locale_changed && !marker.is_added() {
            continue;
        }
        let next = match *marker {
            SaveSettingsValueText::LightIntensity => format!(
                "{:.0} lx  ·  0 – {:.0} lx",
                state.data.light_intensity, MAX_LIGHT_INTENSITY
            ),
            SaveSettingsValueText::FilterMode => locale
                .t(if whitelist {
                    "save_settings.whitelist"
                } else {
                    "save_settings.blacklist"
                })
                .to_owned(),
            SaveSettingsValueText::FilterHint => locale
                .t(if whitelist {
                    "save_settings.whitelist_hint"
                } else {
                    "save_settings.blacklist_hint"
                })
                .to_owned(),
            SaveSettingsValueText::SkyboxAction => locale
                .t(if state.file_picker.is_some() {
                    "save_settings.selecting"
                } else if state.skybox_bytes.is_some() {
                    "save_settings.replace_skybox"
                } else {
                    "save_settings.upload_skybox"
                })
                .to_owned(),
            SaveSettingsValueText::SkyboxEmpty => {
                if let Some(preset) = state.data.sky_preset {
                    SKY_PRESETS
                        .iter()
                        .find(|(candidate, _)| *candidate == preset)
                        .map(|(_, key)| locale.t(key).to_owned())
                        .unwrap_or_default()
                } else if state.skybox_bytes.is_none() {
                    locale.t("save_settings.no_skybox").to_owned()
                } else {
                    String::new()
                }
            }
            SaveSettingsValueText::Status => {
                if state.file_picker.is_some() {
                    locale.t("save_settings.selecting").to_owned()
                } else {
                    state.status.clone()
                }
            }
        };
        text.set_if_neq(Text::new(next));
        if matches!(*marker, SaveSettingsValueText::Status) {
            color.set_if_neq(TextColor(if state.status_error {
                Color::srgb(1.0, 0.50, 0.42)
            } else {
                Color::srgb(0.58, 0.87, 0.67)
            }));
        }
    }
    for (entity, action, mut node, mut border, disabled) in &mut buttons {
        match action {
            SaveSettingsAction::SelectHotbarSlot(index) if state_changed || node.is_added() => {
                border.set_if_neq(BorderColor::all(if state.selected_hotbar_slot == *index {
                    Color::srgb(1.0, 0.8, 0.36)
                } else {
                    Color::srgb(0.19, 0.18, 0.18)
                }));
            }
            SaveSettingsAction::AssignHotbarItem(Some(InventoryItem::Block(kind)))
                if state_changed || node.is_added() =>
            {
                let display = if state.data.factory_block_filter.allows(*kind) {
                    Display::Flex
                } else {
                    Display::None
                };
                if node.display != display {
                    node.display = display;
                }
            }
            _ => {}
        }
        if *action == SaveSettingsAction::ClearSkybox {
            let display = if state.skybox_bytes.is_some() {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
        }
        if matches!(
            action,
            SaveSettingsAction::Save
                | SaveSettingsAction::UploadSkybox
                | SaveSettingsAction::ClearSkybox
                | SaveSettingsAction::ApplySkyPreset(_)
                | SaveSettingsAction::SetSkyBackground(_)
        ) {
            let pending = state.file_picker.is_some();
            if pending && !disabled {
                commands
                    .entity(entity)
                    .insert(bevy::ui::InteractionDisabled);
            } else if !pending && disabled {
                commands
                    .entity(entity)
                    .remove::<bevy::ui::InteractionDisabled>();
            }
        }
    }
    if let Ok(value) = slider.single() {
        for (part, mut node) in &mut slider_parts {
            if part.0 {
                position_slider_thumb(&mut node, value.0);
            } else {
                let width = Val::Percent(value.0.clamp(0.0, 100.0));
                if node.width != width {
                    node.width = width;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
        action(
            &mut app,
            SaveSettingsAction::ToggleFactoryBlock(BlockKind::Conveyor),
        );
        assert_eq!(app.world().get::<Text>(mark).unwrap().0, "✕");
        action(&mut app, SaveSettingsAction::ToggleFactoryFilterMode);
        assert_eq!(app.world().get::<Text>(mark).unwrap().0, "✓");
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
        use crate::game::ui::access::enter_ui_world;
        use crate::game::ui::screens::{
            SaveSettingsNumberField, SaveSettingsSpawnCtx, save_settings_panel_size,
            spawn_save_settings_panel,
        };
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
            let (panel_w, panel_h) = save_settings_panel_size(width as f32, height as f32, 1.0);
            let view = SaveSettingsSpawnCtx {
                data: default(),
                edit_mode: true,
                panel_w,
                panel_h,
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
            for (field, computed, transform) in world
                .query::<(&SaveSettingsNumberField, &ComputedNode, &UiGlobalTransform)>()
                .iter(world)
            {
                assert!(computed.size().x > 40.0, "input {field:?} collapsed");
                let bounds = transform.translation.x + computed.size().x / 2.0;
                assert!(
                    bounds <= width as f32,
                    "input {field:?} outside viewport: {bounds}"
                );
            }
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
        use crate::game::ui::access::enter_ui_world;
        use crate::game::ui::screens::{
            SaveSettingsSpawnCtx, save_settings_panel_size, spawn_save_settings_panel,
        };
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
        let target =
            app.world_mut()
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
        let (panel_w, panel_h) = save_settings_panel_size(1280.0, 1000.0, 1.0);
        let view = SaveSettingsSpawnCtx {
            data: app.world().resource::<SaveSettingsUiState>().data.clone(),
            edit_mode: true,
            panel_w,
            panel_h,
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
            .query_filtered::<Entity, With<crate::game::ui::screens::SaveSettingsNumberField>>()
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
                    skin.selected = tab.0 == FreeInventoryTab::Edit;
                }
                for _ in 0..4 {
                    app.update();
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
                                &locale, root, &config, panel_w, panel_h, false,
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
                            **action
                                == crate::game::ui::features::settings::SettingsAction::TabGraphics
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
                    app.world().get::<BackgroundColor>(entity).unwrap().0,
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
}
