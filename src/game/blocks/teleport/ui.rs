use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::TeleportBlock;
use super::prompt::open_teleport_rename_prompt;

use crate::game::block_editing::BlockPanelDropdownDeps;
use crate::game::block_editing::OpenBlockPanelDropdown;
use crate::game::block_editing::widgets::{
    spawn_property_row, spawn_text_dropdown_toggle, sync_dropdown_overlay,
};
use crate::game::block_editing::world_refresh::apply_teleport_pair_edit;
use crate::game::blocks::panels::BlockPanelHooks;
use crate::game::blocks::traits::BlockUi;
use crate::game::edit_history::EditHistory;
use crate::game::session::EditableWorldParams;
use crate::game::state::{SolutionState, UiPanelId};
use crate::game::ui::access::ui_icons;
use crate::game::ui::components::{
    BUTTON_BG, PanelOptions, button_border, default_button_size, default_font_size, menu_button,
    raised_border, spawn_panel as spawn_ui_panel, spawn_ui_icon, styled_button, text,
};
use crate::game::ui::core::DropdownSurface;
use crate::game::ui::core::runtime::UiNavigation;
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::features::block_panels::BlockPanelSystems;
use crate::game::ui::types::{UiActionLabel, UiPanelBinding};
use crate::game::world::grid::WorldBlocks;

const PAIR_SLOT: u8 = 0;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeleportAction {
    StartRename,
    TogglePair,
    SetPair(Option<IVec3>),
}

#[derive(Component, Clone, Copy)]
struct TeleportNameText;

#[derive(Component, Clone, Copy)]
struct TeleportPairLabel;

#[derive(Component, Clone, Copy)]
struct TeleportPairList;

impl UiActionLabel for TeleportAction {
    fn label_key(self) -> &'static str {
        match self {
            Self::StartRename => "button.teleport_rename",
            Self::TogglePair | Self::SetPair(_) => "button.teleport_pair",
        }
    }
}

impl BlockUi for TeleportBlock {
    fn ui_panel(&self) -> Option<UiPanelId> {
        Some(UiPanelId::Teleport)
    }
}

pub fn spawn_panel(root: &mut ChildSpawnerCommands) {
    spawn_ui_panel(
        root,
        PanelOptions::new(Val::Auto, "teleport.title").closable(),
        UiPanelBinding(UiPanelId::Teleport),
        |panel| {
            spawn_property_row(panel, "panel.name", (), |row| {
                row.spawn((
                    Node {
                        min_width: Val::Px(160.0),
                        column_gap: Val::Px(8.0),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    },
                    crate::game::ui::core::text_input::NameField::Teleport,
                    TeleportAction::StartRename,
                    Pickable::default(),
                ))
                .with_children(|field| {
                    field.spawn((
                        Pickable::IGNORE,
                        text("", 18.0, crate::game::ui::components::CONTROL_TEXT),
                        TeleportNameText,
                    ));
                    spawn_rename_icon_button(field);
                });
            });
            spawn_property_row(panel, "panel.pair", (), |row| {
                spawn_text_dropdown_toggle(row, TeleportAction::TogglePair, TeleportPairLabel);
            });
        },
    );
}

pub fn spawn_overlays(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            width: Val::Px(230.0),
            display: Display::None,
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            padding: UiRect::all(Val::Px(8.0)),
            border: UiRect::ZERO,
            ..default()
        },
        crate::game::ui::components::CutSurface::Panel,
        crate::game::ui::components::FaceColor(Color::srgb_u8(250, 250, 246)),
        BorderColor::all(Color::srgb_u8(100, 113, 112)),
        Visibility::Hidden,
        GlobalZIndex(20_000),
        TeleportPairList,
        DropdownSurface,
    ));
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
        panel: UiPanelId::Teleport,
        spawn_panel: spawn_panel,
        spawn_overlays: spawn_overlays,
        register: register,
    }
}

/// 名字后的编辑图标按钮
fn spawn_rename_icon_button(parent: &mut ChildSpawnerCommands) {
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
            TeleportAction::StartRename,
        ))
        .with_children(|button| {
            spawn_ui_icon(button, edit, 16.0);
        });
}

fn on_click(
    mut click: On<PointerClick>,
    ui_navigation: Res<UiNavigation>,
    mut open_dropdown: ResMut<OpenBlockPanelDropdown>,
    mut solution_state: ResMut<SolutionState>,
    mut edit_history: ResMut<EditHistory>,
    mut world: EditableWorldParams,
    actions: Query<&TeleportAction>,
) {
    if ui_navigation.modal().is_some() || !primary_click(&mut click) {
        return;
    }
    if ui_navigation.active_panel() != Some(UiPanelId::Teleport) {
        return;
    }
    let Ok(action) = actions.get(click.entity).copied() else {
        return;
    };
    click.propagate(false);
    let Some(pos) = ui_navigation.active_block_pos() else {
        return;
    };
    match action {
        TeleportAction::StartRename => {
            let name = world.world.teleport_settings(pos).name;
            open_teleport_rename_prompt(&mut world.commands, pos, name);
        }
        TeleportAction::TogglePair => open_dropdown.toggle(UiPanelId::Teleport, PAIR_SLOT),
        TeleportAction::SetPair(partner) => {
            if apply_teleport_pair_edit(&mut edit_history, &mut world, pos, partner, None) {
                solution_state.dirty = true;
            }
            open_dropdown.close();
        }
    }
}

fn update_panel(
    ui_navigation: Res<UiNavigation>,
    world: Res<WorldBlocks>,
    mut name_text: Query<&mut Text, With<TeleportNameText>>,
) {
    if ui_navigation.active_panel() != Some(UiPanelId::Teleport) {
        return;
    }
    let Some(pos) = ui_navigation.active_block_pos() else {
        return;
    };
    let name = world.teleport_settings(pos).name;
    for mut text in &mut name_text {
        if text.0 != name {
            text.0 = name.clone();
        }
    }
}

#[derive(Component, Clone, Copy)]
struct TeleportPairOption;

fn update_dropdowns(
    mut deps: BlockPanelDropdownDeps,
    mut labels: Query<&mut Text, With<TeleportPairLabel>>,
    mut lists: Query<(
        Entity,
        &TeleportPairList,
        &mut Node,
        &mut Visibility,
        &ComputedNode,
        Option<&Children>,
    )>,
    pair_options: Query<Entity, With<TeleportPairOption>>,
    triggers: Query<(&TeleportAction, &ComputedNode, &UiGlobalTransform), With<Button>>,
    mut pair_cache: Local<Option<(Option<IVec3>, u64, bool)>>,
) {
    let locale = deps.ui_context.locale();
    let _ui_scope = deps.ui_context.enter();
    let panel = UiPanelId::Teleport;
    let panel_active = deps.ui_navigation.active_panel() == Some(panel);
    let active_pos = deps.ui_navigation.active_block_pos();
    let pair_open = panel_active && deps.open_dropdown.is_open(panel, PAIR_SLOT);

    if panel_active && let Some(pos) = active_pos {
        let label = deps
            .world
            .teleport_partner(pos)
            .map(|pair| deps.world.teleport_settings(pair).name)
            .unwrap_or_else(|| locale.t("teleport.none").to_owned());
        for mut text in &mut labels {
            if text.0 != label {
                text.0.clone_from(&label);
            }
        }
    }

    let cache_key = (active_pos, deps.world.topology_revision(), pair_open);
    let rebuild = *pair_cache != Some(cache_key);
    if rebuild {
        *pair_cache = Some(cache_key);
    }

    let window = deps.windows.single().ok();
    let viewport = window
        .map(|w| Vec2::new(w.width(), w.height()) / deps.ui_scale.0.max(0.01))
        .unwrap_or(Vec2::ZERO);

    for (entity, _, mut style, mut visibility, list_node, children) in &mut lists {
        let trigger = triggers.iter().find_map(|(action, node, transform)| {
            (*action == TeleportAction::TogglePair && !node.is_empty()).then_some((node, transform))
        });
        if rebuild && pair_open {
            style.display = Display::Flex;
            visibility.set_if_neq(Visibility::Hidden);
        } else {
            sync_dropdown_overlay(
                pair_open,
                &mut style,
                &mut visibility,
                list_node,
                trigger,
                viewport,
            );
        }
        if !pair_open {
            continue;
        }
        if rebuild {
            if let Some(children) = children {
                for child in children.iter() {
                    if pair_options.get(child).is_ok() {
                        deps.commands.entity(child).despawn();
                    }
                }
            }
            if let Some(pos) = active_pos {
                deps.commands.entity(entity).with_children(|parent| {
                    spawn_pair_option(parent, locale.t("teleport.none").to_owned(), None);
                    for candidate in pair_candidates(&deps.world, pos) {
                        spawn_pair_option(
                            parent,
                            deps.world.teleport_settings(candidate).name,
                            Some(candidate),
                        );
                    }
                });
            }
        }
    }
}

fn spawn_pair_option(parent: &mut ChildSpawnerCommands, label: String, pair: Option<IVec3>) {
    parent
        .spawn((
            menu_button(32.0),
            TeleportAction::SetPair(pair),
            TeleportPairOption,
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(label),
                TextFont {
                    font_size: default_font_size(13.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

fn pair_candidates(world: &WorldBlocks, pos: IVec3) -> Vec<IVec3> {
    let mut candidates: Vec<IVec3> = world
        .system_blocks()
        .iter()
        .filter_map(|(candidate_pos, candidate)| {
            if *candidate_pos == pos {
                return None;
            }
            candidate
                .kind
                .material_processor()
                .is_some_and(|processor| processor.is_teleport())
                .then_some(*candidate_pos)
        })
        .collect();
    candidates.sort_by_key(|candidate| world.teleport_settings(*candidate).name);
    candidates
}

/// 验证重新挂载的标签从传送口当前的配对信息初始化。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::blocks::{BlockData, BlockKind};
    use crate::game::world::direction::Facing;
    use crate::shared::i18n::{I18n, Language};

    /// 关闭期间跳过面板系统，重开同一传送口也必须填好名称。
    #[test]
    fn remounted_pair_label_shows_same_partner() {
        let mut world = WorldBlocks::default();
        for pos in [IVec3::ZERO, IVec3::X] {
            world.insert(pos, BlockData::new(BlockKind::Teleport, Facing::North));
        }
        let mut settings = world.teleport_settings(IVec3::ZERO);
        settings.pair = Some(IVec3::X);
        world.edit_teleport(IVec3::ZERO, settings);
        let name = world.teleport_settings(IVec3::X).name;
        let mut app = App::new();
        app.insert_resource(world)
            .insert_resource(I18n::new(Language::English))
            .init_resource::<UiNavigation>()
            .init_resource::<OpenBlockPanelDropdown>()
            .init_resource::<UiScale>()
            .add_systems(
                Update,
                update_dropdowns.run_if(|nav: Res<UiNavigation>| nav.active_panel().is_some()),
            );
        for _ in 0..2 {
            app.world_mut()
                .resource_mut::<UiNavigation>()
                .open_block(UiPanelId::Teleport, IVec3::ZERO);
            let label = app
                .world_mut()
                .spawn((TeleportPairLabel, Text::default()))
                .id();
            app.update();
            assert_eq!(app.world().get::<Text>(label).unwrap().0, name);
            app.world_mut().despawn(label);
            app.world_mut()
                .resource_mut::<UiNavigation>()
                .close_panel(UiPanelId::Teleport);
            app.update();
        }
    }
}
