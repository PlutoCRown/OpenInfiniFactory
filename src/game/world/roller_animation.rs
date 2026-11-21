//! 滚刷行程的表现状态：沿导轨往返，并按实际位移带动滚筒转动。

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;

use crate::game::blocks::{BlockId, BlockKind, PaintMaterialId};
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;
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

/// 一次排队行程的绝对播放区间与起止端点。
struct Stroke {
    start: f64,
    end: f64,
    from: f32,
    to: f32,
}

/// 单台滚刷机保持已到达端点，并排队保存尚未播完的连续执行。
struct RollerMotion {
    resting_height: f32,
    queue: VecDeque<Stroke>,
}

impl Default for RollerMotion {
    /// 新滚刷机停在上端，第一次有效执行朝下运动。
    fn default() -> Self {
        Self {
            resting_height: TOP,
            queue: VecDeque::new(),
        }
    }
}

impl RollerMotion {
    /// 排队接续上次终点，避免快速连续执行时丢行程或从半途跳回端点。
    fn enqueue(&mut self, earliest_start: f64, duration: f32) {
        let (from, start) = self
            .queue
            .back()
            .map_or((self.resting_height, earliest_start), |last| {
                (last.to, last.end.max(earliest_start))
            });
        self.queue.push_back(Stroke {
            start,
            end: start + f64::from(duration.max(0.0)),
            from,
            to: -from,
        });
    }

    /// 完成已到时的行程并精确保留端点，空闲期间不自动返回。
    fn advance(&mut self, now: f64) {
        while self.queue.front().is_some_and(|stroke| stroke.end <= now) {
            if let Some(stroke) = self.queue.pop_front() {
                self.resting_height = stroke.to;
            }
        }
    }

    /// 采样当前高度；动作延迟期间保持上一次已经到达的位置。
    fn height(&self, now: f64) -> f32 {
        let Some(stroke) = self.queue.front().filter(|stroke| now >= stroke.start) else {
            return self.resting_height;
        };
        let t = ((now - stroke.start) / (stroke.end - stroke.start).max(f64::EPSILON))
            .clamp(0.0, 1.0) as f32;
        stroke.from.lerp(stroke.to, t)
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
        Option<&crate::game::world::rendering::ReflectionSource>,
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
        *transform = part_transform(animations.height(part.block_id), part.rotates);
        if part.patterned {
            if let Some(target) = paints
                .get(&part.block_id)
                .and_then(|paint| assets.as_ref()?.roller_pattern_materials.get(paint))
            {
                if crate::game::world::rendering::ReflectionSource::original(reflected, &material.0)
                    != target
                {
                    material.0 = target.clone();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::blocks::BlockData;
    use crate::game::world::direction::Facing;

    /// 验证首次向下、停留不归位、再次向上并回到原始滚筒角度。
    #[test]
    fn roller_alternates_and_holds_endpoints() {
        let mut motion = RollerMotion::default();
        assert_eq!(motion.height(0.0), TOP);
        motion.enqueue(0.0, 1.0);
        assert!(motion.height(0.5).abs() < 1e-6);
        motion.advance(1.0);
        assert_eq!(motion.height(20.0), -TOP);
        motion.enqueue(20.0, 1.0);
        motion.advance(21.0);
        assert_eq!(motion.height(21.0), TOP);
        assert_eq!(part_transform(TOP, true).rotation, Quat::IDENTITY);
    }

    /// 验证连续请求依次接续完整行程，不覆盖正在进行的动作。
    #[test]
    fn roller_queues_strokes_and_respects_motion_delay() {
        let mut motion = RollerMotion::default();
        motion.enqueue(1.0, 1.0);
        motion.enqueue(1.5, 1.0);
        assert_eq!(motion.height(0.5), TOP);
        motion.advance(2.0);
        assert_eq!(motion.height(2.0), -TOP);
        assert!(motion.height(2.5).abs() < 1e-6);
        motion.advance(3.0);
        assert_eq!(motion.height(3.0), TOP);
    }

    /// 验证自旋中心始终沿滑槽移动，转动弧长等于行程。
    #[test]
    fn roller_rotation_keeps_axle_center_and_matches_travel() {
        for height in [TOP, 0.0, -TOP] {
            let transform = part_transform(height, true);
            assert!((transform.transform_point(AXIS) - (AXIS + Vec3::Y * height)).length() < 1e-6);
            let (axis, angle) = transform.rotation.to_axis_angle();
            let expected = Quat::from_rotation_x((TOP - height) / RADIUS);
            assert!(Quat::from_axis_angle(axis, angle).dot(expected).abs() > 0.99999);
            assert_eq!(part_transform(height, false).translation, Vec3::Y * height);
        }
    }

    /// 验证真实 ECS 系统在移动、实体重建后仍保留端点，重置模拟才返回顶部。
    #[test]
    fn roller_state_survives_entity_rebuild_and_resets_with_simulation() {
        let mut world = WorldBlocks::default();
        world.insert(
            IVec3::ZERO,
            BlockData::new(BlockKind::Roller, Facing::North),
        );
        let id = world.blocks()[&IVec3::ZERO].id;
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SimulationPresentationState>()
            .insert_resource(world)
            .add_systems(Update, animate_rollers);
        let old_part = app
            .world_mut()
            .spawn((
                RollerPart {
                    block_id: id,
                    rotates: true,
                    patterned: true,
                },
                Transform::default(),
                MeshMaterial3d::<StandardMaterial>(Handle::default()),
            ))
            .id();
        app.update();
        app.world_mut()
            .resource_mut::<SimulationPresentationState>()
            .roller_animations
            .enqueue(id, 0.5, 0.0);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(500));
        app.update();
        assert!(
            (app.world()
                .get::<Transform>(old_part)
                .unwrap()
                .transform_point(AXIS)
                .y
                + TOP)
                .abs()
                < 1e-6
        );
        app.world_mut().despawn(old_part);
        let new_part = app
            .world_mut()
            .spawn((
                RollerPart {
                    block_id: id,
                    rotates: false,
                    patterned: false,
                },
                Transform::default(),
                MeshMaterial3d::<StandardMaterial>(Handle::default()),
            ))
            .id();
        {
            let mut world = app.world_mut().resource_mut::<WorldBlocks>();
            let block = *world.blocks().get(&IVec3::ZERO).unwrap();
            world.remove(&IVec3::ZERO);
            world.insert(IVec3::X, block);
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::ZERO);
        app.update();
        assert_eq!(
            app.world()
                .get::<Transform>(new_part)
                .unwrap()
                .translation
                .y,
            -TOP
        );
        {
            let mut presentation = app
                .world_mut()
                .resource_mut::<SimulationPresentationState>();
            crate::sim_bridge::reset_simulation_presentation(&mut presentation);
        }
        app.update();
        assert_eq!(
            app.world()
                .get::<Transform>(new_part)
                .unwrap()
                .translation
                .y,
            TOP
        );
    }
}
