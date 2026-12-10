//! 关卡设置草稿、表单交互与预览。
mod actions;
mod types;
/// 关卡设置的表单布局与控件。
mod view;

pub(crate) use view::mount_save_settings;

use crate::game::ui::components::form::{register_form_actions, show_if, show_page};
use crate::game::ui::components::{ButtonSkin, CONTROL_TEXT, DisabledButton};
use crate::shared::touch_profile::TouchProfile;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::window::{CursorIcon, CustomCursor, CustomCursorImage, PrimaryWindow};

use actions::dispatch_save_settings_actions;
pub use types::SaveSettingsUiState;

use self::view::{FieldImage, FieldText, LIGHT, SKY_PRESETS};

use crate::game::ui::core::runtime::UiNavigation;
use crate::game::world::rendering::BlockIconAssets;
use crate::shared::i18n::I18n;
use crate::shared::save::FactoryBlockFilterMode;
use types::SaveSettingsAction;

/// 存档设置页功能插件，草稿和原生控件由单向状态驱动。
pub struct SaveSettingsPlugin;

impl Plugin for SaveSettingsPlugin {
    /// 注册草稿编辑、响应式分页和图标同步。
    fn build(&self, app: &mut App) {
        register_form_actions::<SaveSettingsAction>(app, UiNavigation::is_save_settings_open);
        app.init_resource::<SaveSettingsUiState>()
            .add_systems(Update, (update_filter_cursor, sync_scene_pages))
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
    mut pages: Query<(&types::ScenePage, &mut Node)>,
    mut buttons: Query<(&SaveSettingsAction, &mut ButtonSkin)>,
) {
    show_page(&mut pages, Some(&state.page));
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
    touch: Option<Res<TouchProfile>>,
    assets: Option<Res<AssetServer>>,
    windows: Query<(Entity, Option<&CursorIcon>), With<PrimaryWindow>>,
    slots: Query<(&SaveSettingsAction, &Hovered)>,
    mut previous: Local<Option<Option<CursorIcon>>>,
) {
    let Ok((window, cursor)) = windows.single() else {
        return;
    };
    let over = navigation.is_save_settings_open()
        && state.editing_filter
        && !touch.is_some_and(|t| t.enabled)
        && slots
            .iter()
            .any(|(action, h)| h.get() && action.factory_block().is_some());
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
fn update_save_settings_ui(
    mut commands: Commands,
    locale: Res<I18n>,
    navigation: Res<UiNavigation>,
    mut state: ResMut<SaveSettingsUiState>,
    block_icons: Option<Res<BlockIconAssets>>,
    mut images: ResMut<Assets<Image>>,
    mut values: Query<(Ref<FieldText>, &mut Text, &mut TextColor, &ChildOf)>,
    mut icons: Query<(Ref<FieldImage>, &mut ImageNode)>,
    hovered: Query<&Hovered>,
    mut buttons: Query<(
        Entity,
        &SaveSettingsAction,
        &mut Node,
        &mut BorderColor,
        Has<DisabledButton>,
    )>,
    edited_inputs: Query<(), Changed<bevy::text::EditableText>>,
) {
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
                state.fail(locale.t("toast.storage_write_failed"));
            }
            WriteStatus::Failed => {}
        }
    }
    // 新面板替换接收端后，旧对话框返回的文件不会落入另一个存档。
    use std::sync::mpsc::TryRecvError;
    let selection =
        state
            .file_picker
            .as_ref()
            .and_then(|receiver| match receiver.lock().ok()?.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err(locale.t("save_settings.picker_failed").to_owned()))
                }
            });
    if let Some(selection) = selection {
        state.file_picker = None;
        state.status.clear();
        state.status_error = false;
        match selection {
            Ok(Some(bytes)) => match types::SkyboxPreview::upload(bytes, &mut images) {
                Some(skybox) => {
                    state.skybox = Some(skybox);
                    state.data.sky_preset = None;
                    state.skybox_dirty = true;
                }
                None => state.fail(locale.t("save_settings.invalid_skybox")),
            },
            Err(error) => {
                state.fail(format!(
                    "{} {error}",
                    locale.t("save_settings.picker_failed")
                ));
            }
            Ok(None) => {}
        }
    } else if !edited_inputs.is_empty() && !state.status_error && !state.status.is_empty() {
        state.status.clear();
    }
    let icons_changed = block_icons.as_ref().is_some_and(|icons| icons.is_changed());
    let state_changed = state.is_changed();
    let mut hotbar = None;
    for (marker, mut image) in &mut icons {
        use FieldImage::*;
        let handle = match *marker {
            Skybox if state_changed || marker.is_added() => state
                .skybox
                .as_ref()
                .filter(|_| state.data.sky_preset.is_none())
                .and_then(|sky| sky.image.clone()),
            Item(item) if icons_changed || marker.is_added() => item.icon(block_icons.as_deref()),
            Slot(index) if state_changed || icons_changed || marker.is_added() => hotbar
                .get_or_insert_with(|| state.inventory().hotbar)[index]
                .and_then(|item| item.icon(block_icons.as_deref())),
            _ => continue,
        };
        let next = handle.map(ImageNode::new).unwrap_or(ImageNode {
            color: Color::NONE,
            ..default()
        });
        if image.image != next.image || image.color != next.color {
            *image = next;
        }
    }
    let whitelist = state.data.factory_block_filter.mode == FactoryBlockFilterMode::Whitelist;
    for (marker, mut text, mut color, parent) in &mut values {
        use FieldText::*;
        let key = match *marker {
            FilterMark(kind) => {
                let blocked = !state.data.factory_block_filter.allows(kind);
                let over =
                    state.editing_filter && hovered.get(parent.parent()).is_ok_and(|h| h.get());
                let label = if blocked || over { "✕" } else { "" };
                if text.0 != label {
                    label.clone_into(&mut text.0);
                }
                color.set_if_neq(TextColor(
                    Color::srgb_u8(191, 37, 47).with_alpha(if blocked { 1.0 } else { 0.65 }),
                ));
                continue;
            }
            _ if !state_changed && !locale.is_changed() && !marker.is_added() => continue,
            LightIntensity => {
                text.set_if_neq(Text::new(format!(
                    "{:.0} lx  ·  0 – {:.0} lx",
                    state.data.light_intensity, LIGHT.max
                )));
                continue;
            }
            FilterMode if whitelist => "save_settings.whitelist",
            FilterMode => "save_settings.blacklist",
            EditFilter if state.editing_filter => "save_settings.finish_filter",
            EditFilter => "save_settings.edit_filter",
            SkyboxAction | Status if state.file_picker.is_some() => "save_settings.selecting",
            SkyboxAction if state.skybox.is_some() => "save_settings.replace_skybox",
            SkyboxAction => "save_settings.upload_skybox",
            SkyboxEmpty => match state.data.sky_preset {
                Some(preset) => SKY_PRESETS
                    .iter()
                    .find(|(candidate, _)| *candidate == preset)
                    .map_or("", |(_, key)| *key),
                None if state.skybox.is_none() => "save_settings.no_skybox",
                None => "",
            },
            Status => "",
        };
        let next = if matches!(*marker, Status) && key.is_empty() {
            state.status.as_str()
        } else {
            locale.t(key)
        };
        if text.0 != next {
            next.clone_into(&mut text.0);
        }
        if matches!(*marker, Status) {
            color.set_if_neq(TextColor(if state.status_error {
                Color::srgb_u8(155, 53, 55)
            } else {
                Color::srgb_u8(40, 111, 78)
            }));
        }
    }
    for (entity, action, mut node, mut border, disabled) in &mut buttons {
        match action {
            SaveSettingsAction::SelectHotbarSlot(index) if state_changed || node.is_added() => {
                border.set_if_neq(BorderColor::all(if state.selected_hotbar_slot == *index {
                    CONTROL_TEXT
                } else {
                    Color::srgb_u8(145, 157, 155)
                }));
            }
            SaveSettingsAction::ToggleFactoryFilterMode => show_if(&mut node, state.editing_filter),
            SaveSettingsAction::ClearSkybox => show_if(&mut node, state.skybox.is_some()),
            _ => {}
        }
        if action.blocked_by_picker() {
            let pending = state.file_picker.is_some();
            if pending && !disabled {
                commands.entity(entity).insert(DisabledButton);
            } else if !pending && disabled {
                commands.entity(entity).remove::<DisabledButton>();
            }
        }
    }
}
