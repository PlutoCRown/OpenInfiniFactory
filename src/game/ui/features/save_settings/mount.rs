//! 读取关卡设置草稿，挂载对应的面板。
use super::SaveSettingsUiState;
use crate::game::state::UiPanelId;
use crate::game::ui::access::panel_size;
use crate::game::ui::core::host::{PanelMount, UiHostCommands, UiInstanceId};
use crate::game::ui::core::runtime::UiPanelContext;
use crate::shared::save::read_save_settings;
use bevy::{ecs::system::SystemState, prelude::*};

/// 挂载当前存档设置页面并初始化本次编辑草稿。
pub(crate) fn mount_save_settings(world: &mut World, root: Option<Entity>) {
    let Some(slot) = world
        .resource::<crate::shared::save::SaveState>()
        .current
        .clone()
    else {
        return;
    };
    let data = read_save_settings(&slot).unwrap_or_default();
    let skybox_bytes = crate::shared::persistent_storage::read_save_asset(
        &slot.storage_path(),
        crate::shared::save_format::SKYBOX_FILE,
    );
    let edit_mode = world.resource::<crate::game::state::SolutionState>().entry
        == crate::game::state::WorldEntryMode::EditPuzzle;
    let (panel_w, panel_h) = panel_size(world, crate::game::ui::screens::save_settings_panel_size);
    {
        let mut state = world.resource_mut::<SaveSettingsUiState>();
        *state = SaveSettingsUiState {
            slot: Some(slot),
            data: data.clone(),
            skybox_bytes,
            edit_mode,
            ..default()
        };
    }
    let locale = world.resource::<crate::shared::i18n::I18n>().clone();
    let view = crate::game::ui::screens::SaveSettingsSpawnCtx {
        data,
        edit_mode,
        panel_w,
        panel_h,
    };
    let mut state = SystemState::<(UiHostCommands, Commands)>::new(world);
    let (mut host, mut commands) = state.get_mut(world).expect("save settings host params");
    host.mount_panel(
        &mut commands,
        root,
        PanelMount {
            panel: UiPanelId::Settings,
            instance: Some(UiInstanceId::SAVE_SETTINGS),
            replaces: |panel| panel.is_settings(),
        },
        |navigation| navigation.open(UiPanelId::Settings, UiPanelContext::SaveSettingsFromPause),
        |parent| crate::game::ui::screens::spawn_save_settings_panel(parent, &view, &locale),
    );
    state.apply(world);
}
