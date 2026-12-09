use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
use bevy::prelude::*;
use bevy::text::{EditableText, TextCursorStyle};
use bevy::ui_widgets::{Button, TextInput};

use crate::game::blocks::BlockKind;
use crate::game::state::UiPanelId;
use crate::game::ui::components::{
    BUTTON_BG, CONTROL_TEXT, PanelOptions, default_button_size, default_font_size, input_surface,
    raised_border, recessed_surface, scroll_container, scroll_content, slider_bundle, slider_fill,
    slider_knob, spawn_panel, text, text_button,
};
use crate::game::ui::features::save_settings::types::{SaveSettingsAction, ScenePage};
use crate::game::ui::types::{
    HOTBAR_SLOTS, HoverTooltip, InventoryItem, InventoryItems, UiPanelBinding,
};
use crate::shared::i18n::I18n;
use crate::shared::save::{PlayerSave, SaveSettingsData, SkyPreset};

/// 光照滑条上限，覆盖室内到晴天直射日光的常用范围。
pub const MAX_LIGHT_INTENSITY: f32 = 100_000.0;
/// 表单说明文字的统一颜色。
const HINT_COLOR: Color = Color::srgb_u8(82, 98, 98);

/// 为全套预设与独立背景选择共用显示名称。
pub(crate) const SKY_PRESETS: [(SkyPreset, &str); 4] = [
    (SkyPreset::Clouds, "save_settings.sky_clouds"),
    (SkyPreset::DeepSpace, "save_settings.sky_deep_space"),
    (SkyPreset::MilkyWay, "save_settings.sky_milky_way"),
    (SkyPreset::Nebula, "save_settings.sky_nebula"),
];

/// 存档设置页挂载时使用的只读快照。
#[derive(Clone)]
pub struct SaveSettingsSpawnCtx {
    pub data: SaveSettingsData,
    pub edit_mode: bool,
}

/// 天空盒预览图片，保持水平十字贴图的 4:3 比例。
#[derive(Component)]
pub struct SaveSettingsSkyboxPreview;

/// 由草稿状态同步的短文案。
#[derive(Component, Clone, Copy)]
pub enum SaveSettingsValueText {
    LightIntensity,
    FilterMode,
    EditFilter,
    SkyboxAction,
    SkyboxEmpty,
    Status,
}

/// 独立数字输入框的语义，角度在界面中使用度数。
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveSettingsNumberField {
    LightX,
    LightY,
    LightZ,
    SpawnX,
    SpawnY,
    SpawnZ,
    SpawnYaw,
    SpawnPitch,
}

/// 设置页图标显示固定物品，或跟随草稿中指定的快捷栏槽位。
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum SaveSettingsItemIcon {
    Item(InventoryItem),
    Slot(usize),
}

/// 叠在方块图标中央的黑白名单标记。
#[derive(Component, Clone, Copy)]
pub struct SaveSettingsFilterMark(pub BlockKind);

/// 光照滑条，取值为 0–100 的百分比。
#[derive(Component, Clone, Copy)]
pub struct SaveSettingsLightSlider;

/// 光照滑条的填充和滑块，随原生滑条数值更新。
#[derive(Component)]
pub struct SaveSettingsSliderPart(pub bool);

/// 构建可滚动的分区表单，底部总保存按钮保持可见。
pub fn spawn_save_settings_panel(
    root: &mut ChildSpawnerCommands,
    view: &SaveSettingsSpawnCtx,
    locale: &I18n,
) {
    spawn_panel(
        root,
        PanelOptions::viewport("save_settings.title", Val::Px(1000.0)).closable(),
        (
            UiPanelBinding(UiPanelId::Settings),
            TabGroup {
                modal: true,
                ..default()
            },
        ),
        |panel| {
            if view.edit_mode {
                panel
                    .spawn(crate::game::ui::components::tab_bar())
                    .with_children(|tabs| {
                        for (page, key) in [
                            (ScenePage::Environment, "save_settings.environment"),
                            (ScenePage::Spawn, "save_settings.solution_spawn"),
                            (ScenePage::Loadout, "save_settings.factory_filter"),
                        ] {
                            tabs.spawn((
                                crate::game::ui::components::tab_button(Node {
                                    height: Val::Px(38.0),
                                    ..default()
                                }),
                                SaveSettingsAction::ShowPage(page),
                            ))
                            .with_child(
                                crate::game::ui::components::localized_text(
                                    key,
                                    14.0,
                                    CONTROL_TEXT,
                                ),
                            );
                        }
                    });
            }
            panel.spawn(scroll_container()).with_children(|container| {
                container
                    .spawn(scroll_content(4.0))
                    .with_children(|content| {
                        content.spawn((
                            text(locale.t("save_settings.draft_hint"), 11.0, HINT_COLOR),
                            Pickable::IGNORE,
                        ));
                        section(
                            locale,
                            content,
                            ScenePage::Environment,
                            "save_settings.sky_presets",
                            |card| {
                                sky_buttons(locale, card, true);
                            },
                        );
                        section(
                            locale,
                            content,
                            ScenePage::Environment,
                            "save_settings.skybox",
                            |card| {
                                sky_buttons(locale, card, false);
                                card.spawn(Node {
                                    width: Val::Percent(100.0),
                                    flex_wrap: FlexWrap::Wrap,
                                    column_gap: Val::Px(20.0),
                                    row_gap: Val::Px(12.0),
                                    ..default()
                                })
                                .with_children(|row| {
                                    row.spawn((
                                        Node {
                                            width: Val::Percent(100.0),
                                            max_width: Val::Px(320.0),
                                            aspect_ratio: Some(4.0 / 3.0),
                                            flex_shrink: 0.0,
                                            align_items: AlignItems::Center,
                                            justify_content: JustifyContent::Center,
                                            overflow: Overflow::clip(),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgb(0.07, 0.09, 0.11)),
                                        Pickable::IGNORE,
                                    ))
                                    .with_children(
                                        |preview| {
                                            preview.spawn((
                                                ImageNode::default(),
                                                SaveSettingsSkyboxPreview,
                                                Pickable::IGNORE,
                                                Node {
                                                    position_type: PositionType::Absolute,
                                                    width: Val::Percent(100.0),
                                                    height: Val::Percent(100.0),
                                                    ..default()
                                                },
                                            ));
                                            preview.spawn((
                                                text("", 12.0, HINT_COLOR),
                                                SaveSettingsValueText::SkyboxEmpty,
                                                Pickable::IGNORE,
                                            ));
                                        },
                                    );
                                    row.spawn(Node {
                                        flex_direction: FlexDirection::Column,
                                        flex_grow: 1.0,
                                        flex_basis: Val::Px(220.0),
                                        row_gap: Val::Px(12.0),
                                        ..default()
                                    })
                                    .with_children(
                                        |details| {
                                            details.spawn((
                                                text(
                                                    locale.t("save_settings.skybox_hint"),
                                                    11.0,
                                                    HINT_COLOR,
                                                ),
                                                Pickable::IGNORE,
                                            ));
                                            details
                                                .spawn(Node {
                                                    flex_wrap: FlexWrap::Wrap,
                                                    column_gap: Val::Px(8.0),
                                                    row_gap: Val::Px(8.0),
                                                    ..default()
                                                })
                                                .with_children(|buttons| {
                                                    action_button(
                                                        locale,
                                                        buttons,
                                                        SaveSettingsAction::UploadSkybox,
                                                        "",
                                                        Some(SaveSettingsValueText::SkyboxAction),
                                                    );
                                                    action_button(
                                                        locale,
                                                        buttons,
                                                        SaveSettingsAction::ClearSkybox,
                                                        "save_settings.clear_skybox",
                                                        None,
                                                    );
                                                });
                                        },
                                    );
                                });
                            },
                        );
                        section(
                            locale,
                            content,
                            ScenePage::Environment,
                            "save_settings.global_light",
                            |card| {
                                card.spawn(Node {
                                    align_items: AlignItems::Center,
                                    ..default()
                                })
                                .with_children(|header| {
                                    header.spawn((
                                        text(
                                            locale.t("save_settings.light_direction"),
                                            12.0,
                                            CONTROL_TEXT,
                                        ),
                                        Pickable::IGNORE,
                                    ));
                                    crate::game::ui::components::spawn_help(
                                        header,
                                        "save_settings.light_direction",
                                    );
                                });
                                let dir = crate::game::world::rendering::resolved_sun_direction(
                                    view.data.light_direction,
                                );
                                number_row(
                                    locale,
                                    card,
                                    &[
                                        (SaveSettingsNumberField::LightX, "X", dir.x),
                                        (SaveSettingsNumberField::LightY, "Y", dir.y),
                                        (SaveSettingsNumberField::LightZ, "Z", dir.z),
                                    ],
                                );
                                action_button(
                                    locale,
                                    card,
                                    SaveSettingsAction::CaptureLightDirection,
                                    "save_settings.capture_light",
                                    None,
                                );
                                card.spawn((
                                    text(
                                        locale.t("save_settings.light_intensity"),
                                        12.0,
                                        CONTROL_TEXT,
                                    ),
                                    Pickable::IGNORE,
                                ));
                                let percent = (view.data.light_intensity / MAX_LIGHT_INTENSITY
                                    * 100.0)
                                    .clamp(0.0, 100.0);
                                card.spawn(slider_bundle(SaveSettingsLightSlider, percent))
                                    .with_children(|slider| {
                                        slider.spawn((
                                            slider_fill(percent),
                                            SaveSettingsSliderPart(false),
                                        ));
                                        slider.spawn((
                                            slider_knob(percent),
                                            SaveSettingsSliderPart(true),
                                        ));
                                    });
                                card.spawn((
                                    text("", 11.0, HINT_COLOR),
                                    SaveSettingsValueText::LightIntensity,
                                    Pickable::IGNORE,
                                ));
                            },
                        );
                        if view.edit_mode {
                            section(
                                locale,
                                content,
                                ScenePage::Spawn,
                                "save_settings.solution_spawn",
                                |card| {
                                    let spawn =
                                        view.data.solution_spawn.clone().unwrap_or(PlayerSave {
                                            x: 0.5,
                                            y: 2.78,
                                            z: 10.5,
                                            yaw: 0.0,
                                            pitch: -0.15,
                                            flying: false,
                                        });
                                    number_row(
                                        locale,
                                        card,
                                        &[
                                            (SaveSettingsNumberField::SpawnX, "X", spawn.x),
                                            (SaveSettingsNumberField::SpawnY, "Y", spawn.y),
                                            (SaveSettingsNumberField::SpawnZ, "Z", spawn.z),
                                        ],
                                    );
                                    number_row(
                                        locale,
                                        card,
                                        &[
                                            (
                                                SaveSettingsNumberField::SpawnYaw,
                                                "save_settings.yaw",
                                                spawn.yaw.to_degrees(),
                                            ),
                                            (
                                                SaveSettingsNumberField::SpawnPitch,
                                                "save_settings.pitch",
                                                spawn.pitch.to_degrees(),
                                            ),
                                        ],
                                    );
                                    action_button(
                                        locale,
                                        card,
                                        SaveSettingsAction::CaptureSolutionSpawn,
                                        "save_settings.capture_spawn",
                                        None,
                                    );
                                },
                            );
                            section(
                                locale,
                                content,
                                ScenePage::Loadout,
                                "save_settings.solution_hotbar",
                                |card| {
                                    card.spawn((
                                        text(
                                            locale.t("save_settings.hotbar_hint"),
                                            11.0,
                                            HINT_COLOR,
                                        ),
                                        Pickable::IGNORE,
                                    ));
                                    card.spawn(item_grid()).with_children(|row| {
                                        for index in 0..HOTBAR_SLOTS {
                                            item_button(
                                                row,
                                                SaveSettingsAction::SelectHotbarSlot(index),
                                                SaveSettingsItemIcon::Slot(index),
                                            );
                                        }
                                    });
                                    card.spawn(item_grid()).with_children(|row| {
                                        action_button(
                                            locale,
                                            row,
                                            SaveSettingsAction::AssignHotbarItem(None),
                                            "save_settings.clear_slot",
                                            None,
                                        );
                                        action_button(
                                            locale,
                                            row,
                                            SaveSettingsAction::ResetHotbar,
                                            "save_settings.reset_hotbar",
                                            None,
                                        );
                                    });
                                    card.spawn((
                                        text(
                                            locale.t("save_settings.factory_filter"),
                                            15.0,
                                            CONTROL_TEXT,
                                        ),
                                        Pickable::IGNORE,
                                    ));
                                    card.spawn(item_grid()).with_children(|palette| {
                                        for item in InventoryItems::for_solution(None, None)
                                            .backpack
                                            .into_iter()
                                            .flatten()
                                        {
                                            item_button(
                                                palette,
                                                match item {
                                                    InventoryItem::Block(kind)
                                                        if kind.is_factory() =>
                                                    {
                                                        SaveSettingsAction::ToggleFactoryBlock(kind)
                                                    }
                                                    _ => SaveSettingsAction::AssignHotbarItem(
                                                        Some(item),
                                                    ),
                                                },
                                                SaveSettingsItemIcon::Item(item),
                                            );
                                        }
                                    });
                                    action_button(
                                        locale,
                                        card,
                                        SaveSettingsAction::TogglePaletteEdit,
                                        "",
                                        Some(SaveSettingsValueText::EditFilter),
                                    );
                                    action_button(
                                        locale,
                                        card,
                                        SaveSettingsAction::ToggleFactoryFilterMode,
                                        "",
                                        Some(SaveSettingsValueText::FilterMode),
                                    );
                                },
                            );
                        }
                    });
            });
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: Val::Px(12.0),
                    row_gap: Val::Px(8.0),
                    padding: UiRect::top(Val::Px(10.0)),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|footer| {
                    footer.spawn((
                        text("", 11.0, HINT_COLOR),
                        SaveSettingsValueText::Status,
                        Pickable::IGNORE,
                        Node {
                            flex_grow: 1.0,
                            flex_basis: Val::Px(160.0),
                            ..default()
                        },
                    ));
                    action_button(
                        locale,
                        footer,
                        SaveSettingsAction::Save,
                        "save_settings.save",
                        None,
                    );
                });
        },
    );
}

/// 在较窄的设置面板中让图标按行换行。
fn item_grid() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(6.0),
        row_gap: Val::Px(6.0),
        ..default()
    }
}

/// 绘制可点击的物品格，把快捷键和过滤标记叠在物品上方。
fn item_button(
    parent: &mut ChildSpawnerCommands,
    action: SaveSettingsAction,
    icon: SaveSettingsItemIcon,
) {
    let size = Val::Px(default_button_size(50.0));
    let mut button = parent.spawn((
        Button,
        bevy::picking::hover::Hovered::default(),
        action,
        crate::game::ui::components::slot_surface(Node {
            width: size,
            height: size,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        }),
    ));
    if let SaveSettingsItemIcon::Item(item) = icon {
        button.insert(HoverTooltip {
            name_key: item.name_key(),
            description_key: item.description_key(),
        });
    }
    button.with_children(|slot| {
        slot.spawn((
            ImageNode::default(),
            icon,
            Pickable::IGNORE,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
        ));
        match action {
            SaveSettingsAction::ToggleFactoryBlock(kind) => {
                slot.spawn((
                    text("", 32.0, Color::srgb_u8(187, 40, 53)),
                    SaveSettingsFilterMark(kind),
                    ZIndex(1),
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                ));
            }
            SaveSettingsAction::SelectHotbarSlot(index) => {
                slot.spawn((
                    text((index + 1).to_string(), 10.0, CONTROL_TEXT),
                    ZIndex(1),
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(1.0),
                        left: Val::Px(3.0),
                        ..default()
                    },
                ));
            }
            _ => {}
        }
    });
}

/// 统一分区卡片的间距、背景和标题。
fn section(
    locale: &I18n,
    parent: &mut ChildSpawnerCommands,
    page: ScenePage,
    title: &'static str,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn(recessed_surface(
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                row_gap: Val::Px(10.0),
                padding: UiRect::all(Val::Px(14.0)),
                ..default()
            },
            Color::srgb_u8(245, 247, 242),
        ))
        .insert(page)
        .with_children(|card| {
            card.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|header| {
                header.spawn((text(locale.t(title), 15.0, CONTROL_TEXT), Pickable::IGNORE));
                crate::game::ui::components::spawn_help(header, title);
            });
            content(card);
        });
}

/// 显示整套预设或只调整天空的按钮。
fn sky_buttons(locale: &I18n, card: &mut ChildSpawnerCommands, include_lighting: bool) {
    card.spawn(Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(8.0),
        row_gap: Val::Px(8.0),
        ..default()
    })
    .with_children(|row| {
        if !include_lighting {
            action_button(
                locale,
                row,
                SaveSettingsAction::SetSkyBackground(None),
                "save_settings.sky_auto",
                None,
            );
        }
        for (preset, label) in SKY_PRESETS {
            let action = if include_lighting {
                SaveSettingsAction::ApplySkyPreset(preset)
            } else {
                SaveSettingsAction::SetSkyBackground(Some(preset))
            };
            action_button(locale, row, action, label, None);
        }
    });
}

/// 创建表单动作按钮并绑定本地化文本。
fn action_button(
    locale: &I18n,
    parent: &mut ChildSpawnerCommands,
    action: SaveSettingsAction,
    label: &'static str,
    marker: Option<SaveSettingsValueText>,
) {
    parent
        .spawn((
            text_button(
                Node {
                    min_height: Val::Px(default_button_size(32.0)),
                    flex_shrink: 0.0,
                    align_self: AlignSelf::FlexStart,
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                    ..default()
                },
                raised_border(),
                BUTTON_BG,
            ),
            action,
        ))
        .with_children(|button| {
            let mut label = button.spawn((
                text(
                    if label.is_empty() {
                        ""
                    } else {
                        locale.t(label)
                    },
                    12.0,
                    Color::WHITE,
                ),
                Pickable::IGNORE,
            ));
            if let Some(marker) = marker {
                label.insert(marker);
            }
        });
}

/// 使用原生文本编辑器构建可以自动换行的独立数字输入框。
fn number_row(
    locale: &I18n,
    parent: &mut ChildSpawnerCommands,
    fields: &[(SaveSettingsNumberField, &'static str, f32)],
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(12.0),
            row_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|row| {
            for &(field, label, value) in fields {
                row.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    flex_basis: Val::Px(120.0),
                    min_width: Val::Px(80.0),
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|column| {
                    column.spawn((
                        text(
                            if label.starts_with("save_settings.") {
                                locale.t(label)
                            } else {
                                label
                            },
                            10.0,
                            HINT_COLOR,
                        ),
                        Pickable::IGNORE,
                    ));
                    column
                        .spawn(input_surface(Node {
                            width: Val::Percent(100.0),
                            min_height: Val::Px(38.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            align_items: AlignItems::Center,
                            ..default()
                        }))
                        .with_children(|input| {
                            input.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                EditableText {
                                    allow_newlines: false,
                                    max_characters: Some(24),
                                    visible_lines: Some(1.0),
                                    ..EditableText::new(format!("{value:.3}"))
                                },
                                TextInput,
                                TabIndex(0),
                                TextFont {
                                    font_size: default_font_size(13.0),
                                    ..default()
                                },
                                TextColor(CONTROL_TEXT),
                                TextLayout::no_wrap(),
                                TextCursorStyle::default(),
                                field,
                            ));
                        });
                });
            }
        });
}
