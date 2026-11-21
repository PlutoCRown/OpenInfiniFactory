//! 框选区域拖拽与预览

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use crate::game::blocks::{BlockData, BlockId};
use crate::game::edit_history::{
    build_cell_patch, build_relocate_patch, capture_welds_for_ids, weld_diff,
};
use crate::game::local_player::HoverPlayerMut;
use crate::game::state::{
    BuilderMode, EditGestureKind, PlacementState, SelectionBounds, SelectionDrag,
    SelectionSnapshot, WorldEntryMode,
};
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::ui::AreaKind;
use crate::game::ui::features::GameplayToast;
use crate::game::world::animation::BlockAnimation;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::{
    BlockEntityLayer, EditBounds, EditBoundsOverlay, spawn_block_with_animation,
};
use crate::scene::{WorldEditScene, refresh_edit_changes};
use crate::shared::config::{ConfigChord, ConfigSelectionMode, GameConfig};
use crate::shared::i18n::I18n;

use super::placement::refresh_edit_generated_markers;
use super::rules::can_delete_at;

/// 处理框选工具的点击与拖拽输入
pub(super) fn handle_selection_area_input(
    edit: &mut WorldEditScene,
    mouse_buttons: &ButtonInput<MouseButton>,
    keys: &ButtonInput<KeyCode>,
    current_target: Option<crate::game::world::grid::TargetHit>,
    place_button: MouseButton,
    delete_button: MouseButton,
    copy_chord: ConfigChord,
    force_place: bool,
    builder_mode: BuilderMode,
    entry: WorldEntryMode,
    placement: &mut PlacementState,
    locale: &I18n,
    toast: &mut GameplayToast,
) -> bool {
    let mut changed = false;
    let current_target_pos = current_target.map(|t| t.pos);

    if mouse_buttons.just_pressed(delete_button) {
        if placement.selection.is_active() {
            let before = SelectionSnapshot::from_state(&placement.selection);
            placement.selection.clear();
            let after = SelectionSnapshot::from_state(&placement.selection);
            edit.edit_history
                .record_with_selection(Default::default(), before, after);
        } else {
            toast.show(locale.t("toast.selection_empty").to_string());
        }
        return false;
    }

    // 抓住的格 → 拖拽终点：整段选区平移，使抓住的方块落到终点
    if let Some(drag) = placement.selection.drag.as_mut() {
        if let Some(current) = current_target_pos {
            drag.offset = current - drag.start;
        }
    }

    // 拖动中按复制键：立即按当前偏移复制，并结束本次拖动
    if copy_chord.just_triggered(keys) {
        if let Some(drag) = placement.selection.drag.take() {
            if drag.offset != IVec3::ZERO {
                if let Some(bounds) = placement.selection.bounds {
                    let before = SelectionSnapshot::from_state(&placement.selection);
                    if copy_selection(
                        edit,
                        bounds,
                        drag.offset,
                        force_place,
                        builder_mode,
                        entry,
                        &before,
                    ) {
                        placement.selection.bounds = Some(bounds.moved(drag.offset));
                        changed = true;
                    } else {
                        placement.selection.drag = Some(drag);
                    }
                }
            } else {
                placement.selection.drag = Some(drag);
            }
            return changed;
        }
    }

    if mouse_buttons.just_released(place_button) {
        if let Some(drag) = placement.selection.drag.take() {
            if drag.offset != IVec3::ZERO {
                if let Some(bounds) = placement.selection.bounds {
                    let before = SelectionSnapshot::from_state(&placement.selection);
                    if move_selection(
                        edit,
                        bounds,
                        drag.offset,
                        force_place,
                        builder_mode,
                        entry,
                        &before,
                    ) {
                        placement.selection.bounds = Some(bounds.moved(drag.offset));
                        changed = true;
                    }
                }
            }
        }
        return changed;
    }

    if !mouse_buttons.just_pressed(place_button) {
        return false;
    }

    let Some(pos) = current_target_pos else {
        return false;
    };

    if let Some(bounds) = placement.selection.bounds {
        if bounds.contains(pos) {
            let plane_normal = current_target
                .map(|t| t.normal)
                .filter(|n| *n != IVec3::ZERO)
                .unwrap_or(IVec3::Y);
            placement.selection.drag = Some(SelectionDrag {
                start: pos,
                offset: IVec3::ZERO,
                plane_normal,
            });
            return false;
        }
        let before = SelectionSnapshot::from_state(&placement.selection);
        placement.selection.clear();
        let after = SelectionSnapshot::from_state(&placement.selection);
        edit.edit_history
            .record_with_selection(Default::default(), before, after);
        return false;
    }

    if let Some(first) = placement.selection.first_corner.take() {
        let before = SelectionSnapshot {
            first_corner: Some(first),
            bounds: None,
        };
        placement.selection.bounds = Some(SelectionBounds::from_corners(first, pos));
        placement.selection.drag = None;
        let after = SelectionSnapshot::from_state(&placement.selection);
        edit.edit_history
            .record_with_selection(Default::default(), before, after);
    } else {
        placement.selection.first_corner = Some(pos);
        placement.selection.bounds = None;
        placement.selection.drag = None;
        toast.show(locale.t("toast.selection_pick_end").to_string());
    }
    false
}

/// 收集选区内可移动/可复制的方块（游玩方案仅工厂；Free/Edit 含场景与材料）
fn selected_blocks(
    world: &WorldBlocks,
    bounds: SelectionBounds,
    mode: BuilderMode,
    entry: WorldEntryMode,
) -> Vec<(IVec3, BlockData)> {
    bounds
        .positions()
        .iter()
        .filter_map(|pos| {
            let block = world.blocks().get(pos).copied()?;
            if entry == WorldEntryMode::Free || mode == BuilderMode::Edit {
                return Some((*pos, block));
            }
            block.kind.is_factory().then_some((*pos, block))
        })
        .collect()
}

/// 选区落点是否允许；force 为 Shift 强制覆盖
fn selection_can_place(
    world: &WorldBlocks,
    selected: &[(IVec3, BlockData)],
    offset: IVec3,
    vacate_sources: bool,
    mode: BuilderMode,
    entry: WorldEntryMode,
    force: bool,
) -> bool {
    let selected_positions: HashSet<IVec3> = selected.iter().map(|(pos, _)| *pos).collect();
    selected.iter().all(|(pos, block)| {
        let target = *pos + offset;
        if target.y < 0 || !block.kind.has_collision() {
            return false;
        }
        if vacate_sources && selected_positions.contains(&target) {
            return true;
        }
        if world.has_system_block_at(target) || world.has_generated_marker_at(target) {
            return false;
        }
        let Some(occupant) = world.blocks().get(&target) else {
            return true;
        };
        if !force {
            return !occupant.kind.has_collision();
        }
        if entry == WorldEntryMode::Free || mode == BuilderMode::Edit {
            return true;
        }
        occupant.kind.is_factory()
    })
}

/// 需要被强制覆盖清掉的目标格（不含选区内即将腾空的格）
fn selection_overwrite_targets(
    world: &WorldBlocks,
    selected: &[(IVec3, BlockData)],
    offset: IVec3,
    vacate_sources: bool,
) -> Vec<IVec3> {
    let selected_positions: HashSet<IVec3> = selected.iter().map(|(pos, _)| *pos).collect();
    let mut targets = Vec::new();
    for (pos, _) in selected {
        let target = *pos + offset;
        if vacate_sources && selected_positions.contains(&target) {
            continue;
        }
        if world.blocks().contains_key(&target) {
            targets.push(target);
        }
    }
    targets.sort_by_key(|p| (p.x, p.y, p.z));
    targets.dedup();
    targets
}

/// 销毁指定格的方块实体
fn despawn_blocks_at(positions: &[IVec3], edit: &mut WorldEditScene) {
    for pos in positions {
        if let Some((entity, block_entity)) = edit
            .block_entities
            .iter()
            .find(|(_, block_entity)| block_entity.pos == *pos)
        {
            match block_entity.layer {
                BlockEntityLayer::Animatable => {
                    edit.scene.block_index.remove_animatable(*pos);
                }
                BlockEntityLayer::System => {
                    edit.scene.block_index.remove_system(*pos);
                }
                BlockEntityLayer::Scene => {
                    edit.scene.block_index.remove_scene(*pos);
                }
            }
            edit.scene.commands.entity(entity).despawn();
        }
    }
}

/// 将框选区域内的方块整体平移
fn move_selection(
    edit: &mut WorldEditScene,
    bounds: SelectionBounds,
    offset: IVec3,
    force: bool,
    builder_mode: BuilderMode,
    entry: WorldEntryMode,
    selection_before: &SelectionSnapshot,
) -> bool {
    let selected = selected_blocks(edit.world, bounds, builder_mode, entry);
    if selected.is_empty() {
        let mut after = selection_before.clone();
        after.bounds = Some(bounds.moved(offset));
        edit.edit_history.record_with_selection(
            Default::default(),
            selection_before.clone(),
            after,
        );
        return true;
    }

    if !selection_can_place(
        edit.world,
        &selected,
        offset,
        true,
        builder_mode,
        entry,
        force,
    ) {
        return false;
    }

    let overwrite = if force {
        selection_overwrite_targets(edit.world, &selected, offset, true)
    } else {
        Vec::new()
    };

    let selected_ids: HashSet<_> = selected
        .iter()
        .map(|(_, block)| block.id)
        .filter(|id| !id.is_none())
        .collect();
    let welds_before = capture_welds_for_ids(edit.world, &selected_ids);
    let moves: Vec<(IVec3, IVec3)> = selected
        .iter()
        .map(|(pos, _)| (*pos, *pos + offset))
        .collect();
    let mut patch = build_relocate_patch(edit.world, &moves);

    let removed_welds: Vec<_> = edit
        .world
        .material_welds()
        .iter()
        .filter(|weld| selected_ids.contains(&weld.a) != selected_ids.contains(&weld.b))
        .copied()
        .collect();
    edit.world
        .apply_material_weld_changes(std::iter::empty(), removed_welds);

    let mut despawn_positions: Vec<IVec3> = selected.iter().map(|(pos, _)| *pos).collect();
    despawn_positions.extend(overwrite.iter().copied());
    despawn_blocks_at(&despawn_positions, edit);

    for pos in &overwrite {
        edit.world.remove(pos);
    }

    let relocate_moves: Vec<(IVec3, IVec3, BlockData)> = selected
        .iter()
        .map(|(pos, block)| (*pos, *pos + offset, *block))
        .collect();
    edit.world.relocate_blocks(relocate_moves);

    let welds_after = capture_welds_for_ids(edit.world, &selected_ids);
    let (welds_add, welds_remove) = weld_diff(&welds_before, &welds_after);
    patch.welds_add = welds_add;
    patch.welds_remove = welds_remove;
    let mut after = selection_before.clone();
    after.bounds = Some(bounds.moved(offset));
    edit.edit_history
        .record_with_selection(patch, selection_before.clone(), after);

    let mut animations = HashMap::new();
    for (pos, block) in selected {
        let target = pos + offset;
        let stored = edit.world.blocks()[&target];
        animations.insert(
            target,
            BlockAnimation {
                block_id: stored.id,
                from_pos: pos,
                to_pos: target,
                from_facing: block.facing,
                to_facing: block.facing,
                kind: crate::game::world::animation::BlockAnimationKind::Move,
                duration: None,
                progress: None,
            },
        );
    }
    let mut also_dirty = despawn_positions;
    also_dirty.extend(animations.keys().copied());
    spawn_selection_result(edit, animations, also_dirty);
    true
}

/// 将框选区域内的方块复制到偏移位置
fn copy_selection(
    edit: &mut WorldEditScene,
    bounds: SelectionBounds,
    offset: IVec3,
    force: bool,
    builder_mode: BuilderMode,
    entry: WorldEntryMode,
    selection_before: &SelectionSnapshot,
) -> bool {
    let selected = selected_blocks(edit.world, bounds, builder_mode, entry);
    if selected.is_empty() {
        let mut after = selection_before.clone();
        after.bounds = Some(bounds.moved(offset));
        edit.edit_history.record_with_selection(
            Default::default(),
            selection_before.clone(),
            after,
        );
        return true;
    }

    if !selection_can_place(
        edit.world,
        &selected,
        offset,
        false,
        builder_mode,
        entry,
        force,
    ) {
        return false;
    }

    let overwrite = if force {
        selection_overwrite_targets(edit.world, &selected, offset, false)
    } else {
        Vec::new()
    };

    let selected_ids: HashSet<_> = selected
        .iter()
        .map(|(_, block)| block.id)
        .filter(|id| !id.is_none())
        .collect();
    let internal_welds: Vec<_> = edit
        .world
        .material_welds()
        .iter()
        .copied()
        .filter(|weld| selected_ids.contains(&weld.a) && selected_ids.contains(&weld.b))
        .collect();
    let settings_by_pos: HashMap<IVec3, _> = selected
        .iter()
        .filter_map(|(pos, _)| {
            edit.world
                .block_settings()
                .get(pos)
                .cloned()
                .map(|settings| (*pos, settings))
        })
        .collect();
    let target_positions: Vec<IVec3> = selected.iter().map(|(pos, _)| *pos + offset).collect();

    despawn_blocks_at(&overwrite, edit);

    let patch = build_cell_patch(edit.world, &target_positions, |world| {
        for pos in &overwrite {
            world.remove(pos);
        }
        let mut id_map = HashMap::new();
        for (pos, block) in &selected {
            let old_id = block.id;
            let mut copy = *block;
            copy.id = BlockId::NONE;
            let target = *pos + offset;
            world.insert(target, copy);
            let new_id = world.blocks()[&target].id;
            if !old_id.is_none() {
                id_map.insert(old_id, new_id);
            }
            if let Some(settings) = settings_by_pos.get(pos) {
                world.restore_block_settings(target, Some(settings.clone()));
            }
        }
        let mut added_welds = Vec::new();
        for weld in &internal_welds {
            let Some(&a) = id_map.get(&weld.a) else {
                continue;
            };
            let Some(&b) = id_map.get(&weld.b) else {
                continue;
            };
            added_welds.push(crate::game::world::grid::MaterialWeld::new(a, b));
        }
        world.apply_material_weld_changes(added_welds, std::iter::empty());
    });

    let mut after = selection_before.clone();
    after.bounds = Some(bounds.moved(offset));
    edit.edit_history
        .record_with_selection(patch, selection_before.clone(), after);

    let mut animations = HashMap::new();
    for (pos, block) in selected {
        let target = pos + offset;
        let stored = edit.world.blocks()[&target];
        animations.insert(
            target,
            BlockAnimation {
                block_id: stored.id,
                from_pos: pos,
                to_pos: target,
                from_facing: block.facing,
                to_facing: block.facing,
                kind: crate::game::world::animation::BlockAnimationKind::Move,
                duration: None,
                progress: None,
            },
        );
    }
    let mut also_dirty = overwrite;
    also_dirty.extend(target_positions.iter().copied());
    spawn_selection_result(edit, animations, also_dirty);
    true
}

/// 选区搬移/复制后刷新实体（含焊点等静态虚方块 marker）
fn spawn_selection_result(
    edit: &mut WorldEditScene,
    animations: HashMap<IVec3, BlockAnimation>,
    also_dirty: impl IntoIterator<Item = IVec3>,
) {
    // 宿主搬移后须重建焊点/钻头等生成 marker，否则会留在原地
    refresh_edit_generated_markers(edit.world);

    let mut dirty: HashSet<IVec3> = also_dirty.into_iter().collect();
    dirty.extend(animations.keys().copied());
    dirty.extend(animations.values().map(|animation| animation.from_pos));

    edit.structure_state.apply_factory_edit(edit.world, &dirty);
    refresh_edit_changes(&mut edit.scene, edit.world, &dirty);

    // 增量刷新会无动画生成搬移目标，再叠一层移动动画
    for (target, animation) in &animations {
        let block = edit.world.blocks()[target];
        if block.kind.is_scene() {
            continue;
        }
        if let Some(entity) = edit.scene.block_index.remove_animatable(*target) {
            edit.scene.commands.entity(entity).despawn();
        }
        spawn_block_with_animation(
            edit.scene.commands,
            edit.scene.meshes,
            edit.scene.render_assets,
            edit.world,
            *target,
            block,
            Some(*animation),
            edit.scene.block_index,
        );
    }
}

/// 按当前框选和拖动状态计算选区叠层。
fn selection_bounds_show(
    placement: &PlacementState,
    world: &WorldBlocks,
    builder_mode: BuilderMode,
    entry: WorldEntryMode,
    force_place: bool,
) -> Option<EditBounds> {
    if let Some(first) = placement.selection.first_corner {
        return Some(EditBounds::new(
            SelectionBounds::from_corners(first, first),
            EditBounds::SELECTION_COLOR,
            1.0,
        ));
    }

    let bounds = placement.selection.bounds?;
    let offset = placement
        .selection
        .drag
        .map(|drag| drag.offset)
        .unwrap_or(IVec3::ZERO);
    let moved = bounds.moved(offset);
    let valid = if offset == IVec3::ZERO {
        true
    } else {
        let selected = selected_blocks(world, bounds, builder_mode, entry);
        selected.is_empty()
            || selection_can_place(
                world,
                &selected,
                offset,
                true,
                builder_mode,
                entry,
                force_place,
            )
    };
    let tint = if valid {
        EditBounds::SELECTION_COLOR
    } else {
        EditBounds::DELETE_COLOR
    };
    Some(EditBounds::new(moved, tint, 1.0))
}

/// 按点/线/面模式展开起止格之间的选区位置
pub(super) fn selection_positions(
    mode: ConfigSelectionMode,
    start: IVec3,
    end: IVec3,
) -> Vec<IVec3> {
    match mode {
        ConfigSelectionMode::Point => vec![start],
        ConfigSelectionMode::Line => line_selection(start, end),
        ConfigSelectionMode::Plane => plane_selection(start, end),
    }
}

/// 沿主轴展开线选位置
fn line_selection(start: IVec3, end: IVec3) -> Vec<IVec3> {
    let delta = end - start;
    let axis = if delta.x.abs() >= delta.y.abs() && delta.x.abs() >= delta.z.abs() {
        0
    } else if delta.y.abs() >= delta.z.abs() {
        1
    } else {
        2
    };

    let (min, max) = match axis {
        0 => min_max(start.x, end.x),
        1 => min_max(start.y, end.y),
        _ => min_max(start.z, end.z),
    };

    (min..=max)
        .map(|value| match axis {
            0 => IVec3::new(value, start.y, start.z),
            1 => IVec3::new(start.x, value, start.z),
            _ => IVec3::new(start.x, start.y, value),
        })
        .collect()
}

/// 在水平面上展开面选位置
fn plane_selection(start: IVec3, end: IVec3) -> Vec<IVec3> {
    let (min_x, max_x) = min_max(start.x, end.x);
    let (min_z, max_z) = min_max(start.z, end.z);
    let mut positions = Vec::new();
    for x in min_x..=max_x {
        for z in min_z..=max_z {
            positions.push(IVec3::new(x, start.y, z));
        }
    }
    positions
}

/// 返回两整数的有序最小最大值
fn min_max(a: i32, b: i32) -> (i32, i32) {
    if a <= b { (a, b) } else { (b, a) }
}

/// 将当前编辑框的边界同步给游玩相机，取消或离开编辑时卸下叠层。
pub(super) fn sync_edit_bounds_overlays(
    gate: GameplayPlayGate,
    mut player: HoverPlayerMut,
    solution_state: Res<crate::game::state::SolutionState>,
    config: Res<GameConfig>,
    world: Res<WorldBlocks>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    mut commands: Commands,
    cameras: Query<
        (Entity, Option<&EditBoundsOverlay>),
        With<crate::game::cameras::GameplayCamera>,
    >,
) {
    let Ok((camera, previous)) = cameras.single() else {
        return;
    };
    let selection_tool = player.inventory.hotbar[player.placement.selected]
        .and_then(|item| item.area())
        == Some(AreaKind::Selection);
    let editing = gate.allows_world_edit();
    let edit = if !editing {
        None
    } else if selection_tool {
        let force_place = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        selection_bounds_show(
            &player.placement,
            &world,
            *player.builder_mode,
            solution_state.entry,
            force_place,
        )
    } else {
        player.placement.edit_gesture.as_ref().and_then(|gesture| {
            if gesture.canceled {
                return None;
            }
            match gesture.kind {
                EditGestureKind::Delete => {
                    let end = player
                        .placement
                        .target
                        .map(|target| target.pos)
                        .unwrap_or(gesture.start);
                    let positions =
                        selection_positions(config.delete_selection_mode, gesture.start, end);
                    let deletable: Vec<IVec3> = positions
                        .into_iter()
                        .filter(|pos| {
                            can_delete_at(*pos, *player.builder_mode, solution_state.entry, &world)
                        })
                        .collect();
                    SelectionBounds::from_positions(&deletable)
                        .map(|bounds| EditBounds::new(bounds, EditBounds::DELETE_COLOR, 1.0))
                }
                _ => None,
            }
        })
    };
    let copy = player.placement.copied_machine.and_then(|source| {
        let opacity = source.opacity(time.elapsed());
        if opacity <= 0.0
            || !world
                .system_blocks()
                .get(&source.pos)
                .is_some_and(|block| block.kind == source.kind)
        {
            player.placement.copied_machine = None;
            return None;
        }
        editing.then(|| {
            EditBounds::new(
                SelectionBounds::from_corners(source.pos, source.pos),
                EditBounds::COPY_COLOR,
                opacity,
            )
        })
    });
    let overlay = EditBoundsOverlay::new(edit, copy);
    if previous != overlay.as_ref() {
        if let Some(bounds) = overlay {
            commands.entity(camera).insert(bounds);
        } else {
            commands.entity(camera).remove::<EditBoundsOverlay>();
        }
    }
}
