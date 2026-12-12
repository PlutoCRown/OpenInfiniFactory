use crate::game::ui::features::settings::types::{SettingsText, SwitchField, TouchMarginMask};
use crate::shared::config::{ActionKeyName, GameConfig};
use crate::shared::i18n::I18n;
use bevy::prelude::*;

use crate::shared::platform::StoragePlatform;

use super::super::components::form::{
    FormBuilder, spawn_localized_settings_button, spawn_settings_dropdown,
    spawn_settings_slider_value,
};
use super::super::components::{
    CONTROL_TEXT, PANEL_INSET_BG, PanelOptions, default_button_size, flex_row_auto, localized_text,
    page_column, recessed_surface, scroll_container, scroll_content, segment, segmented,
    spawn_help, spawn_panel, switch, tab_content, text, transparent_node,
};
use super::super::types::{
    AUDIO_SETTINGS, GAMEPLAY_SETTINGS, GRAPHICS_SETTINGS, PanelVisibility, SettingsAction,
    SettingsControl, SettingsDropdown, SettingsItem, SettingsPage, SettingsTab, TOUCH_SETTINGS,
};
use crate::game::state::UiPanelId;

/// 一份清单决定页签顺序、动作和对应页面。
const PAGES: &[(SettingsTab, &[SettingsItem])] = &[
    (SettingsTab::Gameplay, GAMEPLAY_SETTINGS),
    (SettingsTab::Graphics, GRAPHICS_SETTINGS),
    (SettingsTab::KeyBindings, TOUCH_SETTINGS),
    (SettingsTab::Audio, AUDIO_SETTINGS),
];

/// 设置窗口由连续页签、灰色内容框和内部凹槽组成。
pub fn spawn_settings_panel(
    locale: &I18n,
    root: &mut ChildSpawnerCommands,
    settings: &GameConfig,
    touch_enabled: bool,
) {
    let layer = root.target_entity();
    // 与设置窗口同级挂载，避免蒙版被窗口边框或滚动区域裁切。
    if touch_enabled {
        for left in [true, false] {
            root.spawn((
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    top: Val::ZERO,
                    bottom: Val::ZERO,
                    left: if left { Val::ZERO } else { Val::Auto },
                    right: if left { Val::Auto } else { Val::ZERO },
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 0.08, 0.08, 0.32)),
                GlobalZIndex(20_000),
                TouchMarginMask,
                Pickable::IGNORE,
            ));
        }
    }
    let pages = |content: &mut ChildSpawnerCommands| {
        for &(tab, items) in PAGES {
            content
                .spawn((scroll_container(), SettingsPage(tab)))
                .with_children(|page| {
                    let keys = tab == SettingsTab::KeyBindings;
                    let mut inner = if keys {
                        page.spawn(scroll_content(24.))
                    } else {
                        page.spawn(settings_grid())
                    };
                    inner.with_children(|parent| {
                        if keys {
                            if !touch_enabled {
                                return spawn_key_bindings(parent);
                            }
                            spawn_localized_settings_button(
                                parent,
                                SettingsAction::OpenVirtualLayout,
                            );
                        }
                        for &item in items {
                            spawn_settings_item(locale, parent, layer, item, settings);
                        }
                        if tab == SettingsTab::Gameplay {
                            spawn_settings_footer(parent);
                        }
                    });
                });
        }
    };
    spawn_panel(
        root,
        PanelOptions::viewport("settings.title", px(1120))
            .closable()
            .flat_content(),
        PanelVisibility::Bound(UiPanelId::Settings),
        |panel| {
            panel.spawn(page_column()).with_children(|body| {
                let tabs = PAGES.iter().map(|&(page, _)| {
                    let action = SettingsAction::Tab(page);
                    (action, action.label_key())
                });
                body.form_tabs(tabs, false);
                body.spawn(tab_content()).with_children(|frame| {
                    let node = Node {
                        padding: UiRect::all(px(16)),
                        overflow: Overflow::clip(),
                        ..page_column()
                    };
                    frame
                        .spawn(recessed_surface(node, PANEL_INSET_BG))
                        .with_children(pages);
                });
            });
        },
    );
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

/// 每行上方是标题和帮助，下方根据控件类型确定对齐方式。
fn spawn_settings_item(
    locale: &I18n,
    panel: &mut ChildSpawnerCommands,
    layer: Entity,
    (label, control): SettingsItem,
    settings: &GameConfig,
) {
    use SettingsControl::*;
    if StoragePlatform::current() != StoragePlatform::Desktop
        && matches!(
            control,
            Dropdown(SettingsDropdown::WindowMode) | Switch(SwitchField::Reflections)
        )
    {
        return;
    }
    let cell = || Node {
        width: percent(100),
        min_height: px(default_button_size(40.)),
        align_items: AlignItems::Center,
        ..default()
    };
    let mut row = panel.spawn(transparent_node(Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Stretch,
        column_gap: px(18),
        flex_shrink: 0.,
        ..cell()
    }));
    if matches!(control, Dropdown(_)) {
        row.insert(ZIndex(300));
    }
    row.with_children(|row| {
        row.spawn(transparent_node(Node {
            flex_shrink: 0.,
            ..cell()
        }))
        .with_children(|title| {
            title.spawn(localized_text(label, 15., CONTROL_TEXT));
            spawn_help(title, label);
        });
        let align = match control {
            Slider(_) => JustifyContent::Center,
            Dropdown(_) => JustifyContent::FlexEnd,
            _ => JustifyContent::FlexStart,
        };
        let mut area = row.spawn(transparent_node(Node {
            flex_grow: 1.,
            min_width: Val::ZERO,
            justify_content: align,
            ..cell()
        }));
        if matches!(control, Dropdown(_)) {
            area.insert(ZIndex(300));
        }
        area.with_children(|parent| match control {
            Slider(field) => parent.field_slider(field, field.slider(), settings),
            Dropdown(group) => spawn_settings_dropdown(parent, layer, group, locale),
            Segmented(group) => {
                parent.spawn(segmented()).with_children(|row| {
                    group.for_each(|choice| {
                        row.spawn((segment(choice.label(locale)), choice));
                    });
                });
            }
            Switch(field) => {
                parent.spawn((switch(), field));
                parent.spawn((
                    text("", 14., CONTROL_TEXT),
                    SettingsText::Switch(field),
                    Node {
                        margin: UiRect::left(px(10)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
        });
        if let Slider(field) = control {
            spawn_settings_slider_value(row, field);
        }
    });
}

/// 桌面键位按功能分组，窄屏自动换行。
fn spawn_key_bindings(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(key_bindings_columns_bundle())
        .with_children(|columns| {
            for (label, actions) in [
                ("settings.group.general", ActionKeyName::GENERAL.as_slice()),
                (
                    "settings.group.simulation",
                    ActionKeyName::SIMULATION.as_slice(),
                ),
                ("settings.group.mouse", ActionKeyName::MOUSE.as_slice()),
            ] {
                spawn_key_group(columns, label, actions);
            }
        });
}

/// 创建一组可重新绑定的动作。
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
            group.spawn(localized_text(label_key, 18.0, CONTROL_TEXT));
            for action in actions {
                spawn_localized_settings_button(group, SettingsAction::Bind(*action));
            }
        });
}

/// 限定原生调试与桌面文件夹操作的可见平台。
fn spawn_settings_footer(panel: &mut ChildSpawnerCommands) {
    panel.spawn(flex_row_auto(42., 8.)).with_children(|row| {
        #[cfg(not(target_arch = "wasm32"))]
        spawn_localized_settings_button(row, SettingsAction::StartDebugHttp);
        spawn_localized_settings_button(row, SettingsAction::ResetDefaults);
        if StoragePlatform::current() == StoragePlatform::Desktop {
            spawn_localized_settings_button(row, SettingsAction::OpenFolder);
        }
    });
}

/// 将键位分组按可用宽度分列。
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
