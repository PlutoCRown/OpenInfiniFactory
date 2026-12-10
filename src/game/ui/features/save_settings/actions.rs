use bevy::prelude::*;
use bevy::text::EditableText;
use bevy::ui_widgets::{SliderValue, ValueChange};

use super::view::{LIGHT, LightSlider, NumberField};
use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::state::SolutionState;
use crate::game::ui::core::runtime::UiNavigation;

use crate::game::ui::types::HOTBAR_SLOTS;
use crate::shared::i18n::I18n;
use crate::shared::save::{
    FactoryBlockFilterMode, PuzzleLighting, SaveSettingsData, SavedHotbarItem, SkyPreset,
    write_save_settings, write_save_skybox,
};
use crate::shared::{persistent_storage, save_format::SKYBOX_FILE};

use super::types::{SaveSettingsAction, SaveSettingsUiState};

/// 预设和现场采集只重填本次采集的控件，保留其他未提交的输入。
fn fill_numbers(
    inputs: &mut Query<(&NumberField, &mut EditableText)>,
    values: &[(NumberField, &'static str, f32)],
) {
    for (field, mut input) in inputs {
        if let Some((_, _, value)) = values.iter().find(|(id, _, _)| id == field) {
            input.clear();
            input.editor.set_text(&format!("{value:.3}"));
        }
    }
}

/// 原生滑条只修改草稿亮度，拖动期间不写存档。
pub(super) fn light_slider_changed(
    change: On<ValueChange<f32>>,
    sliders: Query<(), With<LightSlider>>,
    mut state: ResMut<SaveSettingsUiState>,
) {
    if sliders.contains(change.source) && change.value.is_finite() {
        LIGHT.apply(&mut state.data, change.value / 100.0);
        state.status.clear();
    }
}

/// 校验全部输入后一次性生成设置；失败时保持原草稿与存档不变。
fn validated_draft(
    state: &SaveSettingsUiState,
    inputs: &Query<(&NumberField, &mut EditableText)>,
) -> Result<SaveSettingsData, &'static str> {
    use NumberField::*;
    let mut data = state.data.clone();
    let original_direction =
        crate::game::world::rendering::resolved_sun_direction(data.light_direction);
    let mut direction = original_direction;
    let mut spawn = super::view::spawn_point(&data);
    for (&field, input) in inputs.iter() {
        let value = input
            .value()
            .to_string()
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
    if state.edit_mode {
        data.solution_spawn = Some(spawn);
    }
    Ok(data)
}

/// 编辑、采集与文件选择只更新草稿，总保存成功后再同步游戏状态。
pub(super) fn dispatch_save_settings_actions(
    mut commands: Commands,
    locale: Res<I18n>,
    navigation: Res<UiNavigation>,
    mut actions: MessageReader<SaveSettingsAction>,
    mut state: ResMut<SaveSettingsUiState>,
    mut solution: ResMut<SolutionState>,
    mut lighting: ResMut<PuzzleLighting>,
    player: Query<(&FlyCamera, &Transform)>,
    mut inputs: Query<(&NumberField, &mut EditableText)>,
    slider: Query<Entity, (With<LightSlider>, With<SliderValue>)>,
) {
    use SaveSettingsAction::*;
    for &action in actions.read() {
        if !navigation.is_save_settings_open() {
            continue;
        }
        if state.file_picker.is_some() && action.blocked_by_picker() {
            continue;
        }
        state.checkpoint = None;
        state.status.clear();
        state.status_error = false;
        match action {
            ApplySkyPreset(preset) => {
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
                fill_numbers(&mut inputs, &NumberField::light(direction));
                if let Ok(entity) = slider.single() {
                    commands
                        .entity(entity)
                        .insert(SliderValue(LIGHT.percent(&state.data)));
                }
            }
            SetSkyBackground(preset) => state.data.sky_preset = preset,
            CaptureLightDirection | CaptureSolutionSpawn => {
                let Ok((camera, transform)) = player.single() else {
                    continue;
                };
                if action == CaptureLightDirection {
                    let direction = (transform.rotation * Vec3::Z).normalize_or_zero();
                    fill_numbers(&mut inputs, &NumberField::light(direction));
                    state.data.light_direction = Some(direction);
                } else {
                    let spawn = capture_player_save(camera, transform);
                    fill_numbers(&mut inputs, &NumberField::player(&spawn));
                    state.data.solution_spawn = Some(spawn);
                }
            }
            ShowPage(page) => {
                state.page = page;
                state.held = None;
                state.editing_filter = false;
            }
            TogglePaletteEdit => {
                state.editing_filter = !state.editing_filter;
                state.held = None;
            }
            ToggleFactoryFilterMode => {
                state.data.factory_block_filter.mode = match state.data.factory_block_filter.mode {
                    FactoryBlockFilterMode::Blacklist => FactoryBlockFilterMode::Whitelist,
                    FactoryBlockFilterMode::Whitelist => FactoryBlockFilterMode::Blacklist,
                };
                prune_disabled_hotbar(&mut state);
            }
            AssignHotbarItem(item) => {
                if state.editing_filter {
                    let Some(kind) = action.factory_block() else {
                        continue;
                    };
                    let kinds = &mut state.data.factory_block_filter.kinds;
                    if let Some(index) = kinds.iter().position(|candidate| *candidate == kind) {
                        kinds.remove(index);
                    } else {
                        kinds.push(kind);
                    }
                    prune_disabled_hotbar(&mut state);
                } else if let Some(item) = item {
                    if item
                        .block()
                        .is_none_or(|kind| state.data.factory_block_filter.allows(kind))
                    {
                        state.held = (state.held != Some(item)).then_some(item);
                    }
                } else {
                    state.held = None;
                    state.assign_slot();
                }
            }
            SelectHotbarSlot(index) => {
                if state.edit_mode && !state.editing_filter && index < HOTBAR_SLOTS {
                    state.selected_hotbar_slot = index;
                    if state.held.is_some() {
                        state.assign_slot();
                    }
                }
            }
            ResetHotbar => {
                if state.edit_mode && !state.editing_filter {
                    state.data.solution_hotbar = None;
                    state.held = None;
                }
            }
            ClearSkybox => {
                state.skybox = None;
                state.skybox_dirty = true;
            }
            UploadSkybox => {
                let (sender, receiver) = std::sync::mpsc::channel();
                state.file_picker = Some(std::sync::Mutex::new(receiver));
                // 对话框和读取都留在当前请求内，重开面板后旧结果随接收端一起丢弃。
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    let pick = move || async move {
                        let file = rfd::AsyncFileDialog::new()
                            .add_filter("PNG", &["png"])
                            .pick_file()
                            .await;
                        #[cfg(target_arch = "wasm32")]
                        let result = Ok(match file {
                            Some(file) => Some(file.read().await),
                            None => None,
                        });
                        #[cfg(not(target_arch = "wasm32"))]
                        let result = file
                            .map(|file| std::fs::read(file.path()))
                            .transpose()
                            .map_err(|error| error.to_string());
                        let _ = sender.send(result);
                    };
                    #[cfg(target_arch = "wasm32")]
                    wasm_bindgen_futures::spawn_local(pick());
                    #[cfg(not(target_arch = "wasm32"))]
                    std::thread::spawn(move || bevy::tasks::block_on(pick()));
                }
                #[cfg(any(target_os = "android", target_os = "ios"))]
                let _ = sender.send(Err(locale
                    .t("save_settings.mobile_picker_unavailable")
                    .to_owned()));
            }
            Save => {
                let Some(slot) = state.slot.clone() else {
                    continue;
                };
                let next = match validated_draft(&state, &inputs) {
                    Ok(next) => next,
                    Err(error) => {
                        state.fail(locale.t(error));
                        continue;
                    }
                };
                if !write_save_settings(&slot, &next) {
                    state.fail(locale.t("save_settings.save_failed"));
                    continue;
                }
                if state.skybox_dirty {
                    if let Some(skybox) = &state.skybox {
                        if !write_save_skybox(&slot, &skybox.bytes) {
                            state.fail(locale.t("save_settings.save_failed"));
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
            if matches!(slot, Some(SavedHotbarItem::Block(kind)) if !state.data.factory_block_filter.allows(*kind))
            {
                *slot = None;
            }
        }
    }
}
