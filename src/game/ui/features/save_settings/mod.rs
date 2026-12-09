mod actions;
mod mount;
pub mod types;
/// 关卡设置的表单布局与控件。
mod view;

pub(crate) use mount::mount_save_settings;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageFormat, ImageSampler, ImageType};
use bevy::prelude::*;

pub use actions::{dispatch_save_settings_actions, emit_save_settings_actions};
pub use types::{SaveSettingsSkyboxPreviewCache, SaveSettingsUiState};

use self::view::SKY_PRESETS;
use self::view::{
    MAX_LIGHT_INTENSITY, SaveSettingsFilterMark, SaveSettingsItemIcon, SaveSettingsLightSlider,
    SaveSettingsSkyboxPreview, SaveSettingsSliderPart, SaveSettingsValueText,
};
use crate::game::ui::components::position_slider_thumb;
use crate::game::ui::core::runtime::UiNavigation;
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
            .add_systems(Update, (update_filter_cursor, sync_scene_pages))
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

/// 切换分页只改变布局和页签外观，保留尚未保存的输入。
fn sync_scene_pages(
    state: Res<SaveSettingsUiState>,
    mut pages: Query<(Ref<types::ScenePage>, &mut Node)>,
    mut buttons: Query<(
        &SaveSettingsAction,
        &mut crate::game::ui::components::ButtonSkin,
    )>,
) {
    for (page, mut node) in &mut pages {
        if state.is_changed() || page.is_added() {
            let next = if *page == state.page {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != next {
                node.display = next;
            }
        }
    }
    for (action, mut skin) in &mut buttons {
        if let SaveSettingsAction::ShowPage(page) = action
            && skin.selected != (*page == state.page)
        {
            skin.selected = *page == state.page;
        }
    }
}

/// 编辑可用方块时使用红叉指针，离开槽位或关闭页面即恢复系统指针。
fn update_filter_cursor(
    mut commands: Commands,
    navigation: Res<UiNavigation>,
    state: Res<SaveSettingsUiState>,
    touch: Option<Res<crate::shared::touch_profile::TouchProfile>>,
    assets: Option<Res<AssetServer>>,
    windows: Query<(Entity, Option<&bevy::window::CursorIcon>), With<bevy::window::PrimaryWindow>>,
    slots: Query<(&SaveSettingsAction, &bevy::picking::hover::Hovered)>,
    mut previous: Local<Option<Option<bevy::window::CursorIcon>>>,
) {
    use bevy::window::{CursorIcon, CustomCursor, CustomCursorImage};
    let Ok((window, cursor)) = windows.single() else {
        return;
    };
    let over = navigation.is_save_settings_open()
        && state.editing_filter
        && !touch.is_some_and(|t| t.enabled)
        && slots.iter().any(|(action, h)| {
            h.get() && matches!(action, SaveSettingsAction::ToggleFactoryBlock(_))
        });
    if over && previous.is_none() {
        if let Some(assets) = assets {
            *previous = Some(cursor.cloned());
            commands
                .entity(window)
                .insert(CursorIcon::Custom(CustomCursor::Image(CustomCursorImage {
                    handle: assets.load("ui/icons/filter-cursor.png"),
                    hotspot: (12, 12),
                    ..default()
                })));
        }
    } else if !over && let Some(saved) = previous.take() {
        if let Some(saved) = saved {
            commands.entity(window).insert(saved);
        } else {
            commands.entity(window).remove::<CursorIcon>();
        }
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
        (
            Ref<SaveSettingsFilterMark>,
            &mut Text,
            &mut TextColor,
            Option<&ChildOf>,
        ),
        Without<SaveSettingsValueText>,
    >,
    mut buttons: Query<(
        Entity,
        &SaveSettingsAction,
        &mut Node,
        &mut BorderColor,
        Has<bevy::ui::InteractionDisabled>,
        Option<&bevy::picking::hover::Hovered>,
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
    for (marker, mut text, mut color, parent) in &mut marks {
        let blocked = !state.data.factory_block_filter.allows(marker.0);
        let hovered = state.editing_filter
            && parent
                .and_then(|p| buttons.get(p.parent()).ok())
                .and_then(|b| b.5)
                .is_some_and(|h| h.get());
        text.set_if_neq(Text::new(if blocked || hovered { "✕" } else { "" }));
        color.set_if_neq(TextColor(
            Color::srgb_u8(191, 37, 47).with_alpha(if blocked { 1.0 } else { 0.65 }),
        ));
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
            SaveSettingsValueText::EditFilter => locale
                .t(if state.editing_filter {
                    "save_settings.finish_filter"
                } else {
                    "save_settings.edit_filter"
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
                Color::srgb_u8(155, 53, 55)
            } else {
                Color::srgb_u8(40, 111, 78)
            }));
        }
    }
    for (entity, action, mut node, mut border, disabled, _) in &mut buttons {
        match action {
            SaveSettingsAction::SelectHotbarSlot(index) if state_changed || node.is_added() => {
                border.set_if_neq(BorderColor::all(if state.selected_hotbar_slot == *index {
                    crate::game::ui::components::CONTROL_TEXT
                } else {
                    Color::srgb_u8(145, 157, 155)
                }));
            }
            SaveSettingsAction::ToggleFactoryFilterMode => {
                let display = if state.editing_filter {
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

/// 关卡设置回归测试。
#[cfg(test)]
mod tests;
