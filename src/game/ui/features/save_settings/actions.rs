use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use bevy::text::EditableText;
use bevy::ui_widgets::ValueChange;

use super::view::{MAX_LIGHT_INTENSITY, SaveSettingsLightSlider, SaveSettingsNumberField};
use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::state::SolutionState;
use crate::game::ui::core::host::{UiAction, UiInstanceId};
use crate::game::ui::core::runtime::UiNavigation;
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::types::{HOTBAR_SLOTS, InventoryItems};
use crate::shared::i18n::I18n;
use crate::shared::save::{
    FactoryBlockFilterMode, PlayerSave, PuzzleLighting, SaveSettingsData, SkyPreset,
    write_save_settings, write_save_skybox,
};
use crate::shared::{persistent_storage, save_format::SKYBOX_FILE};

use super::types::{SaveSettingsAction, SaveSettingsUiState};

/// 把表单按钮点击转为局部动作，装饰子节点不参与命中。
pub fn emit_save_settings_actions(
    mut click: On<PointerClick>,
    navigation: Res<UiNavigation>,
    mut writer: MessageWriter<UiAction<SaveSettingsAction>>,
    actions: Query<&SaveSettingsAction>,
) {
    if navigation.modal().is_some()
        || !primary_click(&mut click)
        || !navigation.is_save_settings_open()
    {
        return;
    }
    let Ok(action) = actions.get(click.entity).copied() else {
        return;
    };
    click.propagate(false);
    writer.write(UiAction {
        instance: UiInstanceId::SAVE_SETTINGS,
        kind: action,
    });
}

/// 原生滑条只修改草稿亮度，拖动期间不写存档。
pub(super) fn light_slider_changed(
    change: On<ValueChange<f32>>,
    sliders: Query<(), With<SaveSettingsLightSlider>>,
    mut state: ResMut<SaveSettingsUiState>,
) {
    if sliders.contains(change.source) && change.value.is_finite() {
        state.data.light_intensity =
            (change.value.clamp(0.0, 100.0) / 100.0 * MAX_LIGHT_INTENSITY).round();
        state.status.clear();
    }
}

/// 校验全部输入后一次性生成设置；失败时保持原草稿与存档不变。
fn apply_numeric_fields(
    data: &mut SaveSettingsData,
    fields: impl Iterator<Item = (SaveSettingsNumberField, String)>,
    edit_mode: bool,
) -> Result<(), &'static str> {
    use SaveSettingsNumberField::*;
    let original_direction =
        crate::game::world::rendering::resolved_sun_direction(data.light_direction);
    let mut direction = original_direction;
    let mut spawn = data.solution_spawn.clone().unwrap_or(PlayerSave {
        x: 0.5,
        y: 2.78,
        z: 10.5,
        yaw: 0.0,
        pitch: -0.15,
        flying: false,
    });
    for (field, text) in fields {
        let value = text
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or("save_settings.invalid_number")?;
        match field {
            LightX => direction.x = value,
            LightY => direction.y = value,
            LightZ => direction.z = value,
            SpawnX => spawn.x = value,
            SpawnY => spawn.y = value,
            SpawnZ => spawn.z = value,
            SpawnYaw => spawn.yaw = (value % 360.0).to_radians(),
            SpawnPitch => {
                if !(-89.9..=89.9).contains(&value) {
                    return Err("save_settings.invalid_pitch");
                }
                spawn.pitch = value.to_radians();
            }
        }
    }
    // 输入框显示到千分位，保存其它设置时保留未编辑方向的完整精度。
    if !direction.abs_diff_eq(original_direction, 0.000_501) {
        data.light_direction = Some(
            direction
                .try_normalize()
                .ok_or("save_settings.invalid_direction")?,
        );
    }
    if edit_mode {
        data.solution_spawn = Some(spawn);
    }
    Ok(())
}

/// 编辑、采集与文件选择只更新草稿，总保存成功后再同步游戏状态。
pub fn dispatch_save_settings_actions(
    mut commands: Commands,
    locale: Res<I18n>,
    navigation: Res<UiNavigation>,
    mut actions: MessageReader<UiAction<SaveSettingsAction>>,
    mut state: ResMut<SaveSettingsUiState>,
    mut solution: ResMut<SolutionState>,
    mut lighting: ResMut<PuzzleLighting>,
    player: Query<(&FlyCamera, &Transform)>,
    mut inputs: Query<(&SaveSettingsNumberField, &mut EditableText)>,
    slider: Query<
        Entity,
        (
            With<SaveSettingsLightSlider>,
            With<bevy::ui_widgets::SliderValue>,
        ),
    >,
) {
    for message in actions.read() {
        if message.instance != UiInstanceId::SAVE_SETTINGS || !navigation.is_save_settings_open() {
            continue;
        }
        if state.file_picker.is_some()
            && matches!(
                message.kind,
                SaveSettingsAction::Save
                    | SaveSettingsAction::UploadSkybox
                    | SaveSettingsAction::ClearSkybox
                    | SaveSettingsAction::ApplySkyPreset(_)
                    | SaveSettingsAction::SetSkyBackground(_)
            )
        {
            continue;
        }
        state.checkpoint = None;
        state.status.clear();
        state.status_error = false;
        match message.kind {
            SaveSettingsAction::ApplySkyPreset(preset) => {
                let (direction, intensity) = match preset {
                    SkyPreset::Clouds => (Vec3::new(-0.78, 0.94, 0.34), 9500.0),
                    SkyPreset::DeepSpace => (Vec3::new(-0.85, 0.42, 0.32), 2600.0),
                    SkyPreset::MilkyWay => (Vec3::new(0.65, 0.52, 0.38), 4200.0),
                    SkyPreset::Nebula => (Vec3::new(-0.48, 0.58, 0.71), 5200.0),
                };
                let direction = direction.normalize();
                state.data.sky_preset = Some(preset);
                state.data.light_direction = Some(direction);
                state.data.light_intensity = intensity;
                for (field, mut input) in &mut inputs {
                    let value = match field {
                        SaveSettingsNumberField::LightX => direction.x,
                        SaveSettingsNumberField::LightY => direction.y,
                        SaveSettingsNumberField::LightZ => direction.z,
                        _ => continue,
                    };
                    input.clear();
                    input.editor.set_text(&format!("{value:.3}"));
                }
                if let Ok(entity) = slider.single() {
                    commands
                        .entity(entity)
                        .insert(bevy::ui_widgets::SliderValue(
                            intensity / MAX_LIGHT_INTENSITY * 100.0,
                        ));
                }
            }
            SaveSettingsAction::SetSkyBackground(preset) => state.data.sky_preset = preset,
            SaveSettingsAction::CaptureLightDirection
            | SaveSettingsAction::CaptureSolutionSpawn => {
                let Ok((camera, transform)) = player.single() else {
                    continue;
                };
                let direction = (transform.rotation * Vec3::Z).normalize_or_zero();
                let spawn = capture_player_save(camera, transform);
                for (field, mut input) in &mut inputs {
                    use SaveSettingsNumberField::*;
                    let value = match (message.kind, field) {
                        (SaveSettingsAction::CaptureLightDirection, LightX) => direction.x,
                        (SaveSettingsAction::CaptureLightDirection, LightY) => direction.y,
                        (SaveSettingsAction::CaptureLightDirection, LightZ) => direction.z,
                        (SaveSettingsAction::CaptureSolutionSpawn, SpawnX) => spawn.x,
                        (SaveSettingsAction::CaptureSolutionSpawn, SpawnY) => spawn.y,
                        (SaveSettingsAction::CaptureSolutionSpawn, SpawnZ) => spawn.z,
                        (SaveSettingsAction::CaptureSolutionSpawn, SpawnYaw) => {
                            spawn.yaw.to_degrees()
                        }
                        (SaveSettingsAction::CaptureSolutionSpawn, SpawnPitch) => {
                            spawn.pitch.to_degrees()
                        }
                        _ => continue,
                    };
                    input.clear();
                    input.editor.set_text(&format!("{value:.3}"));
                }
                if message.kind == SaveSettingsAction::CaptureLightDirection {
                    state.data.light_direction = Some(direction);
                } else {
                    state.data.solution_spawn = Some(spawn);
                }
            }
            SaveSettingsAction::ShowPage(page) => {
                state.page = page;
                state.held = None;
                state.editing_filter = false;
            }
            SaveSettingsAction::TogglePaletteEdit => {
                state.editing_filter = !state.editing_filter;
                state.held = None;
            }
            SaveSettingsAction::ToggleFactoryFilterMode => {
                state.data.factory_block_filter.mode = match state.data.factory_block_filter.mode {
                    FactoryBlockFilterMode::Blacklist => FactoryBlockFilterMode::Whitelist,
                    FactoryBlockFilterMode::Whitelist => FactoryBlockFilterMode::Blacklist,
                };
                prune_disabled_hotbar(&mut state);
            }
            SaveSettingsAction::ToggleFactoryBlock(kind) if !state.editing_filter => {
                if state.data.factory_block_filter.allows(kind) {
                    let item = crate::game::ui::types::InventoryItem::Block(kind);
                    state.held = (state.held != Some(item)).then_some(item);
                }
            }
            SaveSettingsAction::ToggleFactoryBlock(kind) => {
                if let Some(index) = state
                    .data
                    .factory_block_filter
                    .kinds
                    .iter()
                    .position(|candidate| *candidate == kind)
                {
                    state.data.factory_block_filter.kinds.remove(index);
                } else {
                    state.data.factory_block_filter.kinds.push(kind);
                }
                prune_disabled_hotbar(&mut state);
            }
            SaveSettingsAction::SelectHotbarSlot(index) => {
                if state.edit_mode && !state.editing_filter && index < HOTBAR_SLOTS {
                    state.selected_hotbar_slot = index;
                    if let Some(item) = state.held.take() {
                        let mut bar = InventoryItems::for_solution(
                            Some(&state.data.factory_block_filter),
                            state.data.solution_hotbar,
                        )
                        .to_saved_hotbar();
                        bar[index] = Some(item.into());
                        state.data.solution_hotbar = Some(bar);
                    }
                }
            }
            SaveSettingsAction::AssignHotbarItem(Some(item)) => {
                if !state.editing_filter
                    && item
                        .block()
                        .is_none_or(|kind| state.data.factory_block_filter.allows(kind))
                {
                    state.held = (state.held != Some(item)).then_some(item);
                }
            }
            SaveSettingsAction::AssignHotbarItem(None) => {
                if !state.editing_filter {
                    let mut bar = InventoryItems::for_solution(
                        Some(&state.data.factory_block_filter),
                        state.data.solution_hotbar,
                    )
                    .to_saved_hotbar();
                    bar[state.selected_hotbar_slot] = None;
                    state.data.solution_hotbar = Some(bar);
                    state.held = None;
                }
            }
            SaveSettingsAction::ResetHotbar => {
                if state.edit_mode && !state.editing_filter {
                    state.data.solution_hotbar = None;
                    state.held = None;
                }
            }
            SaveSettingsAction::ClearSkybox => {
                state.skybox_bytes = None;
                state.skybox_dirty = true;
            }
            SaveSettingsAction::UploadSkybox => {
                let (sender, receiver) = std::sync::mpsc::channel();
                state.file_picker = Some(std::sync::Mutex::new(receiver));
                // 对话框与文件读取不占用游戏帧；回传结果只属于当前面板草稿。
                #[cfg(all(
                    not(target_arch = "wasm32"),
                    not(any(target_os = "android", target_os = "ios"))
                ))]
                std::thread::spawn(move || {
                    let result = bevy::tasks::block_on(async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("PNG", &["png"])
                            .pick_file()
                            .await
                            .map(|file| std::fs::read(file.path()))
                            .transpose()
                            .map_err(|error| error.to_string())
                    });
                    let _ = sender.send(result);
                });
                #[cfg(target_arch = "wasm32")]
                wasm_bindgen_futures::spawn_local(async move {
                    let file = rfd::AsyncFileDialog::new()
                        .add_filter("PNG", &["png"])
                        .pick_file()
                        .await;
                    let bytes = if let Some(file) = file {
                        Some(file.read().await)
                    } else {
                        None
                    };
                    let _ = sender.send(Ok(bytes));
                });
                #[cfg(any(target_os = "android", target_os = "ios"))]
                let _ = sender.send(Err(locale
                    .t("save_settings.mobile_picker_unavailable")
                    .to_owned()));
            }
            SaveSettingsAction::Save => {
                let Some(slot) = state.slot.clone() else {
                    continue;
                };
                let mut next = state.data.clone();
                let result = apply_numeric_fields(
                    &mut next,
                    inputs
                        .iter()
                        .map(|(field, input)| (*field, input.value().to_string())),
                    state.edit_mode,
                );
                if let Err(error) = result {
                    state.status = locale.t(error).to_owned();
                    state.status_error = true;
                    continue;
                }
                if !write_save_settings(&slot, &next) {
                    state.status = locale.t("save_settings.save_failed").to_owned();
                    state.status_error = true;
                    continue;
                }
                if state.skybox_dirty {
                    if let Some(bytes) = &state.skybox_bytes {
                        if !write_save_skybox(&slot, bytes) {
                            state.status = locale.t("save_settings.save_failed").into();
                            state.status_error = true;
                            continue;
                        }
                    } else {
                        persistent_storage::remove_save_file(&slot.storage_path(), SKYBOX_FILE);
                    }
                }
                lighting.direction = next.light_direction;
                lighting.illuminance = next.light_intensity;
                lighting.sky_preset = next.sky_preset;
                if state.edit_mode {
                    solution.solution_spawn = next.solution_spawn.clone();
                    solution.solution_hotbar = next.solution_hotbar;
                    solution.factory_block_filter = Some(next.factory_block_filter.clone());
                }
                state.data = next;
                state.skybox_dirty = false;
                solution.save_checkpoint = persistent_storage::SaveCheckpoint::current();
                state.checkpoint = Some(solution.save_checkpoint);
                state.status = locale.t("status.session_saving").into();
            }
        }
    }
}

/// 删除草稿快捷栏中刚刚被禁用的方块。
fn prune_disabled_hotbar(state: &mut SaveSettingsUiState) {
    if let Some(bar) = &mut state.data.solution_hotbar {
        for slot in bar {
            if matches!(slot, Some(crate::shared::save::SavedHotbarItem::Block(kind)) if !state.data.factory_block_filter.allows(*kind))
            {
                *slot = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 非数值、非有限数和零方向必须在写入前被拒绝。
    #[test]
    fn numeric_validation_rejects_invalid_drafts() {
        use SaveSettingsNumberField::*;
        for (field, value) in [
            (SpawnX, "NaN"),
            (LightY, "abc"),
            (SpawnZ, "inf"),
            (SpawnPitch, "90"),
        ] {
            let mut data = SaveSettingsData::default();
            assert!(
                apply_numeric_fields(&mut data, [(field, value.to_string())].into_iter(), true)
                    .is_err()
            );
            assert!(data.solution_spawn.is_none());
        }
        let mut data = SaveSettingsData::default();
        assert!(
            apply_numeric_fields(
                &mut data,
                [(LightX, "0"), (LightY, "0"), (LightZ, "0")]
                    .into_iter()
                    .map(|(field, value)| (field, value.to_string())),
                false
            )
            .is_err()
        );
        assert!(data.light_direction.is_none());
    }

    /// 表单位置逐轴编辑，度数转换后保存，光源方向归一化。
    #[test]
    fn numeric_fields_preserve_positions_and_convert_angles() {
        use SaveSettingsNumberField::*;
        let mut data = SaveSettingsData::default();
        apply_numeric_fields(
            &mut data,
            [
                (LightX, "3"),
                (LightY, "4"),
                (LightZ, "0"),
                (SpawnX, "12.5"),
                (SpawnY, "-4"),
                (SpawnZ, "9"),
                (SpawnYaw, "450"),
                (SpawnPitch, "-45"),
            ]
            .into_iter()
            .map(|(field, value)| (field, value.to_string())),
            true,
        )
        .unwrap();
        assert!(
            data.light_direction
                .unwrap()
                .abs_diff_eq(Vec3::new(0.6, 0.8, 0.0), 0.0001)
        );
        let spawn = data.solution_spawn.unwrap();
        assert_eq!((spawn.x, spawn.y, spawn.z), (12.5, -4.0, 9.0));
        assert!((spawn.yaw - std::f32::consts::FRAC_PI_2).abs() < 0.0001);
        assert!((spawn.pitch + std::f32::consts::FRAC_PI_4).abs() < 0.0001);
    }
}
