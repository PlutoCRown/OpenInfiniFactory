use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use oif_sim::session::SessionEpoch;

use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::session;
use crate::game::simulation::structure_state::StructureState;
use crate::game::state::{SimulationState, SolutionState, WorldEntryMode};
use crate::game::ui::components::{
    DisabledButton, STATUS_TEXT, auto_width_button, flex_row_auto, panel_bundle_auto,
    panel_content, panel_title_bar, panel_title_label, text,
};
use crate::game::ui::core::UiModal;
use crate::game::ui::core::host::PlayingUiRootEntity;
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::{InventoryItems, UiNavigation};
use crate::shared::i18n::I18n;
use crate::shared::levels::{LEVELS, REQUIRED_PRODUCTS, order};
use crate::shared::save::{SaveKind, SaveSlot, SaveState, latest_solution, save_solution};

/// 保留通关时对应的槽位与模拟身份，供弹窗保存和跳关使用。
#[derive(Component)]
pub(super) struct CompletionDialog {
    slot: SaveSlot,
    epoch: SessionEpoch,
    count: u32,
    next: Option<&'static str>,
    saved: bool,
    /// 等待落盘的快照和玩家当时选择的操作。
    pending_save: Option<(crate::shared::persistent_storage::SaveCheckpoint, Choice)>,
    save_failed: bool,
}

/// 通关页及离开确认页的按钮意图。
#[derive(Copy, Clone, PartialEq, Debug)]
enum Choice {
    Close,
    Save,
    Next,
    Cancel,
    SaveAndNext,
}

impl Choice {
    /// 取得按钮所属页面，过滤翻页前已排队的点击。
    fn page(self) -> UiModal {
        match self {
            Self::Cancel | Self::SaveAndNext => UiModal::ConfirmNextLevel,
            _ => UiModal::LevelComplete,
        }
    }
}

/// 把点击绑定到所属弹窗，防止旧页面操作新的方案。
#[derive(Component)]
pub(super) struct CompletionButton {
    dialog: Entity,
    choice: Choice,
}

/// 达标时只暂停模拟并打开弹窗，由玩家决定何时保存。
pub(super) fn check_level_completion(
    mut simulation: ResMut<SimulationState>,
    structures: Res<StructureState>,
    mut solution: ResMut<SolutionState>,
    saves: Res<SaveState>,
    mut navigation: ResMut<UiNavigation>,
    root: Option<Res<PlayingUiRootEntity>>,
    mut commands: Commands,
) {
    if simulation.turn == 0
        || solution.entry != WorldEntryMode::PlaySolution
        || !navigation.active_play()
        || solution
            .completed_run
            .as_ref()
            .is_some_and(|epoch| epoch.matches(simulation.epoch()))
    {
        return;
    }
    let Some(slot) = saves
        .current
        .as_ref()
        .filter(|slot| slot.kind() == SaveKind::Solution)
    else {
        return;
    };
    let Some(index) = order(&slot.puzzle) else {
        return;
    };
    let count = structures
        .acceptor_structures()
        .iter()
        .fold(0u32, |n, a| n.saturating_add(a.count));
    if count < REQUIRED_PRODUCTS || simulation.start_snapshot.is_none() {
        return;
    }
    let Some(root) = root else { return };
    solution.completed_run = Some(simulation.epoch().clone());
    simulation.pause();
    navigation.open_modal(UiModal::LevelComplete);
    commands
        .spawn((
            ChildOf(root.0),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(20_000),
            BackgroundColor(Color::NONE),
        ))
        .with_child((
            panel_bundle_auto(),
            CompletionDialog {
                slot: slot.clone(),
                epoch: simulation.epoch().clone(),
                count,
                next: LEVELS.get(index + 1).map(|level| level.id),
                saved: false,
                pending_save: None,
                save_failed: false,
            },
        ));
}

/// 更新同一个弹窗的内容与按钮，离开会话后销毁其遮罩。
pub(super) fn sync_dialog(
    mut navigation: ResMut<UiNavigation>,
    simulation: Res<SimulationState>,
    saves: Res<SaveState>,
    ui_context: crate::game::ui::access::UiContext,
    language: Res<I18n>,
    mut dialogs: Query<(Entity, &ChildOf, &mut CompletionDialog)>,
    mut commands: Commands,
) {
    for (entity, parent, mut dialog) in &mut dialogs {
        let page = navigation.modal();
        if !matches!(
            page,
            Some(UiModal::LevelComplete | UiModal::ConfirmNextLevel)
        ) {
            commands.entity(parent.parent()).despawn();
            continue;
        }
        if !dialog.epoch.matches(simulation.epoch()) || saves.current.as_ref() != Some(&dialog.slot)
        {
            navigation.close_modal();
            commands.entity(parent.parent()).despawn();
            continue;
        }
        if let Some((checkpoint, choice)) = dialog.pending_save {
            use crate::shared::persistent_storage::WriteStatus;
            match checkpoint.status() {
                WriteStatus::Pending => {}
                WriteStatus::Committed => {
                    dialog.pending_save = None;
                    dialog.saved = true;
                    if choice == Choice::SaveAndNext
                        && page == Some(UiModal::ConfirmNextLevel)
                        && let Some(next) = dialog.next
                    {
                        open_next_level(next, &mut commands, &mut navigation);
                        continue;
                    }
                }
                WriteStatus::Failed => {
                    dialog.pending_save = None;
                    dialog.save_failed = true;
                }
            }
        }
        if !dialog.is_changed() && !navigation.is_changed() && !language.is_changed() {
            continue;
        }
        let confirming = page == Some(UiModal::ConfirmNextLevel);
        let (title, choices): (_, &[Choice]) = if confirming {
            ("level.leave_title", &[Choice::Cancel, Choice::SaveAndNext])
        } else {
            (
                "level.completed",
                &[Choice::Close, Choice::Save, Choice::Next],
            )
        };
        let message = if dialog.save_failed {
            language.t("level.completion_save_failed").to_owned()
        } else if confirming {
            language.t("level.leave_message").to_owned()
        } else {
            language.fmt(
                "level.completed_message",
                &[("count", &dialog.count.to_string())],
            )
        };
        let _scope = ui_context.enter();
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|panel| {
                panel
                    .spawn(panel_title_bar())
                    .with_child(panel_title_label(language.t(title)));
                panel.spawn(panel_content()).with_children(|content| {
                    content.spawn((
                        text(message, 15.0, STATUS_TEXT),
                        Node {
                            max_width: Val::Px(520.0),
                            ..default()
                        },
                        TextLayout::justify(Justify::Center),
                    ));
                    content
                        .spawn(flex_row_auto(34.0, 8.0))
                        .with_children(|row| {
                            for &choice in choices {
                                let (label, disabled) = match choice {
                                    Choice::Close => ("button.close", false),
                                    Choice::Save if dialog.saved => ("level.saved", true),
                                    Choice::Save => ("button.save_solution", false),
                                    Choice::Next => ("level.next", dialog.next.is_none()),
                                    Choice::Cancel => ("button.cancel", false),
                                    Choice::SaveAndNext => ("level.save_and_next", false),
                                };
                                let mut button = row.spawn((
                                    auto_width_button(34.0),
                                    CompletionButton {
                                        dialog: entity,
                                        choice,
                                    },
                                ));
                                if disabled || dialog.pending_save.is_some() {
                                    button.insert(DisabledButton);
                                }
                                button.with_child((
                                    text(language.t(label), 15.0, Color::WHITE),
                                    TextLayout::no_wrap(),
                                ));
                            }
                        });
                });
            });
    }
}

/// 仅在玩家点保存时写入成功布局，保存成功后才允许转入下一关。
pub(super) fn handle_completion_choice(
    mut click: On<PointerClick>,
    buttons: Query<&CompletionButton, Without<DisabledButton>>,
    mut dialogs: Query<&mut CompletionDialog>,
    mut navigation: ResMut<UiNavigation>,
    simulation: Res<SimulationState>,
    mut saves: ResMut<SaveState>,
    mut solution: ResMut<SolutionState>,
    inventory: Res<InventoryItems>,
    player: Query<(&FlyCamera, &Transform)>,
    mut commands: Commands,
) {
    let Ok(button) = buttons.get(click.entity) else {
        return;
    };
    if !primary_click(&mut click) {
        return;
    }
    click.propagate(false);
    let Ok(mut dialog) = dialogs.get_mut(button.dialog) else {
        return;
    };
    if navigation.modal() != Some(button.choice.page())
        || !dialog.epoch.matches(simulation.epoch())
        || saves.current.as_ref() != Some(&dialog.slot)
    {
        return;
    }
    if dialog.pending_save.is_some() {
        return;
    }
    match button.choice {
        Choice::Close => {
            navigation.close_modal();
            return;
        }
        Choice::Cancel => {
            dialog.save_failed = false;
            navigation.open_modal(UiModal::LevelComplete);
            return;
        }
        Choice::Next | Choice::SaveAndNext if dialog.next.is_none() => return,
        Choice::Next if !dialog.saved => {
            dialog.save_failed = false;
            navigation.open_modal(UiModal::ConfirmNextLevel);
            return;
        }
        Choice::Save if dialog.saved => return,
        _ => {}
    }
    if !dialog.saved {
        let Some(layout) = simulation.start_snapshot.as_ref() else {
            return;
        };
        let player = player
            .single()
            .ok()
            .map(|(camera, transform)| capture_player_save(camera, transform));
        if !save_solution(
            layout,
            &dialog.slot,
            &inventory.to_saved_hotbar(),
            player,
            true,
        ) {
            dialog.save_failed = true;
            return;
        }
        dialog.save_failed = false;
        solution.save_queued();
        dialog.pending_save = Some((solution.save_checkpoint, button.choice));
        saves.refresh();
        return;
    }
    if button.choice == Choice::Save {
        return;
    }
    if let Some(next) = dialog.next {
        open_next_level(next, &mut commands, &mut navigation);
    }
}

/// 存档确认后载入下一关已有方案，或为它创建新方案。
fn open_next_level(next: &'static str, commands: &mut Commands, navigation: &mut UiNavigation) {
    if let Some(slot) = latest_solution(next) {
        session::load_world(commands, slot, WorldEntryMode::PlaySolution);
    } else {
        commands.queue(move |world: &mut World| {
            session::create_new_solution_in_world(world, next.into())
        });
    }
    navigation.close_modal();
}

/// 无窗口测试覆盖真实交付和玩家对保存、关闭与跳关的选择。
#[cfg(test)]
mod tests;
