use crate::game::ui::components::form::{
    BoundField, FormBuilder, single_line_input, slot_button, slot_number,
};
use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
use bevy::prelude::*;

use super::types::{
    SaveSettingsAction,
    SaveSettingsAction::*,
    SaveSettingsUiState, ScenePage,
    ScenePage::{Environment, Loadout, Spawn},
    SkyboxPreview,
};
use crate::game::blocks::BlockKind;
use crate::game::state::{SolutionState, UiPanelId, WorldEntryMode};
use crate::game::ui::UiNavigation;
use crate::game::ui::components::{
    CONTROL_TEXT, PanelOptions, default_button_size, input_surface, localized_text,
    recessed_surface, scroll_container, scroll_content, spawn_help, spawn_panel, text, text_button,
};
use crate::game::ui::types::{
    HOTBAR_SLOTS, InventoryItem, InventoryItems, LocalizedText, PanelVisibility,
};
use crate::shared::save::{PlayerSave, SaveSettingsData, SaveState, SkyPreset, read_save_settings};
use crate::shared::{persistent_storage::read_save_asset, save_format::SKYBOX_FILE};

/// 光照滑条上限，覆盖室内到晴天直射日光的常用范围。
pub(super) const LIGHT: BoundField<SaveSettingsData> = BoundField {
    min: 0.0,
    max: 100_000.0,
    step: 1.0,
    get: |s| s.light_intensity,
    set: |s, v| s.light_intensity = v,
};
/// 表单说明文字的统一颜色。
const HINT_COLOR: Color = Color::srgb_u8(82, 98, 98);

/// 为全套预设与独立背景选择共用显示名称。
pub(super) const SKY_PRESETS: [(SkyPreset, &str); 4] = [
    (SkyPreset::Clouds, "save_settings.sky_clouds"),
    (SkyPreset::DeepSpace, "save_settings.sky_deep_space"),
    (SkyPreset::MilkyWay, "save_settings.sky_milky_way"),
    (SkyPreset::Nebula, "save_settings.sky_nebula"),
];

/// 由草稿状态同步的短文案。
#[derive(Component, Clone, Copy)]
pub(super) enum FieldText {
    FilterMark(BlockKind),
    LightIntensity,
    FilterMode,
    EditFilter,
    SkyboxAction,
    SkyboxEmpty,
    Status,
}

/// 独立数字输入框的语义，角度在界面中使用度数。
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum NumberField {
    LightX,
    LightY,
    LightZ,
    SpawnX,
    SpawnY,
    SpawnZ,
    SpawnYaw,
    SpawnPitch,
}

/// 读取出生点，与保存校验共用缺省姿态。
pub(super) fn spawn_point(data: &SaveSettingsData) -> PlayerSave {
    data.solution_spawn.clone().unwrap_or(PlayerSave {
        x: 0.5,
        y: 2.78,
        z: 10.5,
        yaw: 0.0,
        pitch: -0.15,
        flying: false,
    })
}

impl NumberField {
    /// 将光照方向分解为可编辑的分量。
    pub(super) fn light(dir: Vec3) -> [(Self, &'static str, f32); 3] {
        [
            (Self::LightX, "X", dir.x),
            (Self::LightY, "Y", dir.y),
            (Self::LightZ, "Z", dir.z),
        ]
    }

    /// 显示出生坐标和角度，采集时使用相同的单位。
    pub(super) fn player(spawn: &PlayerSave) -> [(Self, &'static str, f32); 5] {
        [
            (Self::SpawnX, "X", spawn.x),
            (Self::SpawnY, "Y", spawn.y),
            (Self::SpawnZ, "Z", spawn.z),
            (Self::SpawnYaw, "save_settings.yaw", spawn.yaw.to_degrees()),
            (
                Self::SpawnPitch,
                "save_settings.pitch",
                spawn.pitch.to_degrees(),
            ),
        ]
    }
}

/// 将天空盒、目录物品和草稿快捷栏绑定到对应的图片节点。
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldImage {
    Skybox,
    Item(InventoryItem),
    Slot(usize),
}

/// 光照滑条，取值为 0–100 的百分比。
#[derive(Component, Clone, Copy)]
pub(super) struct LightSlider;

/// 自由存档只展示环境页，谜题编辑器额外提供出生点和解法物品栏。
const PAGES: [(ScenePage, &str); 3] = [
    (Environment, "save_settings.environment"),
    (Spawn, "save_settings.solution_spawn"),
    (Loadout, "save_settings.factory_filter"),
];

/// 分区的所属页、标题与控件构造器。
type Section = (
    ScenePage,
    &'static str,
    fn(&mut ChildSpawnerCommands, &SaveSettingsData),
);

/// 同一页可包含多个卡片，切换页签时保留已挂载的输入框。
const SECTIONS: [Section; 5] = [
    (Environment, "save_settings.sky_presets", |card, _| {
        sky_buttons(card, true)
    }),
    (Environment, "save_settings.skybox", |card, _| {
        skybox_controls(card)
    }),
    (Environment, "save_settings.global_light", light_controls),
    (Spawn, "save_settings.solution_spawn", spawn_controls),
    (Loadout, "save_settings.solution_hotbar", |card, _| {
        loadout_controls(card)
    }),
];

/// 每次打开面板都重建草稿，原生输入框在保存时统一读取。
pub(crate) fn mount_save_settings(
    mut commands: Commands,
    root: Option<Res<crate::game::ui::core::host::PlayingUiRootEntity>>,
    mut nav: ResMut<UiNavigation>,
    save: Res<SaveState>,
    solution: Res<SolutionState>,
    mut draft: ResMut<SaveSettingsUiState>,
    mut images: ResMut<Assets<Image>>,
) {
    let (Some(root), Some(slot)) = (root, &save.current) else {
        return;
    };
    if !nav.is_paused() {
        return;
    }
    let skybox = read_save_asset(&slot.storage_path(), SKYBOX_FILE)
        .map(|bytes| SkyboxPreview::load(bytes, draft.skybox.take(), &mut images));
    *draft = SaveSettingsUiState {
        slot: Some(slot.clone()),
        data: read_save_settings(slot).unwrap_or_default(),
        skybox,
        edit_mode: solution.entry == WorldEntryMode::EditPuzzle,
        ..default()
    };
    nav.mount_panel(
        &mut commands,
        Some(root.0),
        UiPanelId::SaveSettings,
        None,
        |parent| spawn_save_settings_panel(parent, &draft.data, draft.edit_mode),
    );
}

/// 构建可滚动的分区表单，底部总保存按钮保持可见。
fn spawn_save_settings_panel(
    root: &mut ChildSpawnerCommands,
    data: &SaveSettingsData,
    edit_mode: bool,
) {
    let tab_group = TabGroup {
        modal: true,
        ..default()
    };
    spawn_panel(
        root,
        PanelOptions::viewport("save_settings.title", px(1000)).closable(),
        (PanelVisibility::Bound(UiPanelId::SaveSettings), tab_group),
        |panel| {
            if edit_mode {
                panel.form_tabs(PAGES.map(|(page, key)| (ShowPage(page), key)), true);
            }
            panel.spawn(scroll_container()).with_children(|container| {
                container
                    .spawn(scroll_content(4.0))
                    .with_children(|content| {
                        content.spawn(hint("save_settings.draft_hint"));
                        for (page, title, build) in SECTIONS {
                            if edit_mode || page == Environment {
                                section(content, page, title, |card| build(card, data));
                            }
                        }
                    });
            });
            panel
                .spawn(Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::top(px(10)),
                    flex_shrink: 0.0,
                    ..form_row(12., 8.)
                })
                .with_children(|footer| {
                    footer.spawn((
                        FieldText::Status.label(11.),
                        Node {
                            flex_grow: 1.0,
                            flex_basis: px(160),
                            ..default()
                        },
                    ));
                    named_button(footer, Save, "save_settings.save");
                });
        },
    );
}

/// 折行区域占满可用宽度，页脚与输入行共用间距规则。
fn form_row(horizontal: f32, vertical: f32) -> Node {
    Node {
        width: percent(100),
        column_gap: px(horizontal),
        row_gap: px(vertical),
        flex_wrap: FlexWrap::Wrap,
        ..default()
    }
}

/// 草稿说明统一使用辅助文字样式。
fn hint(key: &'static str) -> impl Bundle {
    (localized_text(key, 11., HINT_COLOR), Pickable::IGNORE)
}

impl FieldText {
    /// 用标记关联草稿值和展示文案。
    fn label(self, size: f32) -> impl Bundle {
        (text("", size, HINT_COLOR), self, Pickable::IGNORE)
    }
}

impl FieldImage {
    /// 背景预览覆盖占位文案，物品图标直接撑满槽位。
    fn bundle(self) -> impl Bundle {
        let position_type = match self {
            Self::Skybox => PositionType::Absolute,
            _ => PositionType::Relative,
        };
        (
            ImageNode::default(),
            self,
            Pickable::IGNORE,
            Node {
                position_type,
                width: percent(100),
                height: percent(100),
                ..default()
            },
        )
    }
}

/// 布局天空背景选择、预览与上传操作。
fn skybox_controls(card: &mut ChildSpawnerCommands) {
    sky_buttons(card, false);
    card.spawn(form_row(20., 12.)).with_children(|row| {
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
        .with_children(|preview| {
            preview.spawn(FieldImage::Skybox.bundle());
            preview.spawn(FieldText::SkyboxEmpty.label(12.));
        });
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: Val::Px(220.0),
            row_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|details| {
            details.spawn(hint("save_settings.skybox_hint"));
            details.spawn(button_grid(8.0)).with_children(|buttons| {
                action_button(buttons, UploadSkybox, FieldText::SkyboxAction);
                named_button(buttons, ClearSkybox, "save_settings.clear_skybox");
            });
        });
    });
}

/// 布局光照方向和亮度。
fn light_controls(card: &mut ChildSpawnerCommands, data: &SaveSettingsData) {
    heading(card, "save_settings.light_direction", 12., 0.);
    let dir = crate::game::world::rendering::resolved_sun_direction(data.light_direction);
    number_row(card, &NumberField::light(dir));
    named_button(card, CaptureLightDirection, "save_settings.capture_light");
    card.spawn((
        localized_text("save_settings.light_intensity", 12.0, CONTROL_TEXT),
        Pickable::IGNORE,
    ));
    card.field_slider(LightSlider, LIGHT, data);
    card.spawn(FieldText::LightIntensity.label(11.));
}

/// 布局解法出生点和相机视角。
fn spawn_controls(card: &mut ChildSpawnerCommands, data: &SaveSettingsData) {
    let fields = NumberField::player(&spawn_point(data));
    number_row(card, &fields[..3]);
    number_row(card, &fields[3..]);
    named_button(card, CaptureSolutionSpawn, "save_settings.capture_spawn");
}

/// 布局初始快捷栏和可用方块选择。
fn loadout_controls(card: &mut ChildSpawnerCommands) {
    card.spawn(hint("save_settings.hotbar_hint"));
    card.spawn(button_grid(6.0)).with_children(|row| {
        for index in 0..HOTBAR_SLOTS {
            item_button(row, SelectHotbarSlot(index), FieldImage::Slot(index));
        }
    });
    card.spawn(button_grid(6.0)).with_children(|row| {
        named_button(row, AssignHotbarItem(None), "save_settings.clear_slot");
        named_button(row, ResetHotbar, "save_settings.reset_hotbar");
    });
    card.spawn((
        localized_text("save_settings.factory_filter", 15.0, CONTROL_TEXT),
        Pickable::IGNORE,
    ));
    card.spawn(button_grid(6.0)).with_children(|palette| {
        for item in InventoryItems::for_solution(None, None)
            .backpack
            .into_iter()
            .flatten()
        {
            item_button(
                palette,
                AssignHotbarItem(Some(item)),
                FieldImage::Item(item),
            );
        }
    });
    action_button(card, TogglePaletteEdit, FieldText::EditFilter);
    action_button(card, ToggleFactoryFilterMode, FieldText::FilterMode);
}

/// 在较窄的设置面板中让图标按行换行。
fn button_grid(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(gap),
        row_gap: Val::Px(gap),
        ..default()
    }
}

/// 绘制可点击的物品格，把快捷键和过滤标记叠在物品上方。
fn item_button(parent: &mut ChildSpawnerCommands, action: SaveSettingsAction, icon: FieldImage) {
    let mut button = parent.spawn((slot_button(50.0), action));
    if let FieldImage::Item(item) = icon {
        button.insert(item.tooltip());
    }
    button.with_children(|slot| {
        slot.spawn(icon.bundle());
        if let Some(kind) = action.factory_block() {
            slot.spawn((
                text("", 32.0, Color::srgb_u8(187, 40, 53)),
                FieldText::FilterMark(kind),
                ZIndex(1),
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
            ));
        } else if let SelectHotbarSlot(index) = action {
            slot.spawn(slot_number(index, 3.0, 1.0));
        }
    });
}

/// 统一分区卡片的间距、背景和标题。
fn section(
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
            heading(card, title, 15., 8.);
            content(card);
        });
}

/// 标题和问号提示使用同一个语言键。
fn heading(card: &mut ChildSpawnerCommands, key: &'static str, size: f32, gap: f32) {
    card.spawn(Node {
        align_items: AlignItems::Center,
        column_gap: px(gap),
        ..default()
    })
    .with_children(|header| {
        header.spawn((localized_text(key, size, CONTROL_TEXT), Pickable::IGNORE));
        spawn_help(header, key);
    });
}

/// 显示整套预设或只调整天空的按钮。
fn sky_buttons(card: &mut ChildSpawnerCommands, include_lighting: bool) {
    card.spawn(button_grid(8.0)).with_children(|row| {
        if !include_lighting {
            named_button(row, SetSkyBackground(None), "save_settings.sky_auto");
        }
        for (preset, label) in SKY_PRESETS {
            let action = if include_lighting {
                ApplySkyPreset(preset)
            } else {
                SetSkyBackground(Some(preset))
            };
            named_button(row, action, label);
        }
    });
}

/// 固定文案在挂载时绑定语言资源。
fn named_button(parent: &mut ChildSpawnerCommands, action: SaveSettingsAction, key: &'static str) {
    action_button(parent, action, LocalizedText { key });
}

/// 让静态语言键与草稿派生文字共用按钮外观。
fn action_button(
    parent: &mut ChildSpawnerCommands,
    action: SaveSettingsAction,
    binding: impl Bundle,
) {
    parent
        .spawn((
            text_button(Node {
                min_height: Val::Px(default_button_size(32.0)),
                flex_shrink: 0.0,
                align_self: AlignSelf::FlexStart,
                padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                ..default()
            }),
            action,
        ))
        .with_child((text("", 12.0, Color::WHITE), binding, Pickable::IGNORE));
}

/// 使用原生文本编辑器构建可以自动换行的独立数字输入框。
fn number_row(parent: &mut ChildSpawnerCommands, fields: &[(NumberField, &'static str, f32)]) {
    parent.spawn(form_row(12., 8.)).with_children(|row| {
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
                column.spawn((localized_text(label, 10.0, HINT_COLOR), Pickable::IGNORE));
                column
                    .spawn(input_surface(Node {
                        width: Val::Percent(100.0),
                        min_height: Val::Px(38.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        align_items: AlignItems::Center,
                        ..default()
                    }))
                    .with_child((
                        single_line_input(format!("{value:.3}"), 13.0, Overflow::clip()),
                        TabIndex(0),
                        field,
                    ));
            });
        }
    });
}
