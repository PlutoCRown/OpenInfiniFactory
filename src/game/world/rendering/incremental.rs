use bevy::prelude::*;
use oif_sim::world::direction::FACE_NORMALS;
use std::collections::{HashMap, HashSet};

use super::{BlockEntityLayer, PortalFlashQueue, fx::spawn_turn_effects, spawn::connectors};
use crate::game::blocks::{BlockData, BlockId, BlockKind};
use crate::game::simulation::motion::PusherMotion;
use crate::game::world::animation::{
    AnimatedBlock, AnimationTiming, BlockAnimation, Fracture, Tween, block_pose,
};
use crate::game::world::grid::{WorldBlocks, grid_to_world};
use oif_sim::simulation::core::TurnOutput;

use crate::game::world::rendering::connected_texture::queue_material_tiles;

use super::entity_index::BlockEntityIndex;
use super::scene_render::{SceneRenderMut, SimulationVisuals, VisualFrame};
use super::spawn::{SpawnBlockOpts, SpawnMode, spawn_block_model};

/// 优先读取实体层，空格再查系统层。
pub fn block_data_at(world: &WorldBlocks, pos: IVec3) -> Option<BlockData> {
    world
        .blocks()
        .get(&pos)
        .copied()
        .or_else(|| world.system_blocks().get(&pos).copied())
}

/// 移动动画结束后再把实体瞬移到传送出口（本回合逻辑已在出口）
pub(crate) type PendingTeleportSnap = Tween<Teleport>;

/// 传送两端和需要保留的方块身份。
pub(crate) struct Teleport {
    from: IVec3,
    to: IVec3,
    block_id: BlockId,
}

/// 每帧推进延迟传送瞬移，并触发传送口闪烁
pub(super) fn apply_pending_teleport_snaps(
    time: Res<Time>,
    mut commands: Commands,
    mut index: ResMut<BlockEntityIndex>,
    after: Res<WorldBlocks>,
    mut portal_flash_queue: ResMut<PortalFlashQueue>,
    mut pending: Query<(Entity, &mut PendingTeleportSnap)>,
) {
    for (entity, mut snap) in &mut pending {
        if !snap.tick(time.delta_secs()) {
            continue;
        }
        snap.path.apply(
            &mut commands,
            &mut index,
            &after,
            entity,
            &mut portal_flash_queue,
        );
    }
}

impl Teleport {
    /// 到达传送出口时更新实体索引、朝向与两端闪光。
    pub(crate) fn apply(
        &self,
        commands: &mut Commands,
        index: &mut BlockEntityIndex,
        after: &WorldBlocks,
        entity: Entity,
        flashes: &mut PortalFlashQueue,
    ) {
        let Self {
            from,
            to,
            block_id: id,
        } = *self;
        // 出口原有模型可能还在移动，解除占格但保留身份登记。
        index.unbind_animatable_pos(to);
        let binding = index.bind(to, id, BlockEntityLayer::Animatable, entity);
        let mut pose = Transform::from_translation(grid_to_world(to));
        if let Some(data) = teleported_block(after, to, id) {
            pose.rotation = block_pose(data, to, data.facing, false).rotation;
        }
        if let Ok(mut target) = commands.get_entity(entity) {
            target
                .insert((binding, pose))
                .remove::<(AnimatedBlock, PendingTeleportSnap)>();
        }
        flashes.positions.extend([from, to]);
    }
}

/// 优先读取出口，传送后又发生重力移动时再按身份查找。
fn teleported_block(world: &WorldBlocks, to: IVec3, id: BlockId) -> Option<BlockData> {
    let blocks = world.blocks();
    blocks
        .get(&to)
        .filter(|b| b.id == id)
        .or_else(|| blocks.values().find(|b| b.id == id))
        .copied()
}

/// 伸缩动画挂在子部件上，推杆长度变化时不能只移动根实体。
fn pusher_changed(motion: Option<&PusherMotion>) -> bool {
    motion.is_some_and(|a| a.from_extension != a.to_extension)
}

/// 取六向邻格，编辑、信号和焊接刷新都使用同一组偏移。
fn neighbors(pos: IVec3) -> [IVec3; 6] {
    FACE_NORMALS.map(|offset| pos + offset)
}

/// 编辑和回合共用一圈焊接扩展。只检查原始候选格，不递归沿焊点传播。
fn mark_for_refresh(world: &WorldBlocks, refresh: &mut HashSet<IVec3>, pos: IVec3) {
    refresh.insert(pos);
    if block_data_at(world, pos)
        .and_then(connectors)
        .is_some_and(|c| c.weld_connector.is_some())
    {
        refresh.extend(neighbors(pos));
    }
}

/// 只比较一次已有记录的值，再补新增项。实体层、系统层和材料附件共享这条差异规则。
fn changed_keys<'a, K: Copy + Eq + std::hash::Hash, V: PartialEq>(
    old: &'a HashMap<K, V>,
    new: &'a HashMap<K, V>,
) -> impl Iterator<Item = K> + 'a {
    let changed = old
        .iter()
        .filter_map(move |(&key, value)| (new.get(&key) != Some(value)).then_some(key));
    changed.chain(
        new.keys()
            .copied()
            .filter(move |key| !old.contains_key(key)),
    )
}

/// 汇总运动、传送、喷漆与电线通断造成的邻接变化。
fn collect_sim_refresh_positions(
    before: &WorldBlocks,
    after: &WorldBlocks,
    output: &TurnOutput,
    changed: &[IVec3],
    attachments: &HashSet<BlockId>,
    previous_powered_wires: &HashSet<IVec3>,
) -> HashSet<IVec3> {
    let mut refresh = HashSet::new();
    let mut mark = |pos| mark_for_refresh(after, &mut refresh, pos);
    for pos in changed
        .iter()
        .copied()
        .chain(changed_keys(before.system_blocks(), after.system_blocks()))
    {
        if after
            .blocks()
            .get(&pos)
            .is_some_and(|b| b.kind.is_material())
        {
            if !output.animations.contains_key(&pos) {
                mark(pos);
            }
            continue;
        }
        mark(pos);
        // 两个时刻都要检查，拆走最后一个连接器也会影响邻格。
        for world in [before, after] {
            let Some(data) = block_data_at(world, pos) else {
                continue;
            };
            if data.kind.is_factory() || data.kind.is_system_layer() || connectors(data).is_some() {
                neighbors(pos)
                    .into_iter()
                    .filter(|p| !world.blocks().get(p).is_some_and(|b| b.kind.is_material()))
                    .for_each(&mut mark);
            }
        }
    }
    // 空头伸出/收回只改 PusherState 动画，世界格子不变；必须单独纳入刷新
    refresh.extend(output.pusher_animations.keys().copied());
    // 传送：源口/目标口都刷，瞬时挪完后清入口残影、对齐出口
    for &(from, to, _) in &output.teleport_flashes {
        refresh.insert(from);
        refresh.insert(to);
    }

    if !attachments.is_empty() {
        refresh.extend(
            after
                .blocks()
                .iter()
                .filter_map(|(&pos, b)| attachments.contains(&b.id).then_some(pos)),
        );
    }
    for &pos in output
        .powered_wires
        .symmetric_difference(previous_powered_wires)
    {
        refresh.insert(pos);
        if after
            .blocks()
            .get(&pos)
            .is_some_and(|b| b.kind == BlockKind::Wire)
        {
            refresh.extend(neighbors(pos));
        }
    }
    refresh
}

/// 编辑只有修改格。模拟有前后快照，可按材质与场景遮挡规则进一步收窄脏区。
fn sync_changed_meshes(
    scene: &mut SceneRenderMut,
    world: &WorldBlocks,
    before: Option<&WorldBlocks>,
    changed: impl Iterator<Item = IVec3> + Clone,
) {
    let kinds = |pos| {
        before
            .into_iter()
            .chain([world])
            .filter_map(move |w| w.blocks().get(&pos).map(|block| block.kind))
    };
    let assets = scene.render_assets;
    if assets.has_connected_materials() {
        queue_material_tiles(
            scene.commands,
            changed.clone().filter(|&pos| {
                before.is_none()
                    || kinds(pos).any(|kind| {
                        (kind.is_material() && assets.connected_texture(kind).is_some())
                            || assets.scene_occludes_faces(kind)
                    })
            }),
        );
    }
    scene.sync_chunks(
        world,
        changed.filter(|&pos| before.is_none() || kinds(pos).any(BlockKind::is_scene)),
    );
}

/// 编辑与模拟按相同分层刷新；编辑会强制更新设置变化的系统实体。
fn refresh_positions(
    scene: &mut SceneRenderMut,
    frame: VisualFrame,
    positions: impl IntoIterator<Item = IVec3>,
) {
    let world = frame.world;
    for pos in positions {
        let block = world.blocks().get(&pos).copied();
        // 漆面、线臂和焊缝依赖邻接或附着数据，只有不带这些部件的工厂可以保留。
        let preserve = block.is_some_and(|data| {
            let index = &scene.block_index;
            data.kind.is_factory()
                && !pusher_changed(frame.pusher(pos))
                && connectors(data).is_none()
                && index
                    .get_by_id(data.id)
                    .is_some_and(|entity| index.get_animatable(pos) == Some(entity))
        });
        if !preserve {
            scene.despawn_at(BlockEntityLayer::Animatable, pos);
            if block.is_none_or(|b| {
                !b.kind.is_scene()
                    && BlockEntityLayer::from_kind(b.kind) != BlockEntityLayer::Animatable
            }) {
                scene.despawn_at(BlockEntityLayer::Scene, pos);
            }
            if let Some(data) = block.filter(|b| !b.kind.is_scene()) {
                frame.spawn(scene, pos, data);
            }
        }
        // 系统和工厂可以占用同一格，刷新其中一层时不能丢掉另一层。
        let system = world.system_blocks().get(&pos).copied();
        if frame.simulation.is_none() || system.is_none() {
            scene.despawn_at(BlockEntityLayer::System, pos);
        }
        if let Some(data) = system
            && scene.block_index.get_system(pos).is_none()
        {
            frame.spawn(scene, pos, data);
        }
    }
}

/// 先解绑待破坏材料，后续占用同一格的模型可以独立运动。
fn animate_fractures(
    scene: &mut SceneRenderMut,
    before: &WorldBlocks,
    fractures: &[Fracture],
    duration: f32,
) {
    for &fracture in fractures {
        let pos = fracture.event.pos;
        let data = fracture.event.block;
        // 印花本来是子节点，没有可独立复用的材料实体。
        let reuse = if data.kind.is_material() {
            scene.block_index.get_by_id(data.id)
        } else {
            None
        };
        if let Some(entity) = reuse {
            scene.block_index.remove_entity(entity);
        }
        let animation = fracture
            .motion
            .map(BlockAnimation::from)
            .unwrap_or(BlockAnimation {
                block_id: data.id,
                from_pos: pos,
                to_pos: pos,
                from_facing: data.facing,
                to_facing: data.facing,
                kind: crate::game::world::animation::BlockAnimationKind::Move,
                duration: None,
                progress: None,
            });
        let entity = spawn_block_model(
            scene.commands,
            scene.meshes,
            scene.render_assets,
            before,
            pos,
            data,
            SpawnBlockOpts {
                material: scene.render_assets.block_material(data.kind),
                animation: Some(animation),
                pusher_animation: None,
                timing: AnimationTiming::simulation(duration),
                mode: SpawnMode::Cut { reuse },
            },
        );
        // 先退出共面剔除，读取完整的原始纹理布局。
        scene
            .commands
            .entity(entity)
            .remove::<super::JoiningBlock>()
            .try_insert(fracture);
    }
}

/// 先解绑全部移动实体，再按目标位置复用或重建模型，保证对向移动不互相覆盖。
fn apply_structure_animations(
    scene: &mut SceneRenderMut,
    frame: VisualFrame,
    output: &TurnOutput,
    attachments: &HashSet<BlockId>,
    refresh: &mut HashSet<IVec3>,
) {
    let world = frame.world;
    let index = &mut *scene.block_index;
    let teleported_from: HashMap<_, _> = output
        .teleport_flashes
        .iter()
        .map(|&(from, to, id)| (from, (to, id)))
        .collect();
    // 同回合已排队销毁的实体不能再次挂载动画。
    let mut despawned = HashSet::new();

    // 先收集本回合所有可动画移动，避免 HashMap 迭代顺序导致「后到的目标格把先走的实体误删」
    let mut planned = Vec::with_capacity(output.animations.len());
    for (&pos, motion) in &output.animations {
        // 切割腾出的格子可能已被传送出口占用，只接管本次运动的身份。
        let data = world
            .blocks()
            .get(&pos)
            .copied()
            .filter(|b| b.id == motion.block_id)
            .or_else(|| {
                let &(to, id) = teleported_from
                    .get(&pos)
                    .filter(|(_, id)| motion.block_id == *id)?;
                teleported_block(world, to, id)
            });
        let Some(data) =
            data.filter(|b| BlockEntityLayer::from_kind(b.kind) == BlockEntityLayer::Animatable)
        else {
            continue;
        };
        // 运动接管两端的更新，直接从候选集合移除，避免另建跳过名单。
        refresh.remove(&pos);
        refresh.remove(&motion.from_pos);
        let entity = index.moving_entity(motion.block_id, motion.from_pos);
        planned.push((pos, motion, data, entity));
    }

    // 先统一释放源格。目标位置是动画表的唯一键，之后该格剩下的占用一定是静止模型。
    for &(_, _, _, entity) in &planned {
        if let Some(entity) = entity {
            index.unbind(entity);
        }
    }

    // 阶段 2：绑定到目标格并挂上动画
    for (pos, animation, data, entity) in planned {
        // 反推时任一端都可能登记伸缩，漆面或电线功率变化也须重建子部件。
        let pusher = frame
            .pusher(pos)
            .or_else(|| frame.pusher(animation.from_pos));
        let reuse = entity.filter(|e| {
            !attachments.contains(&animation.block_id)
                && !pusher_changed(pusher)
                && data.kind != BlockKind::Wire
                && !despawned.contains(e)
                && scene.commands.get_entity(*e).is_ok()
        });
        if let Some(old) = entity.filter(|_| reuse.is_none()) {
            scene.block_index.remove_entity(old);
            if despawned.insert(old)
                && let Ok(mut target) = scene.commands.get_entity(old)
            {
                target.despawn();
            }
        }
        scene.despawn_at(BlockEntityLayer::Animatable, pos);
        frame.spawn_or_sync_block_visual(
            scene,
            pos,
            data,
            Some((*animation).into()),
            pusher.copied(),
            reuse,
        );
    }
}

/// 无旋转动画时直接刷新编辑涉及的区域。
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
    let mut refresh = HashSet::new();
    for &pos in changed {
        mark_for_refresh(world, &mut refresh, pos);
        for neighbor in neighbors(pos) {
            mark_for_refresh(world, &mut refresh, neighbor);
        }
    }
    let frame = VisualFrame::editing(world, animations);
    // 必须先拆掉全部源格再生成目标格，否则交叉移动会覆盖按 ID 反查的旧实体。
    for &pos in &refresh {
        if changed.contains(&pos)
            || world
                .blocks()
                .get(&pos)
                .is_some_and(|b| b.kind == BlockKind::Sign)
        {
            scene.despawn_at(BlockEntityLayer::Animatable, pos);
        }
    }
    // 对角选片及邻面遮挡可跨三个坐标轴，只补刷常规刷新范围外的验收模型。
    if scene.render_assets.has_connected_materials()
        && !world.stored_acceptor_structures().is_empty()
    {
        let mut goals = HashSet::new();
        for &pos in changed {
            for neighbor in super::scene_mesh::cells(pos - IVec3::ONE, pos + IVec3::ONE) {
                if !refresh.contains(&neighbor)
                    && let Some(&data) = world.system_blocks().get(&neighbor)
                    && data.kind == BlockKind::Goal
                    && goals.insert(neighbor)
                {
                    scene.despawn_at(BlockEntityLayer::System, neighbor);
                    frame.spawn(scene, neighbor, data);
                }
            }
        }
    }
    refresh_positions(scene, frame, refresh);
    sync_changed_meshes(scene, world, None, changed.iter().copied());
}

/// 将一回合模拟输出增量应用到场景实体
pub(crate) fn apply_turn_output(
    before: &WorldBlocks,
    after: &WorldBlocks,
    output: &TurnOutput,
    previous_powered_wires: &HashSet<IVec3>,
    animation_duration: f32,
    scene: &mut SceneRenderMut,
    stats: &mut crate::game::simulation::stats::SimulationStepStats,
    portal_flash_queue: &mut PortalFlashQueue,
) -> Vec<Fracture> {
    let assets = scene.render_assets;
    let render_start = bevy::platform::time::Instant::now();
    let mut mark = render_start;
    let mut lap_ms = || {
        let now = bevy::platform::time::Instant::now();
        let elapsed = now.duration_since(mark).as_secs_f64() * 1000.0;
        mark = now;
        elapsed
    };

    // 附件按材料身份单独变化，即使方块没有移动，也必须刷新其子节点。
    let attachments: HashSet<_> = changed_keys(before.material_paints(), after.material_paints())
        .chain(changed_keys(
            before.material_stamps(),
            after.material_stamps(),
        ))
        .map(|face| face.block)
        .collect();
    // 两类网格只受实体层影响，系统层变化仅参与模型刷新。
    let changed: Vec<_> = changed_keys(before.blocks(), after.blocks()).collect();
    let mut refresh = collect_sim_refresh_positions(
        before,
        after,
        output,
        &changed,
        &attachments,
        previous_powered_wires,
    );
    stats.render_collect_ms = lap_ms();
    let frame = VisualFrame {
        world: after,
        animations: &HashMap::new(),
        simulation: Some(SimulationVisuals {
            timing: AnimationTiming::simulation(animation_duration),
            powered_wires: &output.powered_wires,
            pushers: &output.pusher_animations,
        }),
    };
    let fractures: Vec<_> = output
        .break_debris
        .iter()
        .map(|&event| Fracture::new(event, output))
        .collect();
    animate_fractures(scene, before, &fractures, animation_duration);
    apply_structure_animations(scene, frame, output, &attachments, &mut refresh);
    stats.render_anim_ms = lap_ms();

    // 有「进入源口」动画则等播完再瞬移出口；否则立刻到位（本回合逻辑已在出口）
    let mut deferred_exit_ids = HashSet::new();
    for &(from, to, block_id) in &output.teleport_flashes {
        let has_enter_anim = output
            .animations
            .get(&from)
            .is_some_and(|animation| animation.block_id == block_id);
        let index = &mut *scene.block_index;
        let Some(entity) = index.moving_entity(block_id, from) else {
            continue;
        };
        let snap = Teleport { from, to, block_id };
        if has_enter_anim && animation_duration > 0.0 {
            refresh.remove(&from);
            refresh.remove(&to);
            deferred_exit_ids.insert(block_id);
            if let Ok(mut target) = scene.commands.get_entity(entity) {
                target.insert(Tween::linear(snap, animation_duration, 0.0));
            }
        } else {
            snap.apply(scene.commands, index, after, entity, portal_flash_queue);
        }
    }
    stats.render_teleport_ms = lap_ms();

    refresh_positions(scene, frame, refresh);
    stats.render_refresh_ms = lap_ms();

    sync_changed_meshes(scene, after, Some(before), changed.iter().copied());
    stats.render_scene_ms = lap_ms();

    // 瞬移出口在移动动画结束前禁止重生，系统层的占位与材料层互不影响。
    for (&pos, &data) in after.blocks() {
        if data.kind.is_material()
            && scene.block_index.get_animatable(pos).is_none()
            && !deferred_exit_ids.contains(&data.id)
        {
            frame.spawn(scene, pos, data);
        }
    }
    for (&pos, &data) in after.system_blocks() {
        if scene.block_index.get_system(pos).is_none() {
            frame.spawn(scene, pos, data);
        }
    }
    stats.render_fill_ms = lap_ms();

    if !output.acceptance_sparks.is_empty() {
        // 只有成功移除材料的结构播放扫光，和验收音效同帧开始。
        let accepted: HashSet<_> = output
            .acceptance_sparks
            .iter()
            .map(|item| item.pos)
            .collect();
        for group in after.stored_acceptor_structures() {
            if let Some(&pos) = group.positions.first()
                && accepted.contains(&pos)
                && let Some(entity) = scene.block_index.get_system(pos)
            {
                scene
                    .commands
                    .entity(entity)
                    .insert(super::goal_ghost::AcceptanceSweep::new(
                        &group.positions,
                        animation_duration,
                    ));
            }
        }
    }
    spawn_turn_effects(scene.commands, assets, output, animation_duration);
    stats.render_fx_ms = lap_ms();

    stats.render_rebuild_ms = render_start.elapsed().as_secs_f64() * 1000.0;
    stats.total_ms += stats.render_rebuild_ms;
    fractures
}
