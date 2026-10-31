use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::GeneratorBlock;

use crate::game::edit_history::EditHistory;

use crate::game::block_editing::BlockPanelDropdownDeps;
use crate::game::block_editing::OpenBlockPanelDropdown;
use crate::game::block_editing::widgets::{
    click_material_slot, hover_tooltip_material, set_hover_tooltip, spawn_facing_radio_row,
    spawn_labeled_panel_button, spawn_material_icon_list, spawn_material_icon_toggle,
    sync_dropdown_overlay, sync_facing_radio_buttons, update_material_icon,
};
use crate::game::block_editing::world_refresh::apply_block_settings_edit;
use crate::game::blocks::panels::BlockPanelHooks;
use crate::game::blocks::traits::BlockUi;
use crate::game::blocks::{BlockKind, MaterialBlockId, material_catalog};
use crate::game::session::EditableWorldParams;
use crate::game::state::{SolutionState, UiPanelId};
use crate::game::ui::access::{UiContext, i18n};
use crate::game::ui::components::{
    PanelOptions, default_button_size, localized_text, spawn_panel as spawn_ui_panel, text,
    transparent_node,
};
use crate::game::ui::core::runtime::UiNavigation;
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::features::block_panels::BlockPanelSystems;
use crate::game::ui::types::{CarriedItem, UiActionLabel, UiPanelBinding};
use crate::game::world::direction::Facing;
use crate::game::world::grid::{GeneratorMode, GeneratorSettings, WorldBlocks};
use crate::shared::i18n::I18n;

const MATERIAL_SLOT: u8 = 0;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneratorAction {
    ToggleMode,
    PeriodDown,
    PeriodUp,
    OffsetDown,
    OffsetUp,
    AcceptorPrev,
    AcceptorNext,
    ToggleMaterial,
    SetMaterial(MaterialBlockId),
    SetFacing(Facing),
}

#[derive(Component, Clone, Copy)]
struct GeneratorModeText;

#[derive(Component, Clone, Copy)]
struct GeneratorPeriodText;

#[derive(Component, Clone, Copy)]
struct GeneratorOffsetText;

#[derive(Component, Clone, Copy)]
struct GeneratorAcceptorText;

#[derive(Component, Clone, Copy)]
struct GeneratorPeriodRow;

#[derive(Component, Clone, Copy)]
struct GeneratorOffsetRow;

#[derive(Component, Clone, Copy)]
struct GeneratorAcceptorRow;

#[derive(Component, Clone, Copy)]
struct GeneratorFacingRow;

#[derive(Component, Clone, Copy)]
struct GeneratorMaterialSlot;

#[derive(Component, Clone, Copy)]
struct GeneratorMaterialList;

#[derive(Component, Clone, Copy)]
struct GeneratorMaterialOption(MaterialBlockId);

impl UiActionLabel for GeneratorAction {
    fn label_key(self) -> &'static str {
        match self {
            Self::ToggleMode => "button.generator_mode",
            Self::PeriodDown | Self::OffsetDown | Self::AcceptorPrev => "button.period_down",
            Self::PeriodUp | Self::OffsetUp | Self::AcceptorNext => "button.period_up",
            Self::ToggleMaterial | Self::SetMaterial(_) | Self::SetFacing(_) => {
                "button.material_next"
            }
        }
    }
}

impl BlockUi for GeneratorBlock {
    fn ui_panel(&self) -> Option<UiPanelId> {
        Some(UiPanelId::Generator)
    }
}

pub fn spawn_panel(root: &mut ChildSpawnerCommands) {
    spawn_ui_panel(
        root,
        PanelOptions::new(430.0, "generator.title").closable(),
        UiPanelBinding(UiPanelId::Generator),
        |panel| {
            spawn_row(panel, "panel.mode", |row| {
                spawn_labeled_panel_button(row, GeneratorAction::ToggleMode);
                row.spawn((text("", 18.0, Color::WHITE), GeneratorModeText));
            });
            spawn_tagged_row(panel, "panel.period", GeneratorPeriodRow, |row| {
                spawn_labeled_panel_button(row, GeneratorAction::PeriodDown);
                row.spawn((text("", 18.0, Color::WHITE), GeneratorPeriodText));
                spawn_labeled_panel_button(row, GeneratorAction::PeriodUp);
            });
            spawn_tagged_row(panel, "panel.offset", GeneratorOffsetRow, |row| {
                spawn_labeled_panel_button(row, GeneratorAction::OffsetDown);
                row.spawn((text("", 18.0, Color::WHITE), GeneratorOffsetText));
                spawn_labeled_panel_button(row, GeneratorAction::OffsetUp);
            });
            spawn_tagged_row(panel, "panel.acceptor", GeneratorAcceptorRow, |row| {
                spawn_labeled_panel_button(row, GeneratorAction::AcceptorPrev);
                row.spawn((text("", 18.0, Color::WHITE), GeneratorAcceptorText));
                spawn_labeled_panel_button(row, GeneratorAction::AcceptorNext);
            });
            spawn_row(panel, "panel.material", |row| {
                spawn_material_icon_toggle(
                    row,
                    GeneratorMaterialSlot,
                    GeneratorAction::ToggleMaterial,
                );
            });
            spawn_facing_radio_row(panel, GeneratorFacingRow, GeneratorAction::SetFacing);
        },
    );
}

pub fn spawn_overlays(root: &mut ChildSpawnerCommands) {
    spawn_material_icon_list(
        root,
        GeneratorMaterialList,
        material_catalog()
            .iter()
            .map(|(id, _)| (id, GeneratorAction::SetMaterial(id))),
        GeneratorMaterialOption,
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
        panel: UiPanelId::Generator,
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
            height: Val::Px(default_button_size(40.0)),
            display: Display::Flex,
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            ..default()
        }))
        .with_children(|row| {
            row.spawn((
                localized_text(label_key, 16.0, Color::srgb(0.86, 0.88, 0.86)),
                Node {
                    width: Val::Px(110.0),
                    ..default()
                },
            ));
            controls(row);
        });
}

fn spawn_tagged_row<T: Component>(
    panel: &mut ChildSpawnerCommands,
    label_key: &'static str,
    tag: T,
    controls: impl FnOnce(&mut ChildSpawnerCommands),
) {
    panel
        .spawn((
            transparent_node(Node {
                width: Val::Percent(100.0),
                height: Val::Px(default_button_size(40.0)),
                display: Display::Flex,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                ..default()
            }),
            tag,
        ))
        .with_children(|row| {
            row.spawn((
                localized_text(label_key, 16.0, Color::srgb(0.86, 0.88, 0.86)),
                Node {
                    width: Val::Px(110.0),
                    ..default()
                },
            ));
            controls(row);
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
    actions: Query<&GeneratorAction>,
) {
    if ui_navigation.modal().is_some() || !primary_click(&mut click) {
        return;
    }
    if ui_navigation.active_panel() != Some(UiPanelId::Generator) {
        return;
    }
    let Ok(action) = actions.get(click.entity).copied() else {
        return;
    };
    click.propagate(false);
    let Some(pos) = ui_navigation.active_block_pos() else {
        return;
    };
    dispatch_action(
        action,
        pos,
        &mut world,
        &mut solution_state,
        &mut open_dropdown,
        &mut carried,
        &mut edit_history,
    );
}

fn dispatch_action(
    action: GeneratorAction,
    pos: IVec3,
    world: &mut EditableWorldParams,
    solution_state: &mut SolutionState,
    open_dropdown: &mut OpenBlockPanelDropdown,
    carried: &mut CarriedItem,
    edit_history: &mut EditHistory,
) {
    let mut settings = world.world.generator_settings(pos);
    let acceptor_anchors: Vec<IVec3> = world
        .world
        .stored_acceptor_structures()
        .iter()
        .filter_map(|structure| structure.positions.first().copied())
        .collect();

    let changed = match action {
        GeneratorAction::ToggleMode => {
            settings.mode = match settings.mode {
                GeneratorMode::Period { .. } => GeneratorMode::Link {
                    anchor: acceptor_anchors.first().copied(),
                },
                GeneratorMode::Link { .. } => GeneratorMode::Period {
                    period: crate::game::blocks::DEFAULT_GENERATOR_PERIOD,
                    offset: 0,
                },
            };
            true
        }
        GeneratorAction::PeriodDown => {
            if let GeneratorMode::Period { period, offset } = &mut settings.mode {
                *period = period.saturating_sub(1).max(1);
                *offset %= *period;
            }
            true
        }
        GeneratorAction::PeriodUp => {
            if let GeneratorMode::Period { period, offset } = &mut settings.mode {
                *period = (*period + 1).min(120);
                *offset %= *period;
            }
            true
        }
        GeneratorAction::OffsetDown => {
            if let GeneratorMode::Period { period, offset } = &mut settings.mode {
                let period = (*period).max(1);
                *offset = offset.saturating_sub(1) % period;
            }
            true
        }
        GeneratorAction::OffsetUp => {
            if let GeneratorMode::Period { period, offset } = &mut settings.mode {
                let period = (*period).max(1);
                *offset = (*offset + 1) % period;
            }
            true
        }
        GeneratorAction::AcceptorPrev => {
            if let GeneratorMode::Link { anchor } = &mut settings.mode {
                *anchor = cycle_anchor(*anchor, &acceptor_anchors, false);
            }
            true
        }
        GeneratorAction::AcceptorNext => {
            if let GeneratorMode::Link { anchor } = &mut settings.mode {
                *anchor = cycle_anchor(*anchor, &acceptor_anchors, true);
            }
            true
        }
        GeneratorAction::ToggleMaterial => {
            if let Some(material) =
                click_material_slot(UiPanelId::Generator, MATERIAL_SLOT, carried, open_dropdown)
            {
                settings.material = material;
                true
            } else {
                return;
            }
        }
        GeneratorAction::SetMaterial(material) => {
            settings.material = material;
            open_dropdown.close();
            true
        }
        GeneratorAction::SetFacing(facing) => {
            settings.facing = facing;
            true
        }
    };

    if changed {
        apply_block_settings_edit(edit_history, world, pos, |blocks| {
            blocks.set_generator_settings(pos, settings);
        });
        solution_state.dirty = true;
    }
}

fn cycle_anchor(current: Option<IVec3>, anchors: &[IVec3], forward: bool) -> Option<IVec3> {
    if anchors.is_empty() {
        return None;
    }
    let Some(current) = current else {
        return Some(anchors[0]);
    };
    let Some(index) = anchors.iter().position(|pos| *pos == current) else {
        return Some(anchors[0]);
    };
    if forward {
        Some(anchors[(index + 1) % anchors.len()])
    } else {
        Some(anchors[(index + anchors.len() - 1) % anchors.len()])
    }
}

fn update_panel(
    ui_context: UiContext,
    ui_navigation: Res<UiNavigation>,
    world: Res<WorldBlocks>,
    locale: Res<I18n>,
    mut mode_text: Query<&mut Text, With<GeneratorModeText>>,
    mut period_text: Query<&mut Text, (With<GeneratorPeriodText>, Without<GeneratorModeText>)>,
    mut offset_text: Query<
        &mut Text,
        (
            With<GeneratorOffsetText>,
            Without<GeneratorModeText>,
            Without<GeneratorPeriodText>,
        ),
    >,
    mut acceptor_text: Query<
        &mut Text,
        (
            With<GeneratorAcceptorText>,
            Without<GeneratorModeText>,
            Without<GeneratorPeriodText>,
            Without<GeneratorOffsetText>,
        ),
    >,
    mut period_rows: Query<&mut Node, With<GeneratorPeriodRow>>,
    mut offset_rows: Query<&mut Node, (With<GeneratorOffsetRow>, Without<GeneratorPeriodRow>)>,
    mut acceptor_rows: Query<
        &mut Node,
        (
            With<GeneratorAcceptorRow>,
            Without<GeneratorPeriodRow>,
            Without<GeneratorOffsetRow>,
        ),
    >,
    mut facing_rows: Query<
        &mut Node,
        (
            With<GeneratorFacingRow>,
            Without<GeneratorPeriodRow>,
            Without<GeneratorOffsetRow>,
            Without<GeneratorAcceptorRow>,
        ),
    >,
    mut facing_buttons: Query<
        (&GeneratorAction, &mut BackgroundColor, &mut BorderColor),
        With<Button>,
    >,
    added_panel: Query<
        (),
        Or<(
            Added<GeneratorModeText>,
            Added<GeneratorPeriodText>,
            Added<GeneratorOffsetText>,
            Added<GeneratorAcceptorText>,
        )>,
    >,
    mut last_settings: Local<Option<(IVec3, GeneratorSettings)>>,
) {
    let _ui_scope = ui_context.enter();
    let Some(pos) = ui_navigation.active_block_pos() else {
        return;
    };
    if ui_navigation.active_panel() != Some(UiPanelId::Generator) {
        return;
    }
    let settings = world.generator_settings(pos);
    if *last_settings == Some((pos, settings))
        && !world.is_changed()
        && !locale.is_changed()
        && added_panel.is_empty()
    {
        return;
    }
    *last_settings = Some((pos, settings));
    let is_period = matches!(settings.mode, GeneratorMode::Period { .. });
    let show_facing = BlockKind::Material(settings.material).is_directional();
    for mut node in &mut period_rows {
        let display = if is_period {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for mut node in &mut offset_rows {
        let display = if is_period {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for mut node in &mut acceptor_rows {
        let display = if is_period {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
    }
    for mut node in &mut facing_rows {
        let display = if show_facing {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    if show_facing {
        sync_facing_radio_buttons(
            &mut facing_buttons,
            settings.facing,
            |action| match action {
                GeneratorAction::SetFacing(facing) => Some(*facing),
                _ => None,
            },
        );
    }

    match settings.mode {
        GeneratorMode::Period { period, offset } => {
            for mut text in &mut mode_text {
                let next = i18n.t("generator.mode_period");
                if text.0 != next {
                    text.0 = next;
                }
            }
            for mut text in &mut period_text {
                let next = period.to_string();
                if text.0 != next {
                    text.0 = next;
                }
            }
            for mut text in &mut offset_text {
                let next = offset.to_string();
                if text.0 != next {
                    text.0 = next;
                }
            }
        }
        GeneratorMode::Link { anchor } => {
            for mut text in &mut mode_text {
                let next = i18n.t("generator.mode_link");
                if text.0 != next {
                    text.0 = next;
                }
            }
            for mut text in &mut acceptor_text {
                let next = match anchor.and_then(|pos| world.acceptor_id_at(pos)) {
                    None => "-".to_string(),
                    Some(id) => format!("#{}", id.0),
                };
                if text.0 != next {
                    text.0 = next;
                }
            }
        }
    }
}

fn update_dropdowns(
    mut deps: BlockPanelDropdownDeps,
    mut material_slots: Query<(Entity, &GeneratorMaterialSlot, &Children)>,
    mut material_options: Query<(&GeneratorMaterialOption, &Children)>,
    mut material_icons: Query<&mut ImageNode>,
    mut lists: Query<(
        &GeneratorMaterialList,
        &mut Node,
        &mut Visibility,
        &ComputedNode,
    )>,
    triggers: Query<(&GeneratorAction, &ComputedNode, &UiGlobalTransform), With<Button>>,
    added_options: Query<(), Added<GeneratorMaterialOption>>,
    added_slots: Query<(), Added<GeneratorMaterialSlot>>,
    mut last_slot: Local<Option<(IVec3, MaterialBlockId)>>,
) {
    let _ui_scope = deps.ui_context.enter();
    let panel = UiPanelId::Generator;
    let panel_active = deps.ui_navigation.active_panel() == Some(panel);
    let open = panel_active && deps.open_dropdown.is_open(panel, MATERIAL_SLOT);

    let window = deps.windows.single().ok();
    let viewport = window
        .map(|window| Vec2::new(window.width(), window.height()) / deps.ui_scale.0.max(0.01))
        .unwrap_or(Vec2::ZERO);
    for (_, mut style, mut visibility, list_node) in &mut lists {
        let trigger = triggers.iter().find_map(|(action, node, transform)| {
            (*action == GeneratorAction::ToggleMaterial && !node.is_empty())
                .then_some((node, transform))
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

    let Some(icons) = deps.block_icons.as_ref() else {
        return;
    };
    let block_icons = icons.as_ref();
    if icons.is_changed() || !added_options.is_empty() {
        for (option, children) in &mut material_options {
            update_material_icon(children, Some(option.0), block_icons, &mut material_icons);
        }
    }
    let slot = deps
        .ui_navigation
        .active_block_pos()
        .map(|pos| (pos, deps.world.generator_settings(pos).material));
    if slot == *last_slot && added_slots.is_empty() && !icons.is_changed() {
        return;
    }
    *last_slot = slot;
    let material = slot.map(|(_, material)| material);
    for (entity, _, children) in &mut material_slots {
        update_material_icon(children, material, block_icons, &mut material_icons);
        set_hover_tooltip(
            &mut deps.commands,
            entity,
            material.map(hover_tooltip_material),
        );
    }
}
