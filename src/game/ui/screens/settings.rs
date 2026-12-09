use crate::shared::config::GameConfig;
use crate::shared::i18n::I18n;
use bevy::prelude::*;

use crate::shared::config::{
    ActionKeyName, ConfigGameplayRenderRate, ConfigSelectionMode, ConfigWindowMode,
    ShadowResolution,
};
use crate::shared::platform::StoragePlatform;

use super::super::components::{
    PANEL_INSET_BG, PanelOptions, default_button_size, flex_row_auto, localized_text,
    recessed_surface, scroll_container, scroll_content, spawn_panel, tab_bar, tab_content,
    transparent_node,
};
use super::super::types::{
    AUDIO_SETTINGS, GAMEPLAY_SETTINGS, GRAPHICS_SETTINGS, SettingsAction, SettingsControl,
    SettingsDropdown, SettingsDropdownRow, SettingsItem, SettingsTab, TOUCH_SETTINGS,
    UiPanelBinding,
};
use super::super::widgets::{
    spawn_localized_settings_button, spawn_settings_dropdown, spawn_settings_dropdown_list,
    spawn_settings_radio_group, spawn_settings_slider, spawn_settings_slider_value,
    spawn_settings_tab,
};
use crate::game::state::UiPanelId;

/// 设置窗口由连续页签、灰色内容框和内部凹槽组成。
pub fn spawn_settings_panel(
    locale: &I18n,
    root: &mut ChildSpawnerCommands,
    settings: &GameConfig,
    touch_enabled: bool,
) {
    spawn_panel(
        root,
        PanelOptions::viewport("settings.title", Val::Px(1120.0))
            .closable()
            .flat_content(),
        UiPanelBinding(UiPanelId::Settings),
        |panel| {
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|body| {
                    spawn_settings_tabs(body);
                    body.spawn(tab_content()).with_children(|frame| {
                        frame
                            .spawn(recessed_surface(
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_grow: 1.0,
                                    min_height: Val::Px(0.0),
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::all(Val::Px(16.0)),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                PANEL_INSET_BG,
                            ))
                            .with_children(|content| {
                                spawn_gameplay_settings(locale, content, settings);
                                spawn_graphics_settings(locale, content, settings);
                                spawn_key_bindings(locale, content, settings, touch_enabled);
                                spawn_audio_settings(locale, content, settings);
                            });
                    });
                });
        },
    );
    spawn_settings_dropdown_layers(locale, root);
}

/// 四个页签共享轨道并直接贴合下方内容框。
fn spawn_settings_tabs(panel: &mut ChildSpawnerCommands) {
    panel.spawn(tab_bar()).with_children(|tabs| {
        spawn_settings_tab(tabs, SettingsAction::TabGameplay);
        spawn_settings_tab(tabs, SettingsAction::TabGraphics);
        spawn_settings_tab(tabs, SettingsAction::TabKeyBindings);
        spawn_settings_tab(tabs, SettingsAction::TabAudio);
    });
}

fn spawn_settings_dropdown_row(
    panel: &mut ChildSpawnerCommands,
    label_key: &'static str,
    dropdown: SettingsDropdown,
    tab: SettingsTab,
) {
    panel
        .spawn((
            settings_row_node(),
            crate::game::ui::features::settings::types::SettingsTabPanel(tab),
            SettingsDropdownRow(dropdown),
            ZIndex(300),
        ))
        .with_children(|row| {
            spawn_settings_label(row, label_key);
            row.spawn(transparent_node({
                let mut cell = settings_control_cell();
                cell.flex_direction = FlexDirection::Column;
                cell.justify_content = JustifyContent::Center;
                cell
            }))
            .with_children(|controls| {
                spawn_settings_dropdown(controls, dropdown);
            });
        });
}

fn spawn_settings_radio_row(
    locale: &I18n,
    panel: &mut ChildSpawnerCommands,
    label_key: &'static str,
    group: SettingsDropdown,
    tab: SettingsTab,
) {
    panel
        .spawn((
            settings_row_node(),
            crate::game::ui::features::settings::types::SettingsTabPanel(tab),
        ))
        .with_children(|row| {
            spawn_settings_label(row, label_key);
            row.spawn(transparent_node(settings_control_cell()))
                .with_children(|controls| {
                    spawn_settings_radio_group(controls, settings_choice_options(locale, group));
                });
        });
}

fn spawn_settings_dropdown_layers(locale: &I18n, root: &mut ChildSpawnerCommands) {
    // 仅保留仍为下拉的项；单选组不再挂列表层
    let mut dropdowns = vec![
        SettingsDropdown::Language,
        SettingsDropdown::Ssao,
        SettingsDropdown::GameplayRenderRate,
    ];
    if StoragePlatform::current() == StoragePlatform::Desktop {
        dropdowns.push(SettingsDropdown::WindowMode);
    }
    for dropdown in dropdowns {
        spawn_settings_dropdown_list(root, dropdown, settings_choice_options(locale, dropdown));
    }
}

fn spawn_settings_slider_row(
    panel: &mut ChildSpawnerCommands,
    label_key: &'static str,
    item: SettingsItem,
    settings: &GameConfig,
    tab: SettingsTab,
) {
    panel
        .spawn(settings_row_node())
        .insert(crate::game::ui::features::settings::types::SettingsTabPanel(tab))
        .with_children(|row| {
            spawn_settings_label(row, label_key);
            row.spawn(transparent_node({
                let mut cell = settings_control_cell();
                cell.justify_content = JustifyContent::Center;
                cell
            }))
            .with_children(|controls| {
                if let SettingsControl::Slider { field, .. } = item.control {
                    spawn_settings_slider(controls, field, settings);
                }
            });
            if let SettingsControl::Slider { field, .. } = item.control {
                spawn_settings_slider_value(row, field);
            }
        });
}

/// 根据面板可用宽度自动排列一至三列控件。
fn settings_grid() -> Node {
    Node {
        display: Display::Grid,
        width: Val::Percent(100.0),
        flex_shrink: 0.0,
        align_self: AlignSelf::FlexStart,
        grid_template_columns: vec![RepeatedGridTrack::minmax(
            GridTrackRepetition::AutoFit,
            MinTrackSizingFunction::Px(256.0),
            MaxTrackSizingFunction::Fraction(1.0),
        )],
        row_gap: Val::Px(15.0),
        column_gap: Val::Px(16.0),
        ..default()
    }
}

/// 单个设置项将名称排列在控件上方。
fn settings_row_node() -> impl Bundle {
    transparent_node(Node {
        width: Val::Percent(100.0),
        min_height: Val::Px(default_button_size(40.0)),
        display: Display::Flex,
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Stretch,
        column_gap: Val::Px(18.0),
        flex_shrink: 0.0,
        ..default()
    })
}

fn settings_control_cell() -> Node {
    Node {
        width: Val::Percent(100.0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        min_width: Val::Px(0.0),
        min_height: Val::Px(default_button_size(40.0)),
        display: Display::Flex,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::FlexStart,
        ..default()
    }
}

fn settings_label_cell() -> Node {
    Node {
        width: Val::Percent(100.0),
        min_height: Val::Px(default_button_size(40.0)),
        flex_shrink: 0.0,
        display: Display::Flex,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::FlexStart,
        ..default()
    }
}

fn spawn_settings_label(row: &mut ChildSpawnerCommands, label_key: &'static str) {
    row.spawn(transparent_node(settings_label_cell()))
        .with_children(|cell| {
            cell.spawn(localized_text(
                label_key,
                15.0,
                crate::game::ui::components::CONTROL_TEXT,
            ));
            crate::game::ui::components::spawn_help(cell, label_key);
        });
}

fn spawn_settings_item(
    locale: &I18n,
    panel: &mut ChildSpawnerCommands,
    item: SettingsItem,
    settings: &GameConfig,
    tab: SettingsTab,
) {
    match item.control {
        SettingsControl::Slider { .. } => {
            spawn_settings_slider_row(panel, item.label_key, item, settings, tab)
        }
        SettingsControl::Dropdown(dropdown) => {
            spawn_settings_dropdown_row(panel, item.label_key, dropdown, tab)
        }
        SettingsControl::Radio(group) => {
            spawn_settings_radio_row(locale, panel, item.label_key, group, tab)
        }
    }
}

fn spawn_gameplay_settings(locale: &I18n, panel: &mut ChildSpawnerCommands, settings: &GameConfig) {
    panel
        .spawn(scroll_container())
        .insert(crate::game::ui::features::settings::types::SettingsTabPanel(SettingsTab::Gameplay))
        .with_children(|container| {
            container.spawn(settings_grid()).with_children(|content| {
                for item in GAMEPLAY_SETTINGS {
                    spawn_settings_item(locale, content, *item, settings, SettingsTab::Gameplay);
                }
                spawn_settings_footer(content);
            });
        });
}

fn spawn_graphics_settings(locale: &I18n, panel: &mut ChildSpawnerCommands, settings: &GameConfig) {
    panel
        .spawn(scroll_container())
        .insert(crate::game::ui::features::settings::types::SettingsTabPanel(SettingsTab::Graphics))
        .with_children(|container| {
            container.spawn(settings_grid()).with_children(|content| {
                for item in GRAPHICS_SETTINGS {
                    if matches!(
                        item.control,
                        SettingsControl::Dropdown(SettingsDropdown::WindowMode)
                            | SettingsControl::Radio(SettingsDropdown::Reflections)
                    ) && StoragePlatform::current() != StoragePlatform::Desktop
                    {
                        continue;
                    }
                    spawn_settings_item(locale, content, *item, settings, SettingsTab::Graphics);
                }
            });
        });
}

fn spawn_key_bindings(
    locale: &I18n,
    panel: &mut ChildSpawnerCommands,
    settings: &GameConfig,
    touch_enabled: bool,
) {
    panel
        .spawn(scroll_container())
        .insert(
            crate::game::ui::features::settings::types::SettingsTabPanel(SettingsTab::KeyBindings),
        )
        .with_children(|container| {
            container
                .spawn(scroll_content(24.0))
                .with_children(|content| {
                    if touch_enabled {
                        spawn_localized_settings_button(content, SettingsAction::OpenVirtualLayout);
                        for item in TOUCH_SETTINGS {
                            spawn_settings_item(
                                locale,
                                content,
                                *item,
                                settings,
                                SettingsTab::KeyBindings,
                            );
                        }
                    }
                    if !touch_enabled {
                        content
                            .spawn(key_bindings_columns_bundle())
                            .with_children(|columns| {
                                spawn_key_group(
                                    columns,
                                    "settings.group.general",
                                    &ActionKeyName::GENERAL,
                                );
                                spawn_key_group(
                                    columns,
                                    "settings.group.simulation",
                                    &ActionKeyName::SIMULATION,
                                );
                                spawn_key_group(
                                    columns,
                                    "settings.group.mouse",
                                    &ActionKeyName::MOUSE,
                                );
                            });
                    }
                });
        });
}

fn spawn_audio_settings(locale: &I18n, panel: &mut ChildSpawnerCommands, settings: &GameConfig) {
    panel
        .spawn(scroll_container())
        .insert(crate::game::ui::features::settings::types::SettingsTabPanel(SettingsTab::Audio))
        .with_children(|container| {
            container.spawn(settings_grid()).with_children(|content| {
                for item in AUDIO_SETTINGS {
                    spawn_settings_item(locale, content, *item, settings, SettingsTab::Audio);
                }
            });
        });
}

fn spawn_key_group(
    columns: &mut ChildSpawnerCommands,
    label_key: &'static str,
    actions: &[ActionKeyName],
) {
    columns
        .spawn(transparent_node(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(12.0),
            flex_grow: 1.0,
            flex_basis: Val::Px(175.0),
            ..default()
        }))
        .with_children(|group| {
            group.spawn(localized_text(
                label_key,
                18.0,
                crate::game::ui::components::CONTROL_TEXT,
            ));
            for action in actions {
                spawn_localized_settings_button(group, SettingsAction::Bind(*action));
            }
        });
}

fn spawn_settings_footer(panel: &mut ChildSpawnerCommands) {
    panel.spawn(flex_row_auto(42.0, 8.0)).with_children(|row| {
        let mut actions = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        actions.push(SettingsAction::StartDebugHttp);
        actions.push(SettingsAction::ResetDefaults);
        if StoragePlatform::current() == StoragePlatform::Desktop {
            actions.push(SettingsAction::OpenFolder);
        }
        for action in actions {
            spawn_localized_settings_button(row, action);
        }
    });
}

fn key_bindings_columns_bundle() -> impl Bundle {
    transparent_node(Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::FlexStart,
        flex_wrap: FlexWrap::Wrap,
        row_gap: Val::Px(12.0),
        column_gap: Val::Px(14.0),
        flex_shrink: 0.0,
        ..default()
    })
}

fn settings_choice_options(
    locale: &I18n,
    dropdown: SettingsDropdown,
) -> Vec<(String, SettingsAction)> {
    match dropdown {
        SettingsDropdown::Language => crate::shared::i18n::Language::ALL
            .into_iter()
            .map(|language| {
                (
                    language.native_name().to_string(),
                    SettingsAction::SetLanguage(language),
                )
            })
            .collect(),
        SettingsDropdown::PlaceSelectionMode => ConfigSelectionMode::ALL
            .into_iter()
            .map(|mode| {
                (
                    locale.t(mode.label_key()).to_owned(),
                    SettingsAction::SetPlaceSelectionMode(mode),
                )
            })
            .collect(),
        SettingsDropdown::DeleteSelectionMode => ConfigSelectionMode::ALL
            .into_iter()
            .map(|mode| {
                (
                    locale.t(mode.label_key()).to_owned(),
                    SettingsAction::SetDeleteSelectionMode(mode),
                )
            })
            .collect(),
        SettingsDropdown::Reflections => vec![
            (
                locale.t("settings.option_on").to_owned(),
                SettingsAction::SetReflections(true),
            ),
            (
                locale.t("settings.option_off").to_owned(),
                SettingsAction::SetReflections(false),
            ),
        ],
        SettingsDropdown::Shadows => vec![
            (
                locale.t("settings.option_on").to_owned(),
                SettingsAction::SetShadowsEnabled(true),
            ),
            (
                locale.t("settings.option_off").to_owned(),
                SettingsAction::SetShadowsEnabled(false),
            ),
        ],
        SettingsDropdown::ShadowResolution => [
            ShadowResolution::Low,
            ShadowResolution::Medium,
            ShadowResolution::High,
        ]
        .into_iter()
        .map(|resolution| {
            (
                resolution.pixels().to_string(),
                SettingsAction::SetShadowResolution(resolution),
            )
        })
        .collect(),
        SettingsDropdown::Ssao => crate::shared::config::ConfigSsaoQuality::ALL
            .into_iter()
            .map(|quality| {
                (
                    locale.t(quality.label_key()).to_owned(),
                    SettingsAction::SetSsaoQuality(quality),
                )
            })
            .collect(),
        SettingsDropdown::GameplayRenderRate => ConfigGameplayRenderRate::ALL
            .into_iter()
            .map(|rate| {
                (
                    locale.t(rate.label_key()).to_owned(),
                    SettingsAction::SetGameplayRenderRate(rate),
                )
            })
            .collect(),
        SettingsDropdown::Vsync => vec![
            (
                locale.t("settings.option_on").to_owned(),
                SettingsAction::SetVsyncEnabled(true),
            ),
            (
                locale.t("settings.option_off").to_owned(),
                SettingsAction::SetVsyncEnabled(false),
            ),
        ],
        SettingsDropdown::Skybox => vec![
            (
                locale.t("settings.option_on").to_owned(),
                SettingsAction::SetSkyboxEnabled(true),
            ),
            (
                locale.t("settings.option_off").to_owned(),
                SettingsAction::SetSkyboxEnabled(false),
            ),
        ],
        SettingsDropdown::WindowMode => ConfigWindowMode::ALL
            .into_iter()
            .map(|mode| {
                (
                    locale.t(mode.label_key()).to_owned(),
                    SettingsAction::SetWindowMode(mode),
                )
            })
            .collect(),
    }
}
