//! 滚刷行程的表现状态：沿导轨往返，并按实际位移带动滚筒转动。

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;

use crate::game::blocks::{BlockId, BlockKind, PaintMaterialId};
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;
use crate::game::world::rendering::ReflectionSource;
use crate::sim_bridge::SimulationPresentationState;

/// 滚筒中心的上下行程端点，预留滚筒半径后仍在一格机壳高度内。
const TOP: f32 = 0.32;
/// 与滚刷模型一致的滚筒半径，用于无滑动滚动角度。
const RADIUS: f32 = 0.145;
/// 滚筒在方块局部坐标中的静态轴心，GLB 顶点已烘焙到这个位置。
const AXIS: Vec3 = Vec3::new(0.0, 0.0, -0.345);

/// 需要随滑座移动的模型零件；只有工作圆柱面换用图案材质。
#[derive(Component)]
pub(crate) struct RollerPart {
    pub block_id: BlockId,
    pub rotates: bool,
    pub patterned: bool,
}

/// 单台滚刷机保持已到达端点，并排队保存尚未播完的连续执行。
#[derive(Default)]
struct RollerMotion {
    at_bottom: bool,
    queue: VecDeque<std::ops::Range<f64>>,
}

impl RollerMotion {
    /// 排队接续上次终点，避免快速连续执行时丢行程或从半途跳回端点。
    fn enqueue(&mut self, earliest_start: f64, duration: f32) {
        let start = self
            .queue
            .back()
            .map_or(earliest_start, |last| last.end.max(earliest_start));
        self.queue
            .push_back(start..start + f64::from(duration.max(0.0)));
    }

    /// 完成已到时的行程并精确保留端点，空闲期间不自动返回。
    fn advance(&mut self, now: f64) {
        while self.queue.front().is_some_and(|stroke| stroke.end <= now) {
            self.queue.pop_front();
            self.at_bottom = !self.at_bottom;
        }
    }

    /// 采样当前高度；动作延迟期间保持上一次已经到达的位置。
    fn height(&self, now: f64) -> f32 {
        let start = if self.at_bottom { -TOP } else { TOP };
        let Some(stroke) = self.queue.front().filter(|stroke| now >= stroke.start) else {
            return start;
        };
        let t = ((now - stroke.start) / (stroke.end - stroke.start).max(f64::EPSILON))
            .clamp(0.0, 1.0) as f32;
        start.lerp(-start, t)
    }
}

/// 按稳定 BlockId 保存全部滚刷机的行程，实体重建和方块移动不会重置端点。
#[derive(Default)]
pub struct RollerAnimations {
    clock: f64,
    machines: HashMap<BlockId, RollerMotion>,
}

impl RollerAnimations {
    /// 根据一次成功滚刷安排下一段反向行程。
    pub(crate) fn enqueue(&mut self, block_id: BlockId, duration: f32, delay: f32) {
        self.machines
            .entry(block_id)
            .or_default()
            .enqueue(self.clock + f64::from(delay.max(0.0)), duration);
    }

    /// 推进统一表现时钟，使重建的零件也能采样同一段正在播放的行程。
    fn advance(&mut self, seconds: f32) {
        self.clock += f64::from(seconds.max(0.0));
        for motion in self.machines.values_mut() {
            motion.advance(self.clock);
        }
    }

    /// 取得指定设备的高度，新设备默认停在上端。
    fn height(&self, block_id: BlockId) -> f32 {
        self.machines
            .get(&block_id)
            .map_or(TOP, |motion| motion.height(self.clock))
    }
}

/// 按位移计算横轴旋转，并补偿烘焙在网格里的轴心偏移。
fn part_transform(height: f32, rotates: bool) -> Transform {
    let rotation = if rotates {
        Quat::from_rotation_x((TOP - height) / RADIUS)
    } else {
        Quat::IDENTITY
    };
    Transform::from_translation(Vec3::Y * height + AXIS - rotation * AXIS).with_rotation(rotation)
}

/// 更新滚筒图案和全部移动零件；设置查询仅在世界变化时重建。
pub(crate) fn animate_rollers(
    time: Res<Time>,
    world: Res<WorldBlocks>,
    assets: Option<Res<WorldRenderAssets>>,
    mut presentation: ResMut<SimulationPresentationState>,
    mut paints: Local<HashMap<BlockId, PaintMaterialId>>,
    mut parts: Query<(
        &RollerPart,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
        Option<&ReflectionSource>,
    )>,
) {
    if parts.is_empty() {
        return;
    }
    if world.is_changed() || paints.is_empty() {
        paints.clear();
        paints.extend(world.blocks().iter().filter_map(|(pos, block)| {
            (block.kind == BlockKind::Roller).then(|| (block.id, world.roller_settings(*pos).paint))
        }));
        presentation
            .roller_animations
            .machines
            .retain(|id, _| paints.contains_key(id));
    }
    let animations = &mut presentation.roller_animations;
    animations.advance(time.delta_secs());
    for (part, mut transform, mut material, reflected) in &mut parts {
        transform.set_if_neq(part_transform(
            animations.height(part.block_id),
            part.rotates,
        ));
        if part.patterned
            && let Some(target) = paints
                .get(&part.block_id)
                .and_then(|paint| assets.as_ref()?.roller_pattern_materials.get(paint))
            && ReflectionSource::original(reflected, &material.0) != target
        {
            material.0 = target.clone();
        }
    }
}
