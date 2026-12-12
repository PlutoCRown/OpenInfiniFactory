use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use oif_sim::session::SessionEpoch;

use crate::game::player::controller::{FlyCamera, capture_player_save};
use crate::game::session;
use crate::game::simulation::structure_state::StructureState;
use crate::game::state::{SimulationState, SolutionState, WorldEntryMode};
use crate::game::ui::components::{DisabledButton, ModalDialog, panel_bundle_auto, root_node};
use crate::game::ui::core::UiModal;
use crate::game::ui::core::host::PlayingUiRootEntity;
use crate::game::ui::core::modal::{modal_click, show_message};
use crate::game::ui::{InventoryItems, UiNavigation};
use crate::shared::i18n::I18n;
use crate::shared::levels::{LEVELS, REQUIRED_PRODUCTS, order};
use crate::shared::persistent_storage::{SaveCheckpoint, WriteStatus};
use crate::shared::save::{SaveKind, SaveSlot, SaveState, latest_solution, save_solution};
use Choice::*;
use Progress::*;

/// 保留通关时对应的槽位与模拟身份，供弹窗保存和跳关使用。
#[derive(Component)]
pub(super) struct CompletionDialog {
    slot: SaveSlot,
    epoch: SessionEpoch,
    count: u32,
    next: Option<&'static str>,
    progress: Progress,
}

/// 同一份方案只能处于一种保存状态，等待期间保留后续操作。
#[derive(Clone, Copy, PartialEq)]
enum Progress {
    Unsaved,
    Writing(SaveCheckpoint, Choice),
    Saved,
    Failed,
}

impl CompletionDialog {
    /// 只允许打开弹窗时的方案和模拟轮次继续处理通关操作。
    fn current(&self, simulation: &SimulationState, saves: &SaveState) -> bool {
        self.epoch.matches(simulation.epoch()) && saves.current.as_ref() == Some(&self.slot)
    }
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

/// 把点击绑定到所属弹窗，防止旧页面操作新的方案。
#[derive(Component)]
pub(super) struct CompletionButton {
    dialog: Entity,
    page: UiModal,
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
    if !saves
        .entries
        .iter()
        .any(|entry| entry.slot == *slot && entry.completed)
    {
        solution.dirty = true;
    }
    simulation.pause();
    navigation.open_modal(UiModal::LevelComplete);
    commands
        .spawn((ChildOf(root.0), root_node(), GlobalZIndex(20_000)))
        .with_child((
            panel_bundle_auto(),
            CompletionDialog {
                slot: slot.clone(),
                epoch: simulation.epoch().clone(),
                count,
                next: LEVELS.get(index + 1).map(|level| level.id),
                progress: Unsaved,
            },
        ));
}

/// 更新同一个弹窗的内容与按钮，离开会话后销毁其遮罩。
pub(super) fn sync_dialog(
    mut navigation: ResMut<UiNavigation>,
    simulation: Res<SimulationState>,
    saves: Res<SaveState>,
    language: Res<I18n>,
    mut dialogs: Query<(Entity, &ChildOf, &mut CompletionDialog)>,
    mut commands: Commands,
) {
    for (entity, parent, mut dialog) in &mut dialogs {
        let Some(page @ (UiModal::LevelComplete | UiModal::ConfirmNextLevel)) = navigation.modal()
        else {
            commands.entity(parent.parent()).despawn();
            continue;
        };
        if !dialog.current(&simulation, &saves) {
            navigation.close_modal();
            commands.entity(parent.parent()).despawn();
            continue;
        }
        let confirming = page == UiModal::ConfirmNextLevel;
        if let Writing(checkpoint, choice) = dialog.progress {
            match checkpoint.status() {
                WriteStatus::Pending => {}
                WriteStatus::Failed => dialog.progress = Failed,
                WriteStatus::Committed => {
                    dialog.progress = Saved;
                    if confirming
                        && choice == SaveAndNext
                        && let Some(next) = dialog.next
                    {
                        open_next_level(next, &mut commands, &mut navigation);
                        continue;
                    }
                }
            }
        }
        if !dialog.is_changed() && !navigation.is_changed() && !language.is_changed() {
            continue;
        }
        let saved = dialog.progress == Saved;
        let save_label = if saved {
            "level.saved"
        } else {
            "button.save_solution"
        };
        let (title, choices): (_, &[(Choice, &'static str, bool)]) = if confirming {
            (
                "level.leave_title",
                &[
                    (Cancel, "button.cancel", false),
                    (SaveAndNext, "level.save_and_next", false),
                ],
            )
        } else {
            (
                "level.completed",
                &[
                    (Close, "button.close", false),
                    (Save, save_label, saved),
                    (Next, "level.next", dialog.next.is_none()),
                ],
            )
        };
        let message = if dialog.progress == Failed {
            language.t("level.completion_save_failed").to_owned()
        } else if confirming {
            language.t("level.leave_message").to_owned()
        } else {
            language.fmt(
                "level.completed_message",
                &[("count", &dialog.count.to_string())],
            )
        };
        show_message(
            &mut commands,
            entity,
            ModalDialog {
                title: language.t(title),
                align_end: false,
            },
            message,
            |_| {},
            choices.iter().map(|&(choice, label, disabled)| {
                (
                    CompletionButton {
                        dialog: entity,
                        page,
                        choice,
                    },
                    language.t(label).to_owned(),
                    disabled || matches!(dialog.progress, Writing(..)),
                )
            }),
        );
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
    let Some(button) = modal_click(&mut click, &buttons) else {
        return;
    };
    let Ok(mut dialog) = dialogs.get_mut(button.dialog) else {
        return;
    };
    if navigation.modal() != Some(button.page)
        || !dialog.current(&simulation, &saves)
        || matches!(dialog.progress, Writing(..))
    {
        return;
    }
    match button.choice {
        Close => navigation.close_modal(),
        Cancel => {
            if dialog.progress == Failed {
                dialog.progress = Unsaved;
            }
            navigation.open_modal(UiModal::LevelComplete);
        }
        Next | SaveAndNext if dialog.next.is_none() => {}
        Next | SaveAndNext if dialog.progress == Saved => {
            if let Some(next) = dialog.next {
                open_next_level(next, &mut commands, &mut navigation);
            }
        }
        Next => {
            dialog.progress = Unsaved;
            navigation.open_modal(UiModal::ConfirmNextLevel);
        }
        Save if dialog.progress == Saved => {}
        Save | SaveAndNext => {
            let Some(layout) = simulation.start_snapshot.as_ref() else {
                return;
            };
            let player = player
                .single()
                .ok()
                .map(|(camera, transform)| capture_player_save(camera, transform));
            if save_solution(layout, &dialog.slot, &inventory.hotbar, player, true) {
                solution.save_queued(inventory.hotbar);
                dialog.progress = Writing(solution.save_checkpoint, button.choice);
                saves.refresh();
            } else {
                dialog.progress = Failed;
            }
        }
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
