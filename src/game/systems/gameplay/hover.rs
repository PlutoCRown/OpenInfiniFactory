//! 悬停准星、结构包围盒与 FOV

use crate::game::blocks::{BlockData, BlockKind};
use bevy::prelude::*;
use std::fmt::Write;

use crate::game::player::controller::FlyCamera;
use crate::game::simulation::structure_state::{StructureId, StructureKind, StructureState};
use crate::game::state::PlacementState;
use crate::game::systems::debug::DebugState;
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::world::grid::{
    TargetHit, WorldBlocks, grid_to_world, raycast_blocks, raycast_edit_drag_grid,
};
use crate::game::world::rendering::BlockEntityIndex;
use crate::game::world::rendering::StructureBounds;
use crate::game::world::rendering::{
    AimFaceHighlight, FactoryDebugOverlay, HoverStructureBounds, WorldRenderAssets, block_data_at,
    block_face_highlight_transform, factory_debug_overlay_material, spawn_factory_debug_overlay,
};
use crate::shared::config::{ConfigSelectionMode, GameConfig};

/// 当前瞄准派生结果；内容变了才写入，消费者用 `is_changed()` 订阅
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct AimFocus {
    pub hit: Option<TargetHit>,
    pub block: Option<BlockData>,
    pub structure_id: Option<StructureId>,
    /// P 结构调试：瞄准工厂结构的共轴伸缩摘要
    pub deform_summary: Option<String>,
    /// 瞄准告示且有非空文本时的展示文案
    pub sign_label: Option<String>,
    /// 状态栏放置坐标：`hit.pos + hit.normal`（无瞄准时为 None）
    pub place_at: Option<IVec3>,
}

/// 从本帧命中结果生成状态栏、告示与调试共用的瞄准信息。
fn aim_focus(
    target: Option<TargetHit>,
    world: &WorldBlocks,
    structure_state: &StructureState,
    debug: &DebugState,
) -> AimFocus {
    let Some(hit) = target else { return default() };
    let block = block_data_at(world, hit.pos);
    let sign_label = block
        .filter(|b| b.kind == BlockKind::Sign)
        .and_then(|_| world.sign_settings(hit.pos).text)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    let structure_id = structure_state.id_at(hit.pos).filter(|id| !id.is_none());
    let deform_summary = structure_id
        .filter(|_| debug.factory_activity)
        .and_then(|id| {
            let structure = structure_state.get(id)?;
            if structure.kind != StructureKind::Factory || structure.deform_groups.is_empty() {
                return None;
            }
            let mut text = String::from("deform:");
            for group in &structure.deform_groups {
                text.push_str("\n  [");
                for (i, (body, forward)) in group.actions.iter().enumerate() {
                    if i > 0 {
                        text.push(' ');
                    }
                    let _ = write!(text, "{}{}", if *forward { '+' } else { '-' }, body.0);
                }
                text.push_str("] ->");
                for node in group.nodes.iter() {
                    let _ = write!(text, " {node}");
                }
            }
            Some(text)
        });
    AimFocus {
        hit: Some(hit),
        block,
        structure_id,
        deform_summary,
        sign_label,
        place_at: Some(hit.pos + hit.normal),
    }
}

/// 根据设置同步玩家相机 FOV
pub fn apply_fov(settings: Res<GameConfig>, mut cameras: Query<&mut Projection, With<FlyCamera>>) {
    if !settings.is_changed() {
        return;
    }

    for mut projection in &mut cameras {
        if let Projection::Perspective(perspective) = projection.as_mut() {
            perspective.fov = settings.fov_degrees.to_radians();
        }
    }
}

/// 更新准星目标、面高亮与悬停结构边界。
pub fn update_hover(
    mut placement: ResMut<PlacementState>,
    config: Res<GameConfig>,
    gate: GameplayPlayGate,
    debug: Res<DebugState>,
    camera: Query<&Transform, With<FlyCamera>>,
    world: Res<WorldBlocks>,
    structure_state: Res<StructureState>,
    mut hover_bounds: ResMut<HoverStructureBounds>,
    mut aim: ResMut<AimFocus>,
    mut aim_face: Query<
        (&mut Transform, &mut Visibility),
        (With<AimFaceHighlight>, Without<FlyCamera>),
    >,
) {
    let target = if gate.allows_active_play() {
        let Ok(camera) = camera.single() else { return };
        let (origin, dir) = (camera.translation, *camera.forward());
        let drag = if let Some(g) = &placement.edit_gesture {
            let mode = g.mode(&config);
            (!g.canceled && mode != ConfigSelectionMode::Point).then_some((
                g.start,
                mode,
                g.plane_normal,
            ))
        } else {
            placement.selection.drag.map(|d| {
                let mode = match config.place_selection_mode {
                    ConfigSelectionMode::Point => ConfigSelectionMode::Plane,
                    other => other,
                };
                (d.start, mode, d.plane_normal)
            })
        };
        if let Some((start, mode, normal)) = drag {
            raycast_edit_drag_grid(origin, dir, start, mode, normal).map(|pos| TargetHit {
                pos,
                normal: IVec3::ZERO,
            })
        } else {
            raycast_blocks(origin, dir, &world)
        }
    } else {
        None
    };
    if placement.target != target {
        placement.target = target;
    }
    if aim.hit != target || world.is_changed() || structure_state.is_changed() || debug.is_changed()
    {
        aim.set_if_neq(aim_focus(target, &world, &structure_state, &debug));
    }
    // 模拟时依然保留准星目标以便传送，只隐藏面高亮和编辑预览。
    let editing = gate.allows_world_edit();
    if let Ok((mut transform, mut visibility)) = aim_face.single_mut() {
        if let Some(hit) = target.filter(|_| editing) {
            transform.set_if_neq(block_face_highlight_transform(hit.pos, hit.normal));
            visibility.set_if_neq(Visibility::Visible);
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
    if !editing || placement.edit_gesture.is_some() {
        hover_bounds.bounds = None;
        return;
    }
    let bounds = aim.structure_id.and_then(|id| {
        let structure = structure_state.get(id)?;
        if structure.kind == StructureKind::Factory
            && (!debug.factory_activity || structure.is_anchored())
        {
            return None;
        }
        let bounds = structure.bounds?;
        Some(StructureBounds {
            kind: structure.kind,
            min: bounds.min,
            max: bounds.max,
        })
    });
    if hover_bounds.bounds != bounds {
        hover_bounds.bounds = bounds;
    }
}

/// 用 gizmos 绘制悬停结构包围盒
pub fn draw_hover_structure_bounds(bounds: Res<HoverStructureBounds>, mut gizmos: Gizmos) {
    let Some(bounds) = bounds.bounds else {
        return;
    };
    let min = bounds.min;
    let max = bounds.max;
    let center = (grid_to_world(min) + grid_to_world(max)) * 0.5;
    let size = (max - min + IVec3::ONE).as_vec3();
    let color = match bounds.kind {
        StructureKind::Material => Color::srgba(1.0, 1.0, 1.0, 0.95),
        StructureKind::Factory => Color::srgba(0.35, 1.0, 0.45, 0.95),
    };
    gizmos.cube(Transform::from_translation(center).with_scale(size), color);
}

/// P 键调试：只给鼠标指向的工厂结构挂活动/固定叠层
pub fn sync_factory_activity_debug_overlays(
    debug: Res<DebugState>,
    aim: Res<AimFocus>,
    world: Res<WorldBlocks>,
    structure_state: Res<StructureState>,
    render_assets: Option<Res<WorldRenderAssets>>,
    block_index: Res<BlockEntityIndex>,
    mut commands: Commands,
    overlays: Query<Entity, With<FactoryDebugOverlay>>,
    mut last: Local<Option<StructureId>>,
) {
    let aimed = aim
        .structure_id
        .filter(|_| debug.factory_activity && aim.block.is_some_and(|b| b.kind.is_factory()));
    if *last == aimed && !(aimed.is_some() && structure_state.is_changed()) {
        return;
    }

    for entity in &overlays {
        commands.entity(entity).despawn();
    }
    *last = aimed;

    let Some(id) = aimed else {
        return;
    };
    let Some(assets) = render_assets.as_ref() else {
        return;
    };
    let Some(positions) = structure_state.structure_positions(id) else {
        return;
    };
    for &pos in positions {
        let Some(block) = world.blocks().get(&pos) else {
            continue;
        };
        let Some(material) =
            factory_debug_overlay_material(assets, &structure_state, pos, block.kind)
        else {
            continue;
        };
        let Some(entity) = block_index.get_animatable(pos) else {
            continue;
        };
        commands.entity(entity).with_children(|parent| {
            spawn_factory_debug_overlay(parent, assets, material);
        });
    }
}
