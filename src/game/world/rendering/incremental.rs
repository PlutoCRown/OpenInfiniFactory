use bevy::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::game::blocks::BlockPresent;
use crate::game::blocks::{BlockData, BlockKind};
use crate::game::simulation::core::PresentationPhase;
use crate::game::world::animation::{
    AnimatedBlock, AnimationTiming, BlockAnimation, PusherAnimation, block_pose,
};
use crate::game::world::grid::{WorldBlocks, grid_to_world};
use crate::game::world::rendering::{
    BlockEntity, BlockEntityLayer, PortalFlashQueue, WorldRenderAssets, signal_neighbor_offsets,
    spawn_acceptance_sparks, spawn_break_debris, spawn_laser_beams, spawn_weld_bursts,
    spawn_weld_sparks, sync_scene_chunks_for_positions,
};
use oif_sim::simulation::core::TurnOutput;

use crate::game::world::rendering::connected_texture::queue_material_tiles;

use super::entity_index::BlockEntityIndex;
use super::scene_render::SceneRenderMut;
use super::spawn::{SpawnBlockOpts, WorldRenderPhase, spawn_block_model};

pub fn block_data_at(world: &WorldBlocks, pos: IVec3) -> Option<BlockData> {
    world
        .blocks()
        .get(&pos)
        .copied()
        .or_else(|| world.system_blocks().get(&pos).copied())
}

fn despawn_animatable_at(commands: &mut Commands, index: &mut BlockEntityIndex, pos: IVec3) {
    if let Some(entity) = index.remove_animatable(pos) {
        commands.entity(entity).despawn();
    }
}

/// 移动动画结束后再把实体瞬移到传送出口（本回合逻辑已在出口）
#[derive(Component)]
pub struct PendingTeleportSnap {
    from: IVec3,
    to: IVec3,
    block_id: crate::game::blocks::BlockId,
    delay: f32,
    elapsed: f32,
}

/// 每帧推进延迟传送瞬移，并触发传送口闪烁
pub fn apply_pending_teleport_snaps(
    time: Res<Time>,
    mut commands: Commands,
    mut index: ResMut<BlockEntityIndex>,
    after: Res<WorldBlocks>,
    mut portal_flash_queue: ResMut<PortalFlashQueue>,
    mut pending: Query<(Entity, &mut PendingTeleportSnap)>,
) {
    for (entity, mut snap) in &mut pending {
        snap.elapsed += time.delta_secs();
        if snap.elapsed < snap.delay {
            continue;
        }
        let from = snap.from;
        let to = snap.to;
        let block_id = snap.block_id;
        snap_teleport_entity(
            &mut commands,
            &mut index,
            &after,
            entity,
            from,
            to,
            block_id,
            &mut portal_flash_queue,
        );
        commands.entity(entity).remove::<PendingTeleportSnap>();
    }
}

fn snap_teleport_entity(
    commands: &mut Commands,
    index: &mut BlockEntityIndex,
    after: &WorldBlocks,
    entity: Entity,
    from: IVec3,
    to: IVec3,
    block_id: crate::game::blocks::BlockId,
    portal_flash_queue: &mut PortalFlashQueue,
) {
    index.unbind_animatable_entity(entity);
    if let Some(occupant) = index.get_animatable(to) {
        if occupant != entity {
            index.unbind_animatable_pos(to);
        }
    }
    index.insert(to, block_id, BlockEntityLayer::Animatable, entity);

    let rotation = after
        .blocks()
        .values()
        .find(|block| block.id == block_id)
        .map(|data| {
            if data.kind.is_directional()
                || data
                    .kind
                    .material_props()
                    .is_some_and(|props| props.is_stamp)
            {
                Quat::from_rotation_y(data.facing.yaw())
            } else {
                Quat::IDENTITY
            }
        })
        .unwrap_or(Quat::IDENTITY);
    let transform = Transform {
        translation: grid_to_world(to),
        rotation,
        scale: Vec3::ONE,
        ..Default::default()
    };
    if commands.get_entity(entity).is_ok() {
        commands.entity(entity).insert((
            BlockEntity {
                pos: to,
                id: block_id,
                layer: BlockEntityLayer::Animatable,
            },
            transform,
        ));
        commands.entity(entity).remove::<AnimatedBlock>();
    }
    portal_flash_queue.positions.push(from);
    portal_flash_queue.positions.push(to);
}

fn despawn_system_at(commands: &mut Commands, index: &mut BlockEntityIndex, pos: IVec3) {
    if let Some(entity) = index.remove_system(pos) {
        commands.entity(entity).despawn();
    }
}

fn despawn_scene_at(commands: &mut Commands, index: &mut BlockEntityIndex, pos: IVec3) {
    if let Some(entity) = index.remove_scene(pos) {
        commands.entity(entity).despawn();
    }
}

// 无连接件的工厂/材料实例可原地保留，避免对向移动时未动方块被刷新闪烁
fn can_preserve_animatable(data: BlockData) -> bool {
    // 材料子实体含装饰漆，BlockData 不变时也可能需重建
    if data.kind.is_material() {
        return false;
    }
    let behavior = data.kind.render_behavior(data.facing);
    behavior.wire_connector.is_none() && behavior.weld_connector.is_none()
}

fn needs_connectivity_refresh(data: BlockData) -> bool {
    if data.kind.is_factory() || data.kind.is_system_layer() || data.kind == BlockKind::Wire {
        return true;
    }
    let behavior = data.kind.render_behavior(data.facing);
    behavior.wire_connector.is_some() || behavior.weld_connector.is_some()
}

fn insert_connectivity_neighbors(world: &WorldBlocks, refresh: &mut HashSet<IVec3>, pos: IVec3) {
    for offset in signal_neighbor_offsets() {
        let neighbor = pos + offset;
        if world
            .blocks()
            .get(&neighbor)
            .is_some_and(|block| block.kind.is_material())
        {
            continue;
        }
        refresh.insert(neighbor);
    }
}

fn expand_wire_connectivity(world: &WorldBlocks, seeds: &HashSet<IVec3>, out: &mut HashSet<IVec3>) {
    let mut queue: VecDeque<IVec3> = seeds
        .iter()
        .filter(|&&pos| {
            world
                .blocks()
                .get(&pos)
                .is_some_and(|b| b.kind == BlockKind::Wire)
        })
        .copied()
        .collect();
    while let Some(pos) = queue.pop_front() {
        if !out.insert(pos) {
            continue;
        }
        for offset in signal_neighbor_offsets() {
            let neighbor = pos + offset;
            if world
                .blocks()
                .get(&neighbor)
                .is_some_and(|block| block.kind.is_material())
            {
                continue;
            }
            out.insert(neighbor);
            if world
                .blocks()
                .get(&neighbor)
                .is_some_and(|b| b.kind == BlockKind::Wire)
            {
                queue.push_back(neighbor);
            }
        }
    }
}

/// 焊接连接器邻格也要重建（焊点常在对角线外，仅扩一圈不够）
fn expand_weld_connectivity(world: &WorldBlocks, out: &mut HashSet<IVec3>) {
    let seeds: Vec<IVec3> = out.iter().copied().collect();
    for pos in seeds {
        let Some(data) = block_data_at(world, pos) else {
            continue;
        };
        if data
            .kind
            .render_behavior(data.facing)
            .weld_connector
            .is_none()
        {
            continue;
        }
        for offset in signal_neighbor_offsets() {
            out.insert(pos + offset);
        }
    }
}

fn expand_local_neighborhood(positions: &HashSet<IVec3>) -> HashSet<IVec3> {
    let mut expanded = HashSet::new();
    for &pos in positions {
        expanded.insert(pos);
        for offset in signal_neighbor_offsets() {
            expanded.insert(pos + offset);
        }
    }
    expanded
}

pub fn collect_edit_refresh_positions(
    world: &WorldBlocks,
    changed: &HashSet<IVec3>,
) -> HashSet<IVec3> {
    let mut refresh = expand_local_neighborhood(changed);
    expand_wire_connectivity(world, changed, &mut refresh);
    expand_weld_connectivity(world, &mut refresh);
    refresh
}

pub fn diff_block_positions(before: &WorldBlocks, after: &WorldBlocks) -> HashSet<IVec3> {
    let mut changed = HashSet::new();
    for pos in before
        .blocks()
        .keys()
        .chain(before.system_blocks().keys())
        .chain(after.blocks().keys())
        .chain(after.system_blocks().keys())
    {
        let blocks_changed = before.blocks().get(pos) != after.blocks().get(pos);
        let system_changed = before.system_blocks().get(pos) != after.system_blocks().get(pos);
        if blocks_changed || system_changed {
            changed.insert(*pos);
        }
    }
    changed
}

pub fn collect_sim_refresh_positions(
    before: &WorldBlocks,
    after: &WorldBlocks,
    output: &TurnOutput,
    changed: &HashSet<IVec3>,
) -> HashSet<IVec3> {
    let animated_destinations: HashSet<IVec3> = output.animations.keys().copied().collect();
    let mut refresh = HashSet::new();
    for &pos in changed {
        if after
            .blocks()
            .get(&pos)
            .is_some_and(|b| b.kind.is_material())
        {
            if !animated_destinations.contains(&pos) {
                refresh.insert(pos);
            }
            continue;
        }
        refresh.insert(pos);
        if let Some(data) = block_data_at(after, pos) {
            if needs_connectivity_refresh(data) {
                insert_connectivity_neighbors(after, &mut refresh, pos);
            }
        }
        if let Some(before_data) = block_data_at(before, pos) {
            if needs_connectivity_refresh(before_data) {
                insert_connectivity_neighbors(before, &mut refresh, pos);
            }
        }
    }
    expand_wire_connectivity(after, changed, &mut refresh);
    expand_weld_connectivity(after, &mut refresh);
    // 空头伸出/收回只改 PusherState 动画，世界格子不变；必须单独纳入刷新
    refresh.extend(output.pusher_animations.keys().copied());
    // 传送：源口/目标口都刷，瞬时挪完后清入口残影、对齐出口
    for &(from, to, _) in &output.teleport_flashes {
        refresh.insert(from);
        refresh.insert(to);
    }

    // 先找真正变色的材料；没有漆或漆没变时，不为整张世界创建身份映射。
    let repainted: HashSet<_> = before
        .material_paints()
        .keys()
        .chain(after.material_paints().keys())
        .filter(|face| before.material_paints().get(*face) != after.material_paints().get(*face))
        .map(|face| face.block)
        .collect();
    if !repainted.is_empty() {
        for (&pos, block) in after.blocks() {
            if repainted.contains(&block.id) {
                refresh.insert(pos);
            }
        }
    }
    refresh
}

pub fn collect_wire_power_refresh_positions(
    world: &WorldBlocks,
    powered_wires: &HashSet<IVec3>,
    previous_powered_wires: &HashSet<IVec3>,
) -> HashSet<IVec3> {
    let mut refresh = HashSet::new();
    for &pos in powered_wires.symmetric_difference(previous_powered_wires) {
        refresh.insert(pos);
        if world
            .blocks()
            .get(&pos)
            .is_some_and(|b| b.kind == BlockKind::Wire)
        {
            for offset in signal_neighbor_offsets() {
                refresh.insert(pos + offset);
            }
        }
    }
    refresh
}

/// 该格对场景合并 mesh 的贡献（AO/面剔除只认场景挡场景）
fn scene_mesh_contribution(world: &WorldBlocks, pos: IVec3) -> Option<BlockData> {
    world
        .blocks()
        .get(&pos)
        .copied()
        .filter(|block| block.kind.is_scene())
}

/// 收集需要重刷场景 chunk 的格子（仅场景块增删改）
fn collect_scene_mesh_dirty(
    before: Option<&WorldBlocks>,
    after: &WorldBlocks,
    candidates: &HashSet<IVec3>,
) -> HashSet<IVec3> {
    let mut dirty = HashSet::new();
    for &pos in candidates {
        match before {
            Some(before) => {
                if scene_mesh_contribution(before, pos) != scene_mesh_contribution(after, pos) {
                    dirty.insert(pos);
                }
            }
            // 编辑路径无 before：只用 changed 种子保守标脏（远小于 refresh 邻域）
            None => {
                dirty.insert(pos);
            }
        }
    }
    dirty
}

/// 刷新指定格的实体（场景 chunk 由调用方按 collect_scene_mesh_dirty 同步）
fn refresh_positions(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    index: &mut BlockEntityIndex,
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    phase: WorldRenderPhase,
    positions: &HashSet<IVec3>,
    skip: &HashSet<IVec3>,
    pusher_animations: &HashMap<IVec3, PusherAnimation>,
    edit_animations: &HashMap<IVec3, BlockAnimation>,
) {
    for &pos in positions {
        if skip.contains(&pos) {
            continue;
        }

        // blocks 层（工厂/材料/场景）
        match world.blocks().get(&pos).copied() {
            Some(data) if data.kind.is_scene() => {
                despawn_animatable_at(commands, index, pos);
            }
            Some(data) if data.kind.is_factory() || data.kind.is_material() => {
                let same_instance = index
                    .get_by_id(data.id)
                    .is_some_and(|entity| index.get_animatable(pos) == Some(entity));
                let pusher_anim = pusher_animations.get(&pos).copied();
                // 有伸出/收回过渡时不能原地保留，否则会丢推杆动画（与 apply_structure_animations 一致）
                let pusher_anim_dirty =
                    pusher_anim.is_some_and(|anim| anim.from_extension != anim.to_extension);
                if !(same_instance && can_preserve_animatable(data) && !pusher_anim_dirty) {
                    despawn_animatable_at(commands, index, pos);
                    spawn_block_model(
                        commands,
                        meshes,
                        assets,
                        world,
                        pos,
                        data,
                        SpawnBlockOpts {
                            animation: edit_animations
                                .get(&pos)
                                .copied()
                                .filter(|a| a.block_id == data.id),
                            pusher_animation: pusher_anim,
                            ..phase.options(assets, index, pos, data)
                        },
                    );
                }
            }
            Some(data) => {
                despawn_animatable_at(commands, index, pos);
                despawn_scene_at(commands, index, pos);
                spawn_block_model(
                    commands,
                    meshes,
                    assets,
                    world,
                    pos,
                    data,
                    phase.options(assets, index, pos, data),
                );
            }
            None => {
                despawn_animatable_at(commands, index, pos);
                despawn_scene_at(commands, index, pos);
            }
        }

        // 系统/虚拟层：与上者重叠，绝不参与工厂材料动画
        match world.system_blocks().get(&pos).copied() {
            Some(data) => {
                if index.get_system(pos).is_none() {
                    spawn_block_model(
                        commands,
                        meshes,
                        assets,
                        world,
                        pos,
                        data,
                        SpawnBlockOpts {
                            animation: edit_animations
                                .get(&pos)
                                .copied()
                                .filter(|a| a.block_id == data.id),
                            ..phase.options(assets, index, pos, data)
                        },
                    );
                }
            }
            None => {
                despawn_system_at(commands, index, pos);
            }
        }
    }
}

fn apply_structure_animations(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    index: &mut BlockEntityIndex,
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    phase: WorldRenderPhase,
    animations: &HashMap<IVec3, BlockAnimation>,
    pusher_animations: &HashMap<IVec3, PusherAnimation>,
    paint_changed_ids: &HashSet<crate::game::blocks::BlockId>,
    // 本回合已传到出口的源口 → 方块 id（仍要播进入源口的移动动画）
    teleported_from: &HashMap<IVec3, crate::game::blocks::BlockId>,
) -> HashSet<IVec3> {
    let mut handled = HashSet::new();
    // 本函数已排队销毁的实体：禁止再 insert（Bevy 0.19 对已 despawn 实体 insert 会 panic）
    let mut despawned = HashSet::new();

    // 先收集本回合所有可动画移动，避免 HashMap 迭代顺序导致「后到的目标格把先走的实体误删」
    let mut planned: Vec<(IVec3, BlockAnimation, BlockData, Option<Entity>)> = Vec::new();
    for (&pos, animation) in animations {
        let data = world.blocks().get(&pos).copied().or_else(|| {
            let id = *teleported_from.get(&pos)?;
            (animation.block_id == id)
                .then(|| {
                    world
                        .blocks()
                        .values()
                        .find(|block| block.id == id)
                        .copied()
                })
                .flatten()
        });
        let Some(data) = data else {
            continue;
        };
        if !(data.kind.is_factory() || data.kind.is_material()) {
            continue;
        }
        handled.insert(pos);
        handled.insert(animation.from_pos);
        let entity = index
            .get_by_id(animation.block_id)
            .or_else(|| index.get_animatable(animation.from_pos));
        planned.push((pos, *animation, data, entity));
    }

    let moving_entities: HashSet<Entity> = planned.iter().filter_map(|(_, _, _, e)| *e).collect();

    // 阶段 1：全部从旧格解绑（不销毁、不清 by_id）
    for (_, _, _, entity) in &planned {
        let Some(entity) = entity else {
            continue;
        };
        index.unbind_animatable_entity(*entity);
    }

    // 阶段 2：绑定到目标格并挂上动画
    for (pos, animation, data, entity) in planned {
        // 复用实体须仍有效，且本轮尚未排队销毁（验收销毁的占位格会走到这里）
        // 本回合漆刚变过：子节点需重建，不能只搬旧实体
        let paint_dirty = paint_changed_ids.contains(&animation.block_id);
        // 反推等：本体既平移又伸出，复用会丢掉子节点上的推杆动画，必须重建
        // 同拍双伸出时动画表可能只挂在 from/to 一侧，两侧都查
        let pusher_anim = pusher_animations
            .get(&pos)
            .or_else(|| pusher_animations.get(&animation.from_pos))
            .copied();
        let pusher_anim_dirty =
            pusher_anim.is_some_and(|anim| anim.from_extension != anim.to_extension);
        // 电线通电材质只在 spawn/refresh 时绑定；移动复用会带走旧暗材质，且 skip 掉功率刷新
        let wire_power_dirty = data.kind == BlockKind::Wire;
        let reuse = entity
            .filter(|entity| !despawned.contains(entity) && commands.get_entity(*entity).is_ok())
            .filter(|_| !paint_dirty && !pusher_anim_dirty && !wire_power_dirty);
        if let Some(entity) = reuse {
            if let Some(occupant) = index.get_animatable(pos) {
                if occupant != entity {
                    if moving_entities.contains(&occupant) {
                        // 对方也在本回合搬走，只解绑占位
                        index.unbind_animatable_pos(pos);
                    } else {
                        index.remove_entity(occupant);
                        despawned.insert(occupant);
                        commands.entity(occupant).despawn();
                    }
                }
            }
            index.insert(
                pos,
                animation.block_id,
                BlockEntityLayer::Animatable,
                entity,
            );
            let oriented_material = data.kind.is_material()
                && (assets.connected_texture(data.kind).is_some()
                    || assets.world_texture(data.kind).is_some());
            let animated = AnimatedBlock::new(animation, phase.timing(), |pos, facing| {
                block_pose(data, pos, facing, oriented_material)
            });
            let start = animated.transform();
            // try_insert：若同队列里已被销毁，只跳过，不 panic
            commands.entity(entity).try_insert((
                BlockEntity {
                    pos,
                    id: animation.block_id,
                    layer: BlockEntityLayer::Animatable,
                },
                animated,
                start,
            ));
            continue;
        }

        if let Some(entity) = entity {
            index.remove_entity(entity);
            despawned.insert(entity);
            // 不复用时必须销毁旧实体，否则会在沿途留下可瞄准的残影
            if commands.get_entity(entity).is_ok() {
                commands.entity(entity).despawn();
            }
        }

        // 找不到原实体时才新建；不要误删其它正在移动的实体
        if let Some(occupant) = index.get_animatable(pos) {
            if !moving_entities.contains(&occupant) {
                index.remove_entity(occupant);
                despawned.insert(occupant);
                commands.entity(occupant).despawn();
            } else {
                index.unbind_animatable_pos(pos);
            }
        }
        spawn_block_model(
            commands,
            meshes,
            assets,
            world,
            pos,
            data,
            SpawnBlockOpts {
                animation: Some(animation),
                pusher_animation: pusher_anim,
                ..phase.options(assets, index, pos, data)
            },
        );
    }
    handled
}

pub fn refresh_edit_changes(
    scene: &mut SceneRenderMut,
    world: &WorldBlocks,
    changed: &HashSet<IVec3>,
) {
    refresh_animated_edit(scene, world, changed, &HashMap::new());
}

/// 刷新编辑格及其邻接实体，仅向本次转向的方块安装动画。
pub(crate) fn refresh_animated_edit(
    scene: &mut SceneRenderMut,
    world: &WorldBlocks,
    changed: &HashSet<IVec3>,
    animations: &HashMap<IVec3, BlockAnimation>,
) {
    let SceneRenderMut {
        commands,
        meshes,
        render_assets: assets,
        block_index: index,
        scene_chunks,
    } = scene;
    let refresh = collect_edit_refresh_positions(world, changed);
    // 编辑常只改 block_settings（材料预览等），BlockData 不变；
    // refresh_positions 对已存在的系统实体会跳过，这里先拆掉再重建。
    for &pos in &refresh {
        if world.system_blocks().contains_key(&pos) {
            despawn_system_at(commands, index, pos);
        }
        // 编辑格即使沿用同一方块 ID，也可能已更换变体或朝向。
        if changed.contains(&pos)
            || world
                .blocks()
                .get(&pos)
                .is_some_and(|block| block.kind == BlockKind::Sign)
        {
            despawn_animatable_at(commands, index, pos);
        }
    }
    refresh_positions(
        commands,
        meshes,
        index,
        world,
        assets,
        WorldRenderPhase::Editing,
        &refresh,
        &HashSet::new(),
        &HashMap::new(),
        animations,
    );
    if assets.has_connected_materials() {
        queue_material_tiles(commands, changed.iter().copied());
    }
    // 编辑无 before：只对 changed 种子标脏，避免 refresh 邻域拖脏整片地形
    let scene_dirty = collect_scene_mesh_dirty(None, world, changed);
    if !scene_dirty.is_empty() {
        sync_scene_chunks_for_positions(commands, meshes, world, assets, scene_chunks, scene_dirty);
    }
}

/// 将一回合模拟输出增量应用到场景实体
pub fn apply_turn_output(
    before: &WorldBlocks,
    after: &WorldBlocks,
    output: &TurnOutput,
    previous_powered_wires: &HashSet<IVec3>,
    animation_duration: f32,
    scene: &mut SceneRenderMut,
    stats: &mut crate::game::simulation::stats::SimulationStepStats,
    portal_flash_queue: &mut PortalFlashQueue,
) {
    let SceneRenderMut {
        commands,
        meshes,
        render_assets: assets,
        block_index: index,
        scene_chunks,
    } = scene;

    let render_start = bevy::platform::time::Instant::now();
    let mut mark = render_start;
    let elapsed_ms = |from: bevy::platform::time::Instant| from.elapsed().as_secs_f64() * 1000.0;

    let phase = WorldRenderPhase::Simulating {
        timing: AnimationTiming::simulation(animation_duration),
        powered_wires: &output.powered_wires,
    };
    // DTO → 放映动画：时长只在放映时按当前倍速填写
    let animations: HashMap<_, BlockAnimation> = output
        .animations
        .iter()
        .map(|(&pos, motion)| (pos, BlockAnimation::from(*motion)))
        .collect();
    let pusher_animations: HashMap<_, PusherAnimation> = output
        .pusher_animations
        .iter()
        .map(|(&pos, motion)| {
            let mut animation = PusherAnimation::from(*motion);
            if animation.from_extension != animation.to_extension {
                animation.duration = Some(animation_duration);
            }
            (pos, animation)
        })
        .collect();
    let paint_changed_ids: HashSet<crate::game::blocks::BlockId> = before
        .material_paints()
        .keys()
        .chain(after.material_paints().keys())
        .filter(|face| before.material_paints().get(face) != after.material_paints().get(face))
        .map(|face| face.block)
        .collect();
    let teleported_from: HashMap<IVec3, crate::game::blocks::BlockId> = output
        .teleport_flashes
        .iter()
        .map(|&(from, _, id)| (from, id))
        .collect();
    let animated = apply_structure_animations(
        commands,
        meshes,
        index,
        after,
        assets,
        phase,
        &animations,
        &pusher_animations,
        &paint_changed_ids,
        &teleported_from,
    );
    stats.render_anim_ms = elapsed_ms(mark);
    mark = bevy::platform::time::Instant::now();

    // 有「进入源口」动画则等播完再瞬移出口；否则立刻到位（本回合逻辑已在出口）
    let mut skip = animated;
    let mut deferred_exit_ids = HashSet::new();
    for &(from, to, block_id) in &output.teleport_flashes {
        let has_enter_anim = animations
            .get(&from)
            .is_some_and(|animation| animation.block_id == block_id);
        let delay = if has_enter_anim && animation_duration > 0.0 {
            animation_duration
        } else {
            0.0
        };
        let Some(entity) = index
            .get_by_id(block_id)
            .or_else(|| index.get_animatable(from))
        else {
            continue;
        };
        if delay <= 0.0 {
            snap_teleport_entity(
                commands,
                index,
                after,
                entity,
                from,
                to,
                block_id,
                portal_flash_queue,
            );
            continue;
        }
        skip.insert(from);
        skip.insert(to);
        deferred_exit_ids.insert(block_id);
        if commands.get_entity(entity).is_ok() {
            commands.entity(entity).insert(PendingTeleportSnap {
                from,
                to,
                block_id,
                delay,
                elapsed: 0.0,
            });
        }
    }
    stats.render_teleport_ms = elapsed_ms(mark);
    mark = bevy::platform::time::Instant::now();

    let changed = diff_block_positions(before, after);
    if assets.has_connected_materials() {
        let affects_connections = |pos| {
            [before, after].into_iter().any(|world| {
                world.blocks().get(&pos).is_some_and(|block| {
                    (block.kind.is_material() && assets.connected_texture(block.kind).is_some())
                        || assets.scene_occludes_faces(block.kind)
                })
            })
        };
        queue_material_tiles(
            commands,
            changed
                .iter()
                .copied()
                .filter(|&pos| affects_connections(pos)),
        );
    }
    let mut refresh = collect_sim_refresh_positions(before, after, output, &changed);
    refresh.extend(collect_wire_power_refresh_positions(
        after,
        &output.powered_wires,
        previous_powered_wires,
    ));
    stats.render_collect_ms = elapsed_ms(mark);
    mark = bevy::platform::time::Instant::now();

    refresh_positions(
        commands,
        meshes,
        index,
        after,
        assets,
        phase,
        &refresh,
        &skip,
        &pusher_animations,
        &HashMap::new(),
    );
    stats.render_refresh_ms = elapsed_ms(mark);
    mark = bevy::platform::time::Instant::now();

    // 仅场景块增删改才刷合并 mesh；工厂/电线/材料不影响场景 AO
    let scene_dirty = collect_scene_mesh_dirty(Some(before), after, &changed);
    if !scene_dirty.is_empty() {
        sync_scene_chunks_for_positions(commands, meshes, after, assets, scene_chunks, scene_dirty);
    }
    stats.render_scene_ms = elapsed_ms(mark);
    mark = bevy::platform::time::Instant::now();

    for (&pos, data) in after.blocks() {
        if !data.kind.is_material() || index.get_animatable(pos).is_some() {
            continue;
        }
        // 延迟瞬移期间出口逻辑已有块，实体仍在源口动画中，禁止在出口重生
        if deferred_exit_ids.contains(&data.id) {
            continue;
        }
        spawn_block_model(
            commands,
            meshes,
            assets,
            after,
            pos,
            *data,
            SpawnBlockOpts {
                pusher_animation: pusher_animations.get(&pos).copied(),
                ..phase.options(assets, index, pos, *data)
            },
        );
    }
    for (&pos, data) in after.system_blocks() {
        if index.get_system(pos).is_some() {
            continue;
        }
        spawn_block_model(
            commands,
            meshes,
            assets,
            after,
            pos,
            *data,
            phase.options(assets, index, pos, *data),
        );
    }
    stats.render_fill_ms = elapsed_ms(mark);
    mark = bevy::platform::time::Instant::now();

    let weld_delay = output.presentation_delay(PresentationPhase::AfterMotion, animation_duration);
    spawn_weld_bursts(commands, assets, &output.weld_sparks, weld_delay);
    spawn_weld_sparks(commands, assets, &output.behavior_sparks, 0.0);
    spawn_break_debris(commands, assets, after, &output.break_debris);
    spawn_laser_beams(commands, assets, &output.laser_beams, animation_duration);
    spawn_acceptance_sparks(commands, assets, &output.acceptance_sparks);
    stats.render_fx_ms = elapsed_ms(mark);

    stats.render_rebuild_ms = elapsed_ms(render_start);
    stats.total_ms += stats.render_rebuild_ms;
}
