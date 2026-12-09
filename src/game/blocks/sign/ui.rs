use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::SignBlock;

use crate::game::block_editing::BlockPanelDropdownDeps;
use crate::game::block_editing::OpenBlockPanelDropdown;
use crate::game::block_editing::widgets::{
    click_material_slot, hover_tooltip_material, set_hover_tooltip, spawn_material_icon_list,
    spawn_material_icon_toggle, sync_dropdown_overlay, update_material_icon,
};
use crate::game::block_editing::world_refresh::apply_block_settings_edit;
use crate::game::blocks::panels::BlockPanelHooks;
use crate::game::blocks::traits::BlockUi;
use crate::game::blocks::{MaterialBlockId, material_catalog};
use crate::game::edit_history::EditHistory;
use crate::game::session::EditableWorldParams;
use crate::game::state::{SolutionState, UiPanelId};
use crate::game::ui::access::{UiContext, ui_icons};
use crate::game::ui::components::{
    BUTTON_BG, PanelOptions, button_border, default_button_size, localized_text, raised_border,
    spawn_panel as spawn_ui_panel, spawn_ui_icon, styled_button, text, transparent_node,
};
use crate::game::ui::core::runtime::UiNavigation;
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::features::block_panels::BlockPanelSystems;
use crate::game::ui::types::{CarriedItem, UiActionLabel, UiPanelBinding};
use crate::game::world::grid::{SignDisplay, SignSettings, WorldBlocks};

const DISPLAY_SLOT: u8 = 0;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignAction {
    EditText,
    ToggleDisplay,
    SetMaterial(MaterialBlockId),
}

#[derive(Component, Clone, Copy)]
struct SignTextPreview;

#[derive(Component, Clone, Copy)]
struct SignDisplaySlot;

#[derive(Component, Clone, Copy)]
struct SignDisplayList;

#[derive(Component, Clone, Copy)]
struct SignMaterialOption(MaterialBlockId);

impl UiActionLabel for SignAction {
    fn label_key(self) -> &'static str {
        match self {
            Self::EditText => "button.sign_edit_text",
            Self::ToggleDisplay | Self::SetMaterial(_) => "button.sign_display",
        }
    }
}

impl BlockUi for SignBlock {
    fn ui_panel(&self) -> Option<UiPanelId> {
        Some(UiPanelId::Sign)
    }
}

pub fn spawn_panel(root: &mut ChildSpawnerCommands) {
    spawn_ui_panel(
        root,
        PanelOptions::new(Val::Auto, "sign.title").closable(),
        UiPanelBinding(UiPanelId::Sign),
        |panel| {
            spawn_row(panel, "panel.sign_text", |row| {
                row.spawn((
                    Node {
                        min_width: Val::Px(160.0),
                        column_gap: Val::Px(8.0),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    },
                    crate::game::ui::core::text_input::NameField::Sign,
                    SignAction::EditText,
                    Pickable::default(),
                ))
                .with_children(|field| {
                    field.spawn((
                        Pickable::IGNORE,
                        text("-", 16.0, crate::game::ui::components::CONTROL_TEXT),
                        SignTextPreview,
                    ));
                    spawn_edit_text_button(field);
                });
            });
            spawn_row(panel, "panel.sign_display", |row| {
                spawn_material_icon_toggle(row, SignDisplaySlot, SignAction::ToggleDisplay);
            });
        },
    );
}

pub fn spawn_overlays(root: &mut ChildSpawnerCommands) {
    spawn_material_icon_list(
        root,
        SignDisplayList,
        material_catalog()
            .iter()
            .map(|(id, _)| (id, SignAction::SetMaterial(id))),
        SignMaterialOption,
        |id| Some(hover_tooltip_material(id)),
    );
}

pub fn register(app: &mut App) {
    app.add_observer(on_click).add_systems(
        Update,
        (update_panel, update_dropdowns)
            .chain()
            .in_set(BlockPanelSystems),
    );
}

inventory::submit! {
    BlockPanelHooks {
        panel: UiPanelId::Sign,
        spawn_panel: spawn_panel,
        spawn_overlays: spawn_overlays,
        register: register,
    }
}

fn spawn_row(
    panel: &mut ChildSpawnerCommands,
    label_key: &'static str,
    controls: impl FnOnce(&mut ChildSpawnerCommands),
) {
    panel
        .spawn(transparent_node(Node {
            width: Val::Percent(100.0),
            min_height: Val::Px(default_button_size(40.0)),
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(4.0),
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            ..default()
        }))
        .with_children(|row| {
            row.spawn(localized_text(
                label_key,
                16.0,
                crate::game::ui::components::CONTROL_TEXT,
            ));
            controls(row);
        });
}

/// 文本后的编辑图标按钮
fn spawn_edit_text_button(parent: &mut ChildSpawnerCommands) {
    let edit = ui_icons().edit;
    let size = default_button_size(36.0);
    parent
        .spawn((
            styled_button(
                Node {
                    width: Val::Px(size),
                    height: Val::Px(size),
                    border: button_border(),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    flex_shrink: 0.0,
                    ..default()
                },
                raised_border(),
                BUTTON_BG,
            ),
            SignAction::EditText,
        ))
        .with_children(|button| {
            spawn_ui_icon(button, edit, 16.0);
        });
}

fn on_click(
    mut click: On<PointerClick>,
    ui_navigation: Res<UiNavigation>,
    mut open_dropdown: ResMut<OpenBlockPanelDropdown>,
    mut carried: ResMut<CarriedItem>,
    mut solution_state: ResMut<SolutionState>,
    mut edit_history: ResMut<EditHistory>,
    mut world: EditableWorldParams,
    actions: Query<&SignAction>,
) {
    if ui_navigation.modal().is_some() || !primary_click(&mut click) {
        return;
    }
    if ui_navigation.active_panel() != Some(UiPanelId::Sign) {
        return;
    }
    let Ok(action) = actions.get(click.entity).copied() else {
        return;
    };
    click.propagate(false);
    let Some(pos) = ui_navigation.active_block_pos() else {
        return;
    };

    let mut settings = world.world.sign_settings(pos);
    match action {
        SignAction::EditText => {
            world
                .commands
                .run_system_cached_with(open_sign_text_prompt, pos);
            return;
        }
        SignAction::ToggleDisplay => {
            if let Some(material) = click_material_slot(
                UiPanelId::Sign,
                DISPLAY_SLOT,
                &mut carried,
                &mut open_dropdown,
            ) {
                settings.display = Some(SignDisplay::Material(material));
                settings.text = None;
            } else {
                return;
            }
        }
        SignAction::SetMaterial(material) => {
            settings.display = Some(SignDisplay::Material(material));
            settings.text = None;
            open_dropdown.close();
        }
    }

    if apply_block_settings_edit(&mut edit_history, &mut world, pos, |blocks| {
        blocks.set_sign_settings(pos, settings);
    }) {
        solution_state.dirty = true;
    }
}

/// 在点击的告示位置打开文字编辑框。
fn open_sign_text_prompt(In(pos): In<IVec3>, mut commands: Commands, world: Res<WorldBlocks>) {
    if !world.blocks().contains_key(&pos) {
        return;
    }
    let current = world.sign_settings(pos).text.unwrap_or_default();
    crate::game::ui::core::text_input::edit_name(
        &mut commands,
        crate::game::ui::core::text_input::NameField::Sign,
        current,
        None,
        move |requested, world| {
            let trimmed = requested.trim();
            let text = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
            world
                .commands()
                .run_system_cached_with(commit_sign_text, (pos, text));
        },
    );
}

/// 提交告示文字时将图标清空，使用同一次编辑结果刷新并标脏。
fn commit_sign_text(
    In((pos, text)): In<(IVec3, Option<String>)>,
    mut history: ResMut<EditHistory>,
    mut world: EditableWorldParams,
    mut solution: ResMut<SolutionState>,
) {
    if apply_block_settings_edit(&mut history, &mut world, pos, |world| {
        world.set_sign_settings(
            pos,
            SignSettings {
                text,
                display: None,
            },
        )
    }) {
        solution.dirty = true;
    }
}

fn update_panel(
    ui_context: UiContext,
    ui_navigation: Res<UiNavigation>,
    world: Res<WorldBlocks>,
    mut preview: Query<&mut Text, With<SignTextPreview>>,
) {
    let _ui_scope = ui_context.enter();
    let Some(pos) = ui_navigation.active_block_pos() else {
        return;
    };
    if ui_navigation.active_panel() != Some(UiPanelId::Sign) {
        return;
    }
    let settings = world.sign_settings(pos);
    let label = settings
        .text
        .as_deref()
        .filter(|text| !text.is_empty())
        .unwrap_or("-");
    for mut text in &mut preview {
        if text.0 != label {
            text.0 = label.to_string();
        }
    }
}

fn update_dropdowns(
    mut deps: BlockPanelDropdownDeps,
    mut display_slots: Query<(Entity, &SignDisplaySlot, &Children)>,
    mut material_options: Query<(&SignMaterialOption, &Children)>,
    mut material_icons: Query<&mut ImageNode>,
    mut lists: Query<(&SignDisplayList, &mut Node, &mut Visibility, &ComputedNode)>,
    triggers: Query<(&SignAction, &ComputedNode, &UiGlobalTransform), With<Button>>,
) {
    let _ui_scope = deps.ui_context.enter();
    let panel = UiPanelId::Sign;
    let panel_active = deps.ui_navigation.active_panel() == Some(panel);
    let open = panel_active && deps.open_dropdown.is_open(panel, DISPLAY_SLOT);

    let window = deps.windows.single().ok();
    let viewport = window
        .map(|w| Vec2::new(w.width(), w.height()) / deps.ui_scale.0.max(0.01))
        .unwrap_or(Vec2::ZERO);
    for (_, mut style, mut visibility, list_node) in &mut lists {
        let trigger = triggers.iter().find_map(|(action, node, transform)| {
            (*action == SignAction::ToggleDisplay && !node.is_empty()).then_some((node, transform))
        });
        sync_dropdown_overlay(
            open,
            &mut style,
            &mut visibility,
            list_node,
            trigger,
            viewport,
        );
    }

    if !panel_active {
        return;
    }

    // 不缓存「已填充」：关面板时本系统被 run_if 跳过，Local 清不掉，二次打开会跳过刷新
    let Some(icons) = deps.block_icons.as_ref() else {
        return;
    };
    let block_icons = icons.as_ref();
    for (option, children) in &mut material_options {
        update_material_icon(children, Some(option.0), block_icons, &mut material_icons);
    }

    let material = deps.ui_navigation.active_block_pos().and_then(|pos| {
        match deps.world.sign_settings(pos).display {
            Some(SignDisplay::Material(material)) => Some(material),
            _ => None,
        }
    });
    for (entity, _, children) in &mut display_slots {
        update_material_icon(children, material, block_icons, &mut material_icons);
        set_hover_tooltip(
            &mut deps.commands,
            entity,
            material.map(hover_tooltip_material),
        );
    }
}
