//! 框选区域拖拽与预览。
use super::edit_ops::{EditRules, edit_motion};
use super::placement::plane_normal;
use crate::game::blocks::{BlockData, BlockId};
use crate::game::edit_history::{EditKind, EditTx};
use crate::game::local_player::HoverPlayerMut;
use crate::game::state::{
    EditGestureKind, PlacementState, SelectionBounds, SelectionDrag, SelectionSnapshot,
};
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::ui::{AreaKind, features::GameplayToast};
use crate::game::world::grid::{MaterialWeld, WorldBlocks};
use crate::game::world::rendering::{EditBounds, EditBoundsOverlay};
use crate::shared::config::{GameConfig, shift_modifier_pressed};
use crate::shared::i18n::I18n;
use bevy::prelude::*;
use std::collections::HashMap;

impl EditRules {
    /// 收集可编辑格并检查每个落点，移动时允许覆盖即将腾出的源格。
    fn plan(
        self,
        world: &WorldBlocks,
        bounds: SelectionBounds,
        offset: IVec3,
        copy: bool,
        mut accept: impl FnMut((IVec3, IVec3, BlockData)),
    ) -> bool {
        let editable = |b: &BlockData| self.editable(b);
        for pos in bounds.positions() {
            let Some(&block) = world.blocks().get(&pos).filter(|b| editable(b)) else {
                continue;
            };
            let target = pos + offset;
            if target.y < 0 || !block.kind.has_collision() {
                return false;
            }
            let occupant = world.blocks().get(&target);
            let vacated = !copy && bounds.contains(target) && occupant.is_some_and(editable);
            let blocked = occupant.is_some_and(|b| {
                if self.force {
                    !editable(b)
                } else {
                    b.kind.has_collision()
                }
            });
            if !vacated
                && (blocked
                    || world.has_system_block_at(target)
                    || world.has_generated_marker_at(target))
            {
                return false;
            }
            accept((pos, target, block));
        }
        true
    }
}

/// 处理框选、取消与拖拽，复制失败时继续保留拖拽手势。
pub(super) fn handle_selection_area_input(
    tx: &mut EditTx,
    input: &crate::game::input::GameplayInputState,
    copy: bool,
    rules: EditRules,
    placement: &mut PlacementState,
    locale: &I18n,
    toast: &mut GameplayToast,
) -> bool {
    let selection = &mut placement.selection;
    let before = SelectionSnapshot::from_state(selection);
    if input.delete.just_pressed {
        if !selection.is_active() {
            toast.show(locale.t("toast.selection_empty").to_string());
            return false;
        }
        selection.clear();
    } else {
        if let Some(drag) = &mut selection.drag {
            if let Some(hit) = placement.target {
                drag.offset = hit.pos - drag.start;
            }
            if copy || input.place.just_released {
                let offset = drag.offset;
                if !copy {
                    selection.drag = None;
                }
                let Some(bounds) = selection.bounds.filter(|_| offset != IVec3::ZERO) else {
                    return false;
                };
                let mut selected = Vec::new();
                if !rules.plan(&tx.edit.world, bounds, offset, copy, |step| {
                    selected.push(step)
                }) {
                    return false;
                }
                selection.drag = None;
                selection.bounds = Some(bounds.moved(offset));
                let kind = EditKind::Selection(before, SelectionSnapshot::from_state(selection));
                transfer(tx, selected, kind, copy, rules.force.then_some(bounds));
                return true;
            }
        }
        let Some(hit) = placement
            .target
            .filter(|_| input.place.just_pressed && !input.place.just_released)
        else {
            return false;
        };
        let pos = hit.pos;
        if let Some(bounds) = selection.bounds {
            if bounds.contains(pos) {
                selection.drag = Some(SelectionDrag {
                    start: pos,
                    offset: IVec3::ZERO,
                    plane_normal: plane_normal(hit),
                });
                return false;
            }
            selection.clear();
        } else if let Some(first) = selection.first_corner.take() {
            selection.bounds = Some(SelectionBounds::from_corners(first, pos));
            selection.drag = None;
        } else {
            selection.first_corner = Some(pos);
            selection.drag = None;
            toast.show(locale.t("toast.selection_pick_end").to_string());
            return false;
        }
    }
    tx.history.record(
        default(),
        EditKind::Selection(before, SelectionSnapshot::from_state(selection)),
    );
    false
}

/// 共用移动和复制的目标解析、强制覆盖、历史与动画，先读取源数据再碰落点。
fn transfer(
    tx: &mut EditTx,
    selected: Vec<(IVec3, IVec3, BlockData)>,
    kind: EditKind,
    copy: bool,
    overwrite: Option<SelectionBounds>,
) {
    let positions = selected
        .iter()
        .flat_map(|&(from, to, _)| std::iter::once(to).chain((!copy).then_some(from)));
    tx.apply(positions, kind, |world, animations| {
        // 同一张映射既标识移动范围，也在复制时记录焊缝两端的新身份。
        let mut ids: HashMap<_, _> = selected
            .iter()
            .filter(|(_, _, b)| !b.id.is_none())
            .map(|(_, _, b)| (b.id, BlockId::NONE))
            .collect();
        let welds: Vec<_> = world
            .material_welds()
            .iter()
            .copied()
            .filter(|w| {
                let (a, b) = (ids.contains_key(&w.a), ids.contains_key(&w.b));
                if copy { a && b } else { a != b }
            })
            .collect();
        let settings = copy.then(|| {
            selected
                .iter()
                .map(|(from, _, _)| world.block_settings().get(from).cloned())
                .collect::<Vec<_>>()
        });
        if let Some(source) = overwrite {
            // 移动时框内的合法占位都会腾空，场景块没有实例 ID，必须按坐标判断。
            for &(_, to, _) in &selected {
                if copy || !source.contains(to) {
                    world.remove(&to);
                }
            }
        }
        if let Some(settings) = settings {
            for (&(_, to, block), setting) in selected.iter().zip(settings) {
                world.insert(to, BlockData::new(block.kind, block.facing));
                ids.insert(block.id, world.blocks()[&to].id);
                if setting.is_some() {
                    world.restore_block_settings(to, setting);
                }
            }
            world.apply_material_weld_changes(
                welds
                    .into_iter()
                    .map(|w| MaterialWeld::new(ids[&w.a], ids[&w.b])),
                [],
            );
        } else {
            world.apply_material_weld_changes([], welds);
            world.relocate_blocks(selected.clone());
        }
        for &(from, to, block) in &selected {
            animations.insert(to, edit_motion(from, to, block.facing, world.blocks()[&to]));
        }
    });
}

/// 拖拽预览调用提交时的落点规则。
fn selection_bounds_show(
    placement: &PlacementState,
    world: &WorldBlocks,
    rules: EditRules,
) -> Option<EditBounds> {
    let selection = &placement.selection;
    let bounds = selection
        .first_corner
        .map(|p| SelectionBounds::from_corners(p, p))
        .or(selection.bounds)?;
    let offset = selection.drag.map_or(IVec3::ZERO, |drag| drag.offset);
    let valid = offset == IVec3::ZERO || rules.plan(world, bounds, offset, false, |_| {});
    let tint = if valid {
        EditBounds::SELECTION_COLOR
    } else {
        EditBounds::DELETE_COLOR
    };
    Some(EditBounds::new(bounds.moved(offset), tint, 1.0))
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
    let rules = EditRules {
        mode: *player.builder_mode,
        entry: solution_state.entry,
        force: shift_modifier_pressed(&keys),
    };
    let edit = if !editing {
        None
    } else if selection_tool {
        selection_bounds_show(&player.placement, &world, rules)
    } else {
        player.placement.edit_gesture.as_ref().and_then(|gesture| {
            if gesture.canceled || !matches!(gesture.kind, EditGestureKind::Delete) {
                return None;
            }
            let bounds = gesture.bounds(&config, player.placement.target);
            let bounds = SelectionBounds::from_positions(rules.delete_cells(&world, bounds))?;
            Some(EditBounds::new(bounds, EditBounds::DELETE_COLOR, 1.0))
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
