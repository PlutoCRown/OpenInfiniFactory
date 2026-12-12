use super::SolutionPolicy;
use super::lifecycle::SessionBlockPacks;
use crate::game::world::animation::BlockAnimation;
use crate::sim_bridge::{SimulationPresentationState, reset_simulation_presentation};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

use crate::game::simulation::markers::refresh_static_generated_markers;
use crate::game::simulation::movement::PusherState;
use crate::game::simulation::pending::PendingTurnEffects;
use crate::game::simulation::signals::SignalNetworkCache;
use crate::game::simulation::structure_state::StructureState;
use crate::game::simulation::structures::MovementHistory;
use crate::game::state::{
    BuilderMode, GameMode, PendingPlayerSpawn, PlacementState, SimulationState, SolutionState,
    WorldEntryMode,
};
use crate::game::ui::core::UiNavigation;
use crate::game::ui::{CarriedItem, FreeInventoryTab, InventoryItems};
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::BlockEntityIndex;
use crate::game::world::rendering::{
    BlockEntity, SceneChunkMeshes, SceneEffect, WorldRenderAssets, despawn_world, rebuild_world,
};
use crate::game::world::rendering::{SceneRenderMut, refresh_animated_edit};
use crate::shared::save::{
    PlayerSave, SaveKind, SaveSlot, SaveState, has_solutions_for_puzzle,
    invalidate_solutions_for_puzzle, mark_save_played, next_named_save, reset_solution_world,
    save_free, save_puzzle, save_solution, solution_names_for_puzzle, top_level_world_names,
};

/// 供独立编辑系统借用的最小世界访问包。
#[derive(SystemParam)]
pub struct EditableWorldParams<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub world: ResMut<'w, WorldBlocks>,
    pub render_assets: Option<Res<'w, WorldRenderAssets>>,
    pub structure_state: ResMut<'w, StructureState>,
    pub movement_history: ResMut<'w, MovementHistory>,
    pub pusher_state: ResMut<'w, PusherState>,
    pub block_index: ResMut<'w, BlockEntityIndex>,
    pub scene_chunks: ResMut<'w, SceneChunkMeshes>,
}

/// 已加载世界额外需要回合状态和场景清理查询。
#[derive(SystemParam)]
pub struct PlayingWorldParams<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub world: ResMut<'w, WorldBlocks>,
    pub render_assets: Option<Res<'w, WorldRenderAssets>>,
    pub structure_state: ResMut<'w, StructureState>,
    pub movement_history: ResMut<'w, MovementHistory>,
    pub pusher_state: ResMut<'w, PusherState>,
    pub block_index: ResMut<'w, BlockEntityIndex>,
    pub scene_chunks: ResMut<'w, SceneChunkMeshes>,
    pub pending_effects: ResMut<'w, PendingTurnEffects>,
    pub signal_cache: ResMut<'w, SignalNetworkCache>,
    pub block_entities: Query<'w, 's, Entity, With<BlockEntity>>,
    scene_effects: Query<'w, 's, Entity, With<SceneEffect>>,
}

/// 优先维护逻辑结构，有渲染资源时再同步发生变化的实体。
#[expect(clippy::too_many_arguments, reason = "共用编辑与播放包的独立借用字段")]
fn sync_animated_edit(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    world: &WorldBlocks,
    render_assets: Option<&WorldRenderAssets>,
    structure_state: &mut StructureState,
    block_index: &mut BlockEntityIndex,
    scene_chunks: &mut SceneChunkMeshes,
    changed: &HashSet<IVec3>,
    animations: &HashMap<IVec3, BlockAnimation>,
) {
    structure_state.apply_factory_edit(world, changed);
    let Some(render_assets) = render_assets else {
        return;
    };
    let mut scene = SceneRenderMut {
        commands,
        meshes,
        render_assets,
        block_index,
        scene_chunks,
    };
    refresh_animated_edit(&mut scene, world, changed, animations);
}

impl EditableWorldParams<'_, '_> {
    /// 静态编辑使用同一套增量刷新流程。
    pub fn refresh_edit_changes(&mut self, changed: &HashSet<IVec3>) {
        self.refresh_animated_edit(changed, &HashMap::new());
    }

    /// 优先维护逻辑结构，有渲染资源时再同步发生变化的实体。
    pub fn refresh_animated_edit(
        &mut self,
        changed: &HashSet<IVec3>,
        animations: &HashMap<IVec3, BlockAnimation>,
    ) {
        sync_animated_edit(
            &mut self.commands,
            &mut self.meshes,
            &self.world,
            self.render_assets.as_deref(),
            &mut self.structure_state,
            &mut self.block_index,
            &mut self.scene_chunks,
            changed,
            animations,
        );
    }
}

impl PlayingWorldParams<'_, '_> {
    /// 静态编辑使用同一套增量刷新流程。
    pub fn refresh_edit_changes(&mut self, changed: &HashSet<IVec3>) {
        self.refresh_animated_edit(changed, &HashMap::new());
    }

    /// 优先维护逻辑结构，有渲染资源时再同步发生变化的实体。
    pub fn refresh_animated_edit(
        &mut self,
        changed: &HashSet<IVec3>,
        animations: &HashMap<IVec3, BlockAnimation>,
    ) {
        sync_animated_edit(
            &mut self.commands,
            &mut self.meshes,
            &self.world,
            self.render_assets.as_deref(),
            &mut self.structure_state,
            &mut self.block_index,
            &mut self.scene_chunks,
            changed,
            animations,
        );
    }
}

impl PlayingWorldParams<'_, '_> {
    /// 世界替换时统一重置模拟历史、待执行操作和派生索引
    pub fn reset_simulation_state(&mut self) {
        self.structure_state.clear();
        self.movement_history.clear();
        self.pusher_state.clear();
        self.pending_effects.clear();
        *self.signal_cache = SignalNetworkCache::default();
    }

    /// 有渲染资源时拆掉并重建场景
    fn reset_and_rebuild(&mut self) {
        self.reset_simulation_state();
        for entity in &self.scene_effects {
            self.commands.entity(entity).despawn();
        }
        self.structure_state.rebuild_for_runtime(&self.world);
        let Some(render_assets) = self.render_assets.as_deref() else {
            return;
        };
        despawn_world(
            &mut self.commands,
            &mut self.meshes,
            &self.block_entities,
            &mut self.block_index,
            &mut self.scene_chunks,
        );
        rebuild_world(
            &mut self.commands,
            &mut self.meshes,
            &self.world,
            render_assets,
            &mut self.block_index,
            &mut self.scene_chunks,
        );
    }
}

/// 会话层存档/模式/背包等状态（不含世界网格与渲染）
#[derive(SystemParam)]
pub struct SessionStateParams<'w> {
    pub builder_mode: ResMut<'w, BuilderMode>,
    pub inventory: ResMut<'w, InventoryItems>,
    pub free_inventory_tab: ResMut<'w, FreeInventoryTab>,
    pub carried: ResMut<'w, CarriedItem>,
    pub placement: ResMut<'w, PlacementState>,
    pub ui_navigation: ResMut<'w, UiNavigation>,
    pub save_state: ResMut<'w, SaveState>,
    pub solution_state: ResMut<'w, SolutionState>,
    pub simulation: ResMut<'w, SimulationState>,
    pub pending_player: ResMut<'w, PendingPlayerSpawn>,
}

impl SessionStateParams<'_> {
    /// 退出、切换模式与显式保存共用同一确认规则和资源快照。
    pub(super) fn queue_save(
        &mut self,
        world: &WorldBlocks,
        policy: SolutionPolicy,
        player: Option<PlayerSave>,
    ) -> bool {
        let affects_solutions = puzzle_save_needs_confirm(&self.save_state, &self.solution_state);
        if affects_solutions && policy == SolutionPolicy::RequireConfirmation {
            return false;
        }
        let save_state = &mut self.save_state;
        let solution_state = &mut self.solution_state;
        let simulation = &self.simulation;
        let started = bevy::platform::time::Instant::now();
        let world = simulation.authoring_world(world);
        let kind = save_state.current_kind.unwrap_or(SaveKind::Puzzle);
        let mut slot = save_state.current.clone().unwrap_or_else(|| {
            let name = next_named_save(&top_level_world_names(&save_state.entries), "world");
            match kind {
                SaveKind::Free => SaveSlot::free(name),
                _ => SaveSlot::puzzle(name),
            }
        });
        let hotbar = self.inventory.hotbar;
        let saved = match kind {
            SaveKind::Puzzle => {
                let saved = save_puzzle(world, &slot, &hotbar, player);
                if saved && affects_solutions && policy == SolutionPolicy::Clear {
                    invalidate_solutions_for_puzzle(&slot.puzzle);
                }
                saved
            }
            SaveKind::Free => save_free(world, &slot, &hotbar, player),
            SaveKind::Solution => {
                if slot.solution.is_none() {
                    let puzzle_id = solution_state.puzzle_id.as_deref().unwrap_or(&slot.puzzle);
                    slot = SaveSlot::solution(
                        puzzle_id,
                        &next_named_save(
                            &solution_names_for_puzzle(&save_state.entries, puzzle_id),
                            "solution",
                        ),
                    );
                }
                let completed = solution_state
                    .completed_run
                    .as_ref()
                    .is_some_and(|run| run.matches(simulation.epoch()));
                save_solution(world, &slot, &hotbar, player, completed)
            }
        };
        if saved {
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            bevy::log::info!(
                "queued save `{}` ({kind:?}) in {ms:.1}ms",
                slot.storage_path()
            );
            save_state.current = Some(slot);
            save_state.current_kind = Some(kind);
            solution_state.save_queued(hotbar);
            save_state.refresh();
        }
        saved
    }

    /// 换档和退出都需要结束当前回合并取消编辑手势。
    fn reset_interaction(&mut self) {
        self.simulation.reset();
        self.placement.selection.clear();
        self.placement.copied_machine = None;
        self.placement.edit_gesture = None;
    }
}

/// 快捷栏按实际内容判断；暂停时核对撤销或放回原位后的布局，避免每帧扫描世界。
pub(super) fn sync_save_changes(
    inventory: Res<InventoryItems>,
    nav: Res<UiNavigation>,
    save: Res<SaveState>,
    mut solution: ResMut<SolutionState>,
    world: Res<WorldBlocks>,
    simulation: Res<SimulationState>,
    mut was_paused: Local<bool>,
) {
    let opened = nav.is_paused() && !*was_paused;
    *was_paused = nav.is_paused();
    let changed = inventory.hotbar != solution.saved_hotbar;
    if solution.hotbar_dirty != changed && save.current.is_some() {
        solution.hotbar_dirty = changed;
    }
    if !nav.is_paused() || !solution.dirty || !(opened || solution.is_changed()) {
        return;
    }
    let Some(slot) = &save.current else { return };
    let new_completion = slot.kind() == SaveKind::Solution
        && solution
            .completed_run
            .as_ref()
            .is_some_and(|run| run.matches(simulation.epoch()))
        && !save
            .entries
            .iter()
            .any(|entry| entry.slot == *slot && entry.completed);
    if !new_completion
        && crate::shared::save::saved_layout_matches(slot, simulation.authoring_world(&world))
    {
        solution.dirty = false;
    }
}

/// 只有谜题布局发生变化时才处理已有方案，场景设置和快捷栏独立保存。
pub fn puzzle_save_needs_confirm(save_state: &SaveState, solution: &SolutionState) -> bool {
    solution.dirty
        && save_state.current_kind == Some(SaveKind::Puzzle)
        && save_state
            .current
            .as_ref()
            .is_some_and(|slot| has_solutions_for_puzzle(&slot.puzzle))
}

/// 切回编辑模式并重建场景
pub fn switch_to_edit_mode_and_rebuild(
    playing: &mut PlayingWorldParams,
    session: &mut SessionStateParams,
) {
    if session
        .save_state
        .current
        .as_ref()
        .is_some_and(|slot| crate::shared::levels::is_builtin(&slot.puzzle))
    {
        return;
    }
    if let Some(puzzle_snapshot) = session.solution_state.puzzle_snapshot.take() {
        *playing.world = puzzle_snapshot;
        refresh_static_generated_markers(&mut playing.world);
    }
    *session.builder_mode = BuilderMode::Edit;
    session.inventory.return_to_edit();
    let solution = &mut session.solution_state;
    if let Some(progress) = solution.paused_puzzle.take() {
        solution.dirty = progress.dirty;
        solution.saved_hotbar = progress.saved_hotbar;
        solution.save_checkpoint = progress.checkpoint;
    } else {
        solution.dirty = false;
        solution.saved_hotbar = session.inventory.hotbar;
        solution.save_checkpoint = default();
    }
    solution.hotbar_dirty = session.inventory.hotbar != solution.saved_hotbar;
    session.carried.clear();
    session.placement.selected = 0;
    session.save_state.current_kind = Some(SaveKind::Puzzle);
    if let Some(puzzle_id) = session.solution_state.puzzle_id.take() {
        session.save_state.current = Some(SaveSlot::puzzle(puzzle_id));
    }
    session.solution_state.entry = WorldEntryMode::EditPuzzle;
    session.ui_navigation.open_pause();
    playing.reset_and_rebuild();
}

/// 重置当前解法世界到谜题快照
pub fn reset_current_solution(playing: &mut PlayingWorldParams, session: &mut SessionStateParams) {
    let Some(puzzle_snapshot) = &session.solution_state.puzzle_snapshot else {
        return;
    };
    reset_solution_world(&mut playing.world, puzzle_snapshot);
    session.solution_state.dirty = true;
    refresh_static_generated_markers(&mut playing.world);
    session.simulation.reset();
    playing.reset_and_rebuild();
}

/// 清空已加载世界并回到主菜单
pub fn exit_to_main_menu(
    playing: &mut PlayingWorldParams,
    session: &mut SessionStateParams,
    next_state: &mut NextState<GameMode>,
) {
    session.reset_interaction();
    playing.world.clear();
    session.save_state.current = None;
    session.save_state.current_kind = None;
    session.save_state.select_puzzle(None);
    playing
        .commands
        .insert_resource(crate::shared::save::PuzzleLighting::default());
    let solution = &mut *session.solution_state;
    *solution = SolutionState {
        completed_run: solution.completed_run.take(),
        save_list_entry: solution.save_list_entry,
        ..default()
    };
    playing.reset_and_rebuild();
    *session.ui_navigation = default();
    next_state.set(GameMode::StartMenu);
}

/// 新建和打开已有存档共用资源包切换、解码、会话安装及表现重置。
#[derive(SystemParam)]
pub(super) struct WorldLoader<'w, 's> {
    pub playing: PlayingWorldParams<'w, 's>,
    pub session: SessionStateParams<'w>,
    pub packs: SessionBlockPacks<'w>,
    mode: Res<'w, State<GameMode>>,
    next_state: ResMut<'w, NextState<GameMode>>,
    presentation: ResMut<'w, SimulationPresentationState>,
}

impl WorldLoader<'_, '_> {
    /// 仅在存档解码成功后替换当前世界，创建方案时保留预先切换的资源包标记。
    pub fn load(&mut self, slot: &SaveSlot, entry: WorldEntryMode, packs_switched: bool) -> bool {
        let Some((loaded, changed)) = self.packs.decode(slot) else {
            return false;
        };
        if slot.is_read_only() {
            return false;
        }
        let playing = &mut self.playing;
        let session = &mut self.session;
        // 进入世界即记录最近游玩时间；进入 Solution 时同时更新所属 Puzzle
        if !mark_save_played(slot) {
            bevy::log::warn!(
                "failed to update last play time for save `{}`",
                slot.storage_path()
            );
        }
        let lighting = loaded.lighting;
        *playing.world = loaded.world;

        session.reset_interaction();
        session.carried.clear();

        let (mode, kind) = match entry {
            WorldEntryMode::EditPuzzle => (BuilderMode::Edit, SaveKind::Puzzle),
            WorldEntryMode::PlaySolution => (BuilderMode::Play, SaveKind::Solution),
            WorldEntryMode::Free => (BuilderMode::Play, SaveKind::Free),
        };
        *session.builder_mode = mode;
        *session.inventory = if entry == WorldEntryMode::PlaySolution {
            InventoryItems::for_solution(
                loaded.factory_block_filter.as_ref(),
                loaded.hotbar.or(loaded.solution_hotbar),
            )
        } else {
            let mut inventory = InventoryItems::for_entry(entry, *session.builder_mode);
            if let Some(hotbar) = loaded.hotbar {
                inventory.hotbar = hotbar;
            }
            inventory
        };
        session.placement.selected = 0;

        session.save_state.current = Some(slot.clone());
        session.save_state.current_kind = Some(kind);
        session.save_state.select_puzzle(None);

        session.solution_state.entry = entry;
        session.solution_state.dirty = false;
        session.solution_state.saved_hotbar = session.inventory.hotbar;
        session.solution_state.hotbar_dirty = false;
        session.solution_state.paused_puzzle = None;
        session.solution_state.save_checkpoint = Default::default();
        *session.free_inventory_tab = FreeInventoryTab::default();
        session.solution_state.puzzle_id = loaded.puzzle_id;
        session.solution_state.solution_spawn = loaded.solution_spawn;
        session.solution_state.solution_hotbar = loaded.solution_hotbar;
        session.solution_state.factory_block_filter = loaded.factory_block_filter;
        session.solution_state.puzzle_snapshot = loaded
            .puzzle_snapshot
            .filter(|_| entry == WorldEntryMode::PlaySolution);
        session.pending_player.0 = loaded.player;

        playing.commands.insert_resource(lighting);

        refresh_static_generated_markers(&mut playing.world);
        if *self.mode.get() == GameMode::StartMenu || packs_switched || changed {
            // 需要新渲染资源时留给 OnEnter 重建，不能提前拆除菜单或旧世界。
            playing.reset_simulation_state();
            self.next_state.set(GameMode::Playing);
        } else {
            playing.reset_and_rebuild();
        }
        reset_simulation_presentation(&mut self.presentation);
        true
    }
}
