use crate::game::blocks::{BlockData, BlockKind};
/// 表现层与模拟层共用运动种类。
pub use crate::game::simulation::motion::BlockMotionKind as BlockAnimationKind;
use crate::game::simulation::motion::{BlockMotion, PusherMotion};
use crate::game::world::direction::Facing;
use crate::game::world::grid::grid_to_world;
use crate::game::world::rendering::ReflectionSource;
use bevy::prelude::*;

/// 编辑动作的标准秒数。
pub const EDIT_ANIMATION_SECONDS: f32 = 0.3;
/// 单倍速模拟回合的标准秒数。
pub const SIMULATION_TURN_SECONDS: f32 = 0.5;

/// 区分模拟匀速与编辑平滑插值。
#[derive(Clone, Copy, PartialEq)]
pub enum AnimationEasing {
    Linear,
    SmoothStep,
}

/// 动画时长与缓动方式。
#[derive(Clone, Copy, PartialEq)]
pub struct AnimationTiming {
    pub duration: f32,
    pub easing: AnimationEasing,
}

impl AnimationTiming {
    /// 编辑动作采用平滑过渡。
    pub const fn edit() -> Self {
        Self {
            duration: EDIT_ANIMATION_SECONDS,
            easing: AnimationEasing::SmoothStep,
        }
    }

    /// 模拟动作按回合时长匀速播放。
    pub const fn simulation(duration: f32) -> Self {
        Self {
            duration,
            easing: AnimationEasing::Linear,
        }
    }
}

/// 放映用方块动画参数（可由 BlockMotion 转换；duration/progress 仅表现层填写）
#[derive(Clone, Copy)]
pub struct BlockAnimation {
    pub block_id: crate::game::blocks::BlockId,
    pub from_pos: IVec3,
    pub to_pos: IVec3,
    pub from_facing: Facing,
    pub to_facing: Facing,
    pub kind: BlockAnimationKind,
    pub duration: Option<f32>,
    pub progress: Option<f32>,
}

/// 将模拟侧 BlockMotion 转为放映侧 BlockAnimation
impl From<BlockMotion> for BlockAnimation {
    fn from(motion: BlockMotion) -> Self {
        Self {
            block_id: motion.block_id,
            from_pos: motion.from_pos,
            to_pos: motion.to_pos,
            from_facing: motion.from_facing,
            to_facing: motion.to_facing,
            kind: motion.kind,
            duration: None,
            progress: None,
        }
    }
}

/// 将运动参数与共用播放时钟绑定，负时间表示尚未结束的延迟。
#[derive(Component)]
pub(crate) struct Tween<T> {
    pub(crate) path: T,
    pub(crate) elapsed: f32,
    timing: AnimationTiming,
}

impl<T> Tween<T> {
    /// 创建带可选延迟的线性动画。
    pub(crate) fn linear(path: T, duration: f32, delay: f32) -> Self {
        Self {
            path,
            elapsed: -delay.max(0.0),
            timing: AnimationTiming::simulation(duration),
        }
    }

    /// 在指定时刻计算缓动进度。
    fn fraction(&self, elapsed: f32) -> f32 {
        let t = (elapsed / self.timing.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
        match self.timing.easing {
            AnimationEasing::Linear => t,
            AnimationEasing::SmoothStep => t * t * (3.0 - 2.0 * t),
        }
    }

    /// 统一推进播放时钟，按实际时长判断动作是否结束。
    pub(crate) fn tick(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        self.elapsed >= self.timing.duration
    }

    /// 方块、推杆和传送完成后只卸下对应动作，保留实体和最终姿态。
    pub(crate) fn advance(&mut self, seconds: f32, commands: &mut Commands, entity: Entity) -> bool
    where
        Self: Component,
    {
        let done = self.tick(seconds);
        if done {
            commands.entity(entity).remove::<Self>();
        }
        done
    }

    /// 动作时长用于同步 GPU 上的碎裂时钟。
    pub(crate) fn duration(&self) -> f32 {
        self.timing.duration
    }

    /// 按当前时钟取样缓动曲线。
    pub(crate) fn progress(&self) -> f32 {
        self.fraction(self.elapsed)
    }
}

/// 方块运动的起止姿态和旋转路径。
pub(crate) struct BlockPath {
    from: Transform,
    to: Transform,
    kind: BlockAnimationKind,
}

/// 方块运动组件，允许从任意进度恢复。
pub(crate) type AnimatedBlock = Tween<BlockPath>;

/// 推杆直接使用模拟输出的端点，伸缩比例在挂载中段或头部时确定。
pub(crate) type AnimatedPusher = Tween<PusherMotion>;

/// 按实际接触方向驱动材料破坏过程。
mod fracture;
pub(crate) use fracture::Fracture;

/// 钻头 Head：模拟激活后绕局部前进轴（Z）持续旋转
#[derive(Component, Default)]
pub struct SpinningDrillHead;

/// 传送带皮带：模拟激活后沿 V 平移材质 UV（albedo/normal 同步）
#[derive(Component)]
pub struct ScrollingConveyorBelt;

/// 抬升器顶盘：模拟期微弱自发光，通电时熄灭
#[derive(Component)]
pub struct LifterDiskGlow {
    pub block_id: crate::game::blocks::BlockId,
    pub idle: Handle<StandardMaterial>,
    pub lit: Handle<StandardMaterial>,
}

/// 按模型和平台约定计算指定格子的静态姿态，也是运动的端点。
pub(crate) fn block_pose(
    data: BlockData,
    pos: IVec3,
    facing: Facing,
    oriented_material: bool,
) -> Transform {
    let rotates =
        oriented_material || data.kind.is_directional() || matches!(data.kind, BlockKind::Stamp(_));
    let mut pose = Transform::from_translation(grid_to_world(pos));
    if rotates {
        pose.rotation = Quat::from_rotation_y(facing.yaw());
    }
    #[cfg(target_os = "android")]
    if data.kind.is_system_block() {
        pose.scale *= crate::game::world::rendering::depth_bias::SYSTEM_SHELL_SCALE;
    }
    pose
}

/// 方块动画持有两端姿态，供生成、复用和逐帧更新取样。
impl AnimatedBlock {
    /// 建立带已有进度和模型朝向的动画。
    pub(crate) fn new(
        animation: BlockAnimation,
        timing: AnimationTiming,
        pose: impl Fn(IVec3, Facing) -> Transform,
    ) -> Self {
        let mut from = pose(animation.from_pos, animation.from_facing);
        let to = pose(animation.to_pos, animation.to_facing);
        if matches!(animation.kind, BlockAnimationKind::SpawnScale) {
            from.scale = Vec3::ZERO;
        }
        let timing = AnimationTiming {
            duration: animation.duration.unwrap_or(timing.duration),
            easing: timing.easing,
        };
        Self {
            path: BlockPath {
                from,
                to,
                kind: animation.kind,
            },
            elapsed: animation.progress.unwrap_or(0.0).clamp(0.0, 1.0) * timing.duration,
            timing,
        }
    }

    /// 判断两块材料在当前动画阶段是否保持彼此刚性连接。
    pub(crate) fn shares_rigid_motion(&self, other: &Self) -> bool {
        if self.elapsed != other.elapsed || self.timing != other.timing {
            return false;
        }
        match (self.path.kind, other.path.kind) {
            (BlockAnimationKind::Move, BlockAnimationKind::Move) => {
                self.path.to.translation - self.path.from.translation
                    == other.path.to.translation - other.path.from.translation
                    && self.path.from.rotation == self.path.to.rotation
                    && other.path.from.rotation == other.path.to.rotation
            }
            (
                BlockAnimationKind::Rotate {
                    pivot: a,
                    clockwise: a_dir,
                },
                BlockAnimationKind::Rotate {
                    pivot: b,
                    clockwise: b_dir,
                },
            ) => a == b && a_dir == b_dir,
            _ => false,
        }
    }

    /// 取样当前姿态，到达终点时使用精确格子坐标。
    pub(crate) fn transform(&self) -> Transform {
        self.transform_at(self.progress())
    }

    /// 取样接触时的姿态，将余下轨迹传给碎片着色器。
    pub(crate) fn transform_at(&self, t: f32) -> Transform {
        if t >= 1.0 {
            return self.path.to;
        }
        Transform {
            translation: match self.path.kind {
                BlockAnimationKind::Rotate { pivot, clockwise } => {
                    rotate_world_pos_y(self.path.from.translation, pivot, clockwise, t)
                }
                _ => self.path.from.translation.lerp(self.path.to.translation, t),
            },
            rotation: self.path.from.rotation.slerp(self.path.to.rotation, t),
            scale: self.path.from.scale.lerp(self.path.to.scale, t),
        }
    }

    /// 计算平移动画在本帧内应产生的世界位移。
    pub fn translation_delta(&self, delta_seconds: f32) -> Option<Vec3> {
        if !matches!(self.path.kind, BlockAnimationKind::Move) {
            return None;
        }
        let position = |t| {
            self.path
                .from
                .translation
                .lerp(self.path.to.translation, self.fraction(t))
        };
        Some(position(self.elapsed + delta_seconds) - position(self.elapsed))
    }
}

/// 根节点和伸缩零件共用一次遍历，推杆沿局部负 Z 轴移动并保留其余姿态。
pub(crate) fn animate_transforms(
    time: Res<Time>,
    mut commands: Commands,
    mut moving: Query<(
        Entity,
        &mut Transform,
        AnyOf<(&mut AnimatedBlock, &mut AnimatedPusher)>,
        Option<&Fracture>,
    )>,
) {
    let dt = time.delta_secs();
    for (entity, mut pose, (block, pusher), fracture) in &mut moving {
        if let Some(mut motion) = block {
            if let Some(fracture) = fracture {
                motion.tick(dt);
                // 接触前保持原模型，接触后以刀具方向为模板正 Z 轴。
                *pose = if motion.progress() < fracture.start {
                    motion.transform()
                } else {
                    Transform::from_translation(grid_to_world(fracture.event.pos))
                        .with_rotation(Quat::from_rotation_arc(Vec3::Z, fracture.axis(1.)))
                };
            } else {
                motion.advance(dt, &mut commands, entity);
                *pose = motion.transform();
            }
        }
        if let Some(mut motion) = pusher {
            let path = motion.path;
            let extension = if motion.advance(dt, &mut commands, entity) {
                path.to_extension
            } else {
                path.from_extension
                    .lerp(path.to_extension, motion.progress())
            };
            pose.translation = Vec3::NEG_Z * extension;
        }
    }
}

/// 模拟激活时让钻头每个标准回合绕局部轴转两圈。
pub(crate) fn spin_drills(
    time: Res<Time>,
    simulation: Res<crate::game::state::SimulationState>,
    mut heads: Query<&mut Transform, With<SpinningDrillHead>>,
) {
    if simulation.is_active() {
        let delta = time.delta_secs() * (std::f32::consts::TAU * 2.0 / SIMULATION_TURN_SECONDS);
        for mut transform in &mut heads {
            transform.rotate_local_z(delta);
        }
    }
}

/// 玩家和皮带纹理共用每帧输送距离，每回合前进一格。
pub(crate) fn conveyor_distance(dt: f32, speed: f32) -> f32 {
    let duration = SIMULATION_TURN_SECONDS / speed.max(0.001);
    (dt / duration).min(1.0) * crate::game::blocks::BLOCK_SIZE
}

/// 模拟运行时滚动传送带皮带 UV（独立系统，避免与运动实体的 Transform 查询冲突）
pub(crate) fn scroll_conveyor_belts(
    time: Res<Time>,
    mode: Res<State<crate::game::state::GameMode>>,
    simulation: Res<crate::game::state::SimulationState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    belts: Query<
        (&MeshMaterial3d<StandardMaterial>, Option<&ReflectionSource>),
        With<ScrollingConveyorBelt>,
    >,
) {
    let showcase_running = *mode.get() == crate::game::state::GameMode::StartMenu;
    if !simulation.running && !showcase_running {
        return;
    }
    // Part_Belt 顶面长 0.62 格，V 从 1 降到 0.19389058，按模型的实际铺贴比例滚动。
    const BELT_V_PER_UNIT: f32 = (1.0 - 0.19389058) / 0.62;
    let speed = if simulation.running {
        simulation.speed
    } else {
        1.0
    };
    let delta_v = conveyor_distance(time.delta_secs(), speed) * BELT_V_PER_UNIT;
    let mut updated = std::collections::HashSet::new();
    for (handle, reflected) in &belts {
        let handle = ReflectionSource::original(reflected, &handle.0);
        if !updated.insert(handle.id()) {
            continue;
        }
        let Some(mut material) = materials.get_mut(handle.id()) else {
            continue;
        };
        let y = material.uv_transform.translation.y;
        // 正向：顶面纹理随传送方向走（与方块平移同向）
        material.uv_transform.translation.y = (y + delta_v).rem_euclid(1.0);
    }
}

/// 模拟期抬升器顶盘自发光；通电关闭时熄灭。
/// 仅在开停模拟或回合推进（电力集合更新）时刷新，与传送带/钻头同节奏。
pub(crate) fn update_lifter_disk_glow(
    simulation: Res<crate::game::state::SimulationState>,
    presentation: Res<crate::sim_bridge::SimulationPresentationState>,
    world: Res<crate::game::world::grid::WorldBlocks>,
    mut disks: Query<(
        &LifterDiskGlow,
        &mut MeshMaterial3d<StandardMaterial>,
        Option<&ReflectionSource>,
    )>,
    mut last: Local<(bool, u64)>,
) {
    // 没有抬升器顶盘时不需要按回合扫描整个世界来解析方块身份。
    if disks.is_empty() {
        return;
    }
    let active = simulation.is_active();
    let turn = simulation.turn;
    let (was_active, last_turn) = *last;
    if active == was_active && (!active || turn == last_turn) {
        return;
    }
    *last = (active, turn);

    // 只记录本回合发光的抬升器，避免为整个工厂复制方块坐标索引。
    let mut lit = std::collections::HashSet::new();
    if active {
        for (pos, block) in world.blocks() {
            if block.kind == crate::game::blocks::BlockKind::Lifter
                && !presentation.last_powered_devices.contains(pos)
            {
                lit.insert(block.id);
            }
        }
    }
    for (glow, mut material, reflected) in &mut disks {
        let target = if lit.contains(&glow.block_id) {
            &glow.lit
        } else {
            &glow.idle
        };
        if ReflectionSource::original(reflected, &material.0) != target {
            material.0 = target.clone();
        }
    }
}

/// 围绕网格中心按指定方向旋转四分之一圈。
pub fn rotate_world_pos_y(from: Vec3, pivot: IVec3, clockwise: bool, t: f32) -> Vec3 {
    let pivot = grid_to_world(pivot);
    let rel = from - pivot;
    let angle = if clockwise {
        -std::f32::consts::FRAC_PI_2
    } else {
        std::f32::consts::FRAC_PI_2
    } * t;
    let rotation = Quat::from_rotation_y(angle);
    pivot + rotation.mul_vec3(rel)
}
