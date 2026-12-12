use glam::IVec3;
use std::collections::HashSet;

use crate::blocks::{
    AcceptorId, BlockData, BlockId, BlockKind, MaterialDestroyer, MaterialLabeler,
    MaterialProcessor, SignalBehavior, stamp_def,
};

use crate::world::grid::{ConverterMode, GeneratorMode, MaterialFace, WorldBlocks};

use super::core::TurnOutput;
use super::mirror;
use super::pending::{PendingDestroyReason, PendingTurnEffects};
use super::structure_state::{MaterialGraph, StructureState};
use crate::world::direction::FACE_NORMALS;

/// 光束的终止原因，表现层据此区分镜面与实体遮挡。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaserBeamStop {
    Open,
    Mirror,
    Solid,
}

/// 一段光束的起点、方向、射程和停止位置类型。
#[derive(Clone, Copy)]
pub struct LaserBeam {
    pub pos: IVec3,
    pub direction: IVec3,
    pub range: i32,
    pub stop: LaserBeamStop,
    /// 镜子/分光镜反射光从方块中心发出；激光器从出射面发出
    pub emits_from_center: bool,
}

/// 钻头/激光/验收毁掉的材料：位置 + 种类（表现层采样纹理）
#[derive(Clone, Copy, Debug)]
pub struct BreakDebris {
    pub pos: IVec3,
    pub kind: BlockKind,
}

/// 按原有顺序处理移动后的材料设备，生成判定必须晚于转换和验收。
pub(super) fn finish_turn(
    world: &mut WorldBlocks,
    pending: &mut PendingTurnEffects,
    structures: &mut StructureState,
    laser_devices: &HashSet<IVec3>,
    output: &mut TurnOutput,
) {
    let had_materials = world.material_count > 0;
    if had_materials || !laser_devices.is_empty() {
        run_destroyers(world, laser_devices, Some(&mut *pending), output);
    }
    let next = output.turn + 1;
    if !had_materials {
        pending.schedule_generation(world, next, &HashSet::new());
        return;
    }

    let devices = MaterialDevices::collect(world);
    if !world.system_blocks.is_empty() {
        output.teleport_flashes = teleport_materials(world, devices.portals);
        convert_materials(world, devices.converters);
    }
    let accepted = accept_materials(world, structures, pending, output.turn);
    pending.queue_generated(
        next,
        generation_for(world, next, &accepted, devices.sources),
    );
    output.weld_sparks = weld_materials(world, devices.weld_points);
    output.roller_strokes = label_materials(world, pending, next);
    structures.refresh_material_structures(world);
}

/// 系统层只扫描一次，各设备保留原有遍历顺序，按阶段执行。
#[derive(Default)]
struct MaterialDevices {
    portals: Vec<IVec3>,
    converters: Vec<IVec3>,
    weld_points: Vec<IVec3>,
    sources: Vec<IVec3>,
}

impl MaterialDevices {
    /// 只缓存位置，读取材料和生成条件仍在各自阶段进行。
    fn collect(world: &WorldBlocks) -> Self {
        let mut devices = Self::default();
        for (&pos, block) in &world.system_blocks {
            match block.kind.material_processor() {
                Some(MaterialProcessor::Converter) => devices.converters.push(pos),
                Some(MaterialProcessor::Teleport) => devices.portals.push(pos),
                None => {}
            }
            if block.kind.material_source(block.facing).is_some() {
                devices.sources.push(pos);
            }
            if block.kind.weld_behavior().is_some() {
                devices.weld_points.push(pos);
            }
        }
        devices
    }
}

/// 按原始系统层顺序传送材料并记录到达锁。
fn teleport_materials(
    world: &mut WorldBlocks,
    portals: Vec<IVec3>,
) -> Vec<(IVec3, IVec3, BlockId)> {
    world.sync_teleport_arrivals();
    let mut flashes = Vec::new();
    let mut handled = HashSet::new();
    for from in portals {
        let Some(&block) = world.blocks.get(&from) else {
            continue;
        };
        if handled.contains(&from)
            || !block.kind.is_material()
            || world.is_teleport_arrival(from, block.id)
        {
            continue;
        }
        let Some(to) = world
            .teleport_partner(from)
            .filter(|&to| world.can_move_into(to))
        else {
            continue;
        };
        // 传送只切断焊缝，绑定在方块身份上的印花、漆面随块保留。
        let before = world.material_welds.len();
        world.material_welds.retain(|weld| !weld.contains(block.id));
        if world.material_welds.len() != before {
            world.invalidate_material_topology();
        }
        world.relocate_blocks(vec![(from, to, block)]);
        world.mark_teleport_arrival(to, block.id);
        flashes.push((from, to, block.id));
        handled.extend([from, to]);
    }
    flashes
}

/// 阶段 4 焊接：本回合移动结束后把相邻焊点上的材料焊成一体；返回成功焊点对
fn weld_materials(world: &mut WorldBlocks, weld_points: Vec<IVec3>) -> Vec<(IVec3, IVec3)> {
    let mut pairs = Vec::new();

    for weld_point in weld_points {
        if !world.is_material_at(weld_point) {
            continue;
        }

        for offset in FACE_NORMALS {
            let neighbor = weld_point + offset;
            if world
                .system_blocks
                .get(&neighbor)
                .is_some_and(|b| b.kind.weld_behavior().is_some())
                && world.weld_materials(weld_point, neighbor)
            {
                pairs.push((weld_point, neighbor));
            }
        }
    }
    pairs
}

/// 阶段 4 材料打标：滚刷漆 / 印花，只挂起，下一回合开始再落地（等移动动画播完）
fn label_materials(
    world: &WorldBlocks,
    pending_effects: &mut PendingTurnEffects,
    ready_turn: u64,
) -> Vec<BlockId> {
    let mut roller_strokes = Vec::new();
    for (&pos, device) in &world.blocks {
        let Some(labeler) = device.kind.material_labeler(device.facing) else {
            continue;
        };
        let offset = match labeler {
            MaterialLabeler::Roller { target } | MaterialLabeler::Stamper { target } => target,
        };
        let Some(host) = world.blocks.get(&(pos + offset)) else {
            continue;
        };
        if !host.kind.material_face_connectable(host.facing, -offset) {
            continue;
        }
        let face = MaterialFace::new(host.id, -offset);
        match labeler {
            MaterialLabeler::Roller { .. } => {
                pending_effects.mark_paint(face, world.roller_settings(pos).paint, ready_turn);
                roller_strokes.push(device.id);
            }
            MaterialLabeler::Stamper { .. } => {
                if stamp_locked(world, face) {
                    continue;
                }
                pending_effects.mark_stamp(
                    pos,
                    host.id,
                    -offset,
                    world.stamper_settings(pos).stamp,
                    ready_turn,
                );
            }
        }
    }
    roller_strokes
}

/// 非脆弱印花在标记和落地两次判断时都不能被覆盖。
fn stamp_locked(world: &WorldBlocks, face: MaterialFace) -> bool {
    world
        .material_stamps
        .get(&face)
        .is_some_and(|id| !stamp_def(*id).fragile)
}

/// 先落漆再贴印花；同一批到期事件共用销毁后的存活身份表。
pub(super) fn apply_pending_labels(
    world: &mut WorldBlocks,
    pending: &mut PendingTurnEffects,
    turn: u64,
) -> bool {
    let blocks = &world.blocks;
    let live = std::cell::LazyCell::new(|| blocks.values().map(|b| b.id).collect::<HashSet<_>>());
    let mut changed = false;
    for (face, paint) in pending.take_ready_paints(turn) {
        if live.contains(&face.block) {
            world.material_paints.insert(face, paint);
            changed = true;
        }
    }
    for (_, stamp) in pending.take_ready_stamps(turn) {
        let face = MaterialFace::new(stamp.host, stamp.face_normal);
        if live.contains(&stamp.host)
            && !stamp_locked(world, face)
            && world.material_stamps.insert(face, stamp.stamp) != Some(stamp.stamp)
        {
            world.topology_revision = world.topology_revision.wrapping_add(1);
            changed = true;
        }
    }
    changed
}

/// 本回合生成判定用的材料源结果
#[derive(Clone, Copy)]
pub struct GeneratedMaterial {
    pub pos: IVec3,
    pub block: BlockData,
}

/// 按生成器设定收集本回合应调度的材料
pub fn planned_generation(
    world: &WorldBlocks,
    turn: u64,
    accepted_acceptors: &HashSet<AcceptorId>,
) -> Vec<GeneratedMaterial> {
    let sources = world
        .system_blocks
        .iter()
        .filter_map(|(&pos, block)| block.kind.material_source(block.facing).map(|_| pos));
    generation_for(world, turn, accepted_acceptors, sources)
}

/// 预览、首回合和连续回合共用触发判定，连续回合直接复用已分派的生成器。
fn generation_for(
    world: &WorldBlocks,
    turn: u64,
    accepted_acceptors: &HashSet<AcceptorId>,
    sources: impl IntoIterator<Item = IVec3>,
) -> Vec<GeneratedMaterial> {
    let mut generated = Vec::new();
    if turn == 0 {
        return generated;
    }
    for pos in sources {
        let settings = world.generator_settings(pos);
        let Some(material) = settings.material else {
            continue;
        };
        let should_spawn = match settings.mode {
            GeneratorMode::Period { period, offset } => {
                let period = period.max(1);
                turn % period == offset % period
            }
            GeneratorMode::Link { anchor } => anchor
                .and_then(|pos| world.acceptor_id_at(pos))
                .is_some_and(|id| accepted_acceptors.contains(&id)),
        };
        if should_spawn && world.can_place_platform_at(pos) {
            generated.push(GeneratedMaterial {
                pos,
                block: BlockData::new(BlockKind::Material(material), settings.facing),
            });
        }
    }
    generated
}

/// 阶段 4 转换：转换器格上的材料立刻变成输出种类
fn convert_materials(world: &mut WorldBlocks, converters: Vec<IVec3>) {
    for pos in converters {
        let Some(mut block) = world.blocks.get(&pos).copied() else {
            continue;
        };
        let Some(input_material) = block.kind.material_id() else {
            continue;
        };

        let settings = world.converter_settings(pos);
        if settings.mode == ConverterMode::SpecificInput && input_material != settings.input {
            continue;
        }

        block.kind = BlockKind::Material(settings.output);
        world.insert(pos, block);
    }
}

/// 阶段 4 验收：匹配则挂起销毁（下一回合开始移除），验收计数立刻生效
fn accept_materials(
    world: &WorldBlocks,
    structure_state: &mut StructureState,
    pending_effects: &mut PendingTurnEffects,
    turn: u64,
) -> HashSet<AcceptorId> {
    let ready_turn = turn + 1;
    let mut accepted = HashSet::new();
    // 完成转换后直到验收结束，焊缝和成员不变；仅在首个逐格匹配成功的目标上构图。
    let graph = std::cell::LazyCell::new(|| MaterialGraph::new(world));
    for index in 0..structure_state.acceptor_structures().len() {
        let acceptor = &structure_state.acceptor_structures()[index];
        let acceptor_id = acceptor.id;
        let Some(welded) = matching_materials(world, &acceptor.positions, |pos| {
            graph.component(world, pos)
        }) else {
            continue;
        };
        for pos in welded {
            mark_material_destroy(
                world,
                pending_effects,
                pos,
                ready_turn,
                PendingDestroyReason::Accept,
            );
        }
        structure_state.increment_acceptor_count(index);
        eprintln!("[sim turn={turn}] 验收成功");
        if !acceptor_id.is_none() {
            accepted.insert(acceptor_id);
        }
    }
    accepted
}

/// 验收只比较焊接结构的宿主格，销毁时仍包含附着的印花。
fn matching_materials(
    world: &WorldBlocks,
    positions: &HashSet<IVec3>,
    component: impl FnOnce(IVec3) -> HashSet<IVec3>,
) -> Option<HashSet<IVec3>> {
    let mut sample = None;
    for &pos in positions {
        let block = world.blocks.get(&pos)?;
        if !world.accepts_material_id_at(pos, block.kind.material_id()?, block.facing, block.id) {
            return None;
        }
        sample = Some(pos);
    }
    let welded = component(sample?);
    // 所有验收格已确认是宿主，额外的焊接成员只能是附着物。
    let matches = positions.is_subset(&welded)
        && welded.difference(positions).all(|pos| {
            !world
                .blocks
                .get(pos)
                .is_some_and(|b| b.kind.material_id().is_some())
        });
    matches.then_some(welded)
}

/// 移动前只探测光路，移动后一次遍历先挂起所有钻头，再按原序结算通电激光。
pub(super) fn run_destroyers(
    world: &mut WorldBlocks,
    powered: &HashSet<IVec3>,
    mut pending: Option<&mut PendingTurnEffects>,
    output: &mut TurnOutput,
) -> HashSet<IVec3> {
    let mut lasers = Vec::new();
    let destroy = pending.is_some();
    if !destroy && powered.is_empty() {
        return HashSet::new();
    }
    for (&pos, block) in &world.blocks {
        let Some(device) = block.kind.material_destroyer(block.facing) else {
            continue;
        };
        let mut drill = |offset: IVec3| {
            if let Some(queue) = pending.as_deref_mut() {
                mark_material_destroy(
                    world,
                    queue,
                    pos + offset,
                    output.turn + 1,
                    PendingDestroyReason::Drill,
                );
            }
        };
        match device {
            MaterialDestroyer::Drill { target } => drill(target),
            MaterialDestroyer::AdjacentDrillHead => FACE_NORMALS.into_iter().for_each(drill),
            MaterialDestroyer::Laser { direction, range } if powered.contains(&pos) => {
                lasers.push((pos, direction, range))
            }
            _ => {}
        }
    }
    let mut trace = LaserTrace {
        output,
        destroy,
        detectors: HashSet::new(),
    };
    for (pos, direction, range) in lasers {
        trace.cast(world, pos, direction, range, 0);
    }
    trace.detectors
}

/// 挂起销毁：本回合不删格，下一回合开始再落地
fn mark_material_destroy(
    world: &WorldBlocks,
    pending_effects: &mut PendingTurnEffects,
    pos: IVec3,
    ready_turn: u64,
    reason: PendingDestroyReason,
) {
    if let Some(block) = world.blocks.get(&pos).filter(|b| b.kind.is_material()) {
        pending_effects.mark_destroyed(pos, block.kind, ready_turn, reason);
    }
}

/// 一次光学阶段共用输出，反射分支按深度优先顺序直接写入本回合事件。
struct LaserTrace<'a> {
    output: &'a mut TurnOutput,
    destroy: bool,
    detectors: HashSet<IVec3>,
}

impl LaserTrace<'_> {
    /// 每次反射重新计算整段射程，先记录反射光束再记录入射光束。
    fn cast(
        &mut self,
        world: &mut WorldBlocks,
        origin: IVec3,
        direction: IVec3,
        range: i32,
        bounce_depth: u32,
    ) {
        const MAX_BOUNCES: u32 = 8;
        if range <= 0 || bounce_depth > MAX_BOUNCES {
            return;
        }

        let mut traveled = range;
        let mut stop = LaserBeamStop::Open;
        for distance in 1..=range {
            let target = origin + direction * distance;
            let Some(block) = world.blocks.get(&target).copied() else {
                continue;
            };
            if block.kind.is_material() {
                if self.destroy {
                    world.remove(&target);
                    self.output.break_debris.push(BreakDebris {
                        pos: target,
                        kind: block.kind,
                    });
                }
                continue;
            }
            // 激光打中传感器工作面：入射方向正对检测方向
            if !self.destroy
                && let Some(SignalBehavior::Detector { detection_pos }) =
                    block.kind.signal_behavior(block.facing)
                && direction == -detection_pos
            {
                self.detectors.insert(target);
            }
            let optics = block.kind.laser_optics();
            let reflections = optics
                .map(|optics| mirror::reflect_laser(optics, block.facing, direction))
                .unwrap_or_default();
            if !reflections.is_empty() {
                self.output.behavior_sparks.push(target);
            }
            for reflected in reflections {
                // 与激光发射器相同：从镜面格出发，沿反射方向重新 trace 一整段
                self.cast(world, target, reflected, range, bounce_depth + 1);
            }
            if block.kind.blocks_laser() {
                traveled = distance;
                stop = if optics.is_some() {
                    LaserBeamStop::Mirror
                } else {
                    LaserBeamStop::Solid
                };
                break;
            }
        }
        if !self.destroy {
            self.output.laser_beams.push(LaserBeam {
                pos: origin,
                direction,
                range: traveled,
                stop,
                emits_from_center: bounce_depth > 0,
            });
        }
    }
}
