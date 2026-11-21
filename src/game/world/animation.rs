use crate::game::blocks::BlockData;
use crate::game::simulation::motion::{BlockMotion, BlockMotionKind, PusherMotion};
use crate::game::world::direction::Facing;
use crate::game::world::grid::grid_to_world;
use bevy::prelude::*;

pub const EDIT_ANIMATION_SECONDS: f32 = 0.3;
pub const SIMULATION_TURN_SECONDS: f32 = 0.5;

#[derive(Clone, Copy)]
pub enum AnimationEasing {
    Linear,
    SmoothStep,
}

#[derive(Clone, Copy)]
pub struct AnimationTiming {
    pub duration: f32,
    pub easing: AnimationEasing,
}

impl AnimationTiming {
    pub const fn edit() -> Self {
        Self {
            duration: EDIT_ANIMATION_SECONDS,
            easing: AnimationEasing::SmoothStep,
        }
    }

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

/// 放映用方块动画种类
#[derive(Clone, Copy)]
pub enum BlockAnimationKind {
    Move,
    Rotate { pivot: IVec3, clockwise: bool },
    SpawnScale,
}

/// 将模拟侧 BlockMotionKind 转为放映侧种类
impl From<BlockMotionKind> for BlockAnimationKind {
    fn from(kind: BlockMotionKind) -> Self {
        match kind {
            BlockMotionKind::Move => Self::Move,
            BlockMotionKind::Rotate { pivot, clockwise } => Self::Rotate { pivot, clockwise },
            BlockMotionKind::SpawnScale => Self::SpawnScale,
        }
    }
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
            kind: motion.kind.into(),
            duration: None,
            progress: None,
        }
    }
}

#[derive(Component)]
pub struct AnimatedBlock {
    from: Transform,
    to: Transform,
    kind: BlockAnimationKind,
    elapsed: f32,
    timing: AnimationTiming,
}

/// 放映用推杆动画参数（可由 PusherMotion 转换；duration 仅表现层填写）
#[derive(Clone, Copy)]
pub struct PusherAnimation {
    /// 仅放映时填写；模拟输出保持 None
    pub duration: Option<f32>,
    pub from_extension: f32,
    pub to_extension: f32,
}

/// 将模拟侧 PusherMotion 转为放映侧 PusherAnimation
impl From<PusherMotion> for PusherAnimation {
    fn from(motion: PusherMotion) -> Self {
        Self {
            duration: None,
            from_extension: motion.from_extension,
            to_extension: motion.to_extension,
        }
    }
}

#[derive(Component)]
pub struct AnimatedPusher {
    base_translation: Vec3,
    direction: Vec3,
    /// Head=1.0，Stage=0.5
    extension_factor: f32,
    elapsed: f32,
    duration: f32,
    from_extension: f32,
    to_extension: f32,
}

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

#[derive(Component)]
pub struct LaserBeamBurst {
    origin: Vec3,
    direction: Vec3,
    full_length: f32,
    axis_scale: f32,
    elapsed: f32,
    duration: f32,
}

impl LaserBeamBurst {
    pub fn new(
        origin: Vec3,
        direction: Vec3,
        full_length: f32,
        axis_scale: f32,
        duration: f32,
    ) -> Self {
        Self {
            origin,
            direction,
            full_length,
            axis_scale,
            elapsed: 0.0,
            duration,
        }
    }

    fn apply(&self, thickness: f32, transform: &mut Transform) {
        transform.translation = self.origin + self.direction * (self.full_length * 0.5);
        transform.scale = Vec3::new(thickness, thickness, self.axis_scale);
    }
}

#[derive(Component)]
pub struct WeldSpark {
    velocity: Vec3,
    scale: Vec3,
    elapsed: f32,
    duration: f32,
    /// 等本回合移动动画结束后再开始飞溅
    delay: f32,
}

/// 焊接成功：在焊点连线中点的法平面上向外扩散的 2D 粒子
#[derive(Component)]
pub struct WeldBurstParticle {
    origin: Vec3,
    /// 法平面内单位方向
    dir: Vec3,
    /// 终点半径（世界单位，约 1～2 格）
    target_radius: f32,
    elapsed: f32,
    duration: f32,
    delay: f32,
    size: f32,
}

/// 破坏碎片的初始状态，用于解析计算每帧的弹道。
#[derive(Component)]
pub struct BreakDebrisParticle {
    origin: Vec3,
    velocity: Vec3,
    elapsed: f32,
    lifetime: f32,
    size: f32,
}

impl BreakDebrisParticle {
    /// 保存碎片的初始弹道与尺寸。
    pub fn new(origin: Vec3, velocity: Vec3, lifetime: f32, size: f32) -> Self {
        Self {
            origin,
            velocity,
            elapsed: 0.0,
            lifetime,
            size,
        }
    }
}

impl AnimatedPusher {
    pub fn new(animation: PusherAnimation, base_translation: Vec3) -> Self {
        Self::with_factor(animation, base_translation, 1.0)
    }

    /// Stage 用 0.5、Head 用 1.0
    pub fn with_factor(
        animation: PusherAnimation,
        base_translation: Vec3,
        extension_factor: f32,
    ) -> Self {
        Self {
            base_translation,
            direction: Vec3::NEG_Z,
            extension_factor,
            elapsed: 0.0,
            duration: animation.duration.unwrap_or(0.0),
            from_extension: animation.from_extension,
            to_extension: animation.to_extension,
        }
    }
}

/// 按模型和平台约定计算指定格子的静态姿态，也是运动的端点。
pub(crate) fn block_pose(
    data: BlockData,
    pos: IVec3,
    facing: Facing,
    oriented_material: bool,
) -> Transform {
    let rotates = oriented_material
        || data.kind.is_directional()
        || data
            .kind
            .material_props()
            .is_some_and(|props| props.is_stamp);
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
            from,
            to,
            kind: animation.kind,
            elapsed: animation.progress.unwrap_or(0.0).clamp(0.0, 1.0) * timing.duration,
            timing,
        }
    }

    /// 判断两块材料在当前动画阶段是否保持彼此刚性连接。
    pub(crate) fn shares_rigid_motion(&self, other: &Self) -> bool {
        if self.elapsed != other.elapsed
            || self.timing.duration != other.timing.duration
            || std::mem::discriminant(&self.timing.easing)
                != std::mem::discriminant(&other.timing.easing)
        {
            return false;
        }
        match (self.kind, other.kind) {
            (BlockAnimationKind::Move, BlockAnimationKind::Move) => {
                self.to.translation - self.from.translation
                    == other.to.translation - other.from.translation
                    && self.from.rotation == self.to.rotation
                    && other.from.rotation == other.to.rotation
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

    /// 在指定时刻计算缓动插值的进度。
    fn fraction(&self, elapsed: f32) -> f32 {
        let t = (elapsed / self.timing.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
        match self.timing.easing {
            AnimationEasing::Linear => t,
            AnimationEasing::SmoothStep => t * t * (3.0 - 2.0 * t),
        }
    }

    /// 取样当前姿态，到达终点时使用精确格子坐标。
    pub(crate) fn transform(&self) -> Transform {
        let t = self.fraction(self.elapsed);
        if self.elapsed >= self.timing.duration {
            return self.to;
        }
        Transform {
            translation: match self.kind {
                BlockAnimationKind::Rotate { pivot, clockwise } => {
                    rotate_world_pos_y(self.from.translation, pivot, clockwise, t)
                }
                _ => self.from.translation.lerp(self.to.translation, t),
            },
            rotation: self.from.rotation.slerp(self.to.rotation, t),
            scale: self.from.scale.lerp(self.to.scale, t),
        }
    }

    /// 计算平移动画在本帧内应产生的世界位移。
    pub fn translation_delta(&self, delta_seconds: f32) -> Option<Vec3> {
        if !matches!(self.kind, BlockAnimationKind::Move) {
            return None;
        }
        let from = self
            .from
            .translation
            .lerp(self.to.translation, self.fraction(self.elapsed));
        let to = self.from.translation.lerp(
            self.to.translation,
            self.fraction(self.elapsed + delta_seconds),
        );
        Some(to - from)
    }
}

impl WeldSpark {
    /// 创建沿给定方向衰减的火星，并保存初始长宽比例。
    pub fn with_scale(velocity: Vec3, duration: f32, delay: f32, scale: Vec3) -> Self {
        Self {
            velocity,
            scale,
            elapsed: 0.0,
            duration,
            delay: delay.max(0.0),
        }
    }
}

impl WeldBurstParticle {
    pub fn new(
        origin: Vec3,
        dir: Vec3,
        target_radius: f32,
        duration: f32,
        delay: f32,
        size: f32,
    ) -> Self {
        Self {
            origin,
            dir,
            target_radius,
            elapsed: 0.0,
            duration,
            delay: delay.max(0.0),
            size,
        }
    }
}

pub fn animate_blocks(
    time: Res<Time>,
    simulation: Res<crate::game::state::SimulationState>,
    camera: Query<&GlobalTransform, With<crate::game::cameras::WorldViewCamera>>,
    mut commands: Commands,
    mut blocks: Query<(Entity, &mut Transform, &mut AnimatedBlock)>,
    mut pushers: Query<
        (Entity, &mut Transform, &mut AnimatedPusher),
        (
            Without<AnimatedBlock>,
            Without<SpinningDrillHead>,
            Without<BreakDebrisParticle>,
        ),
    >,
    mut drill_heads: Query<
        &mut Transform,
        (
            With<SpinningDrillHead>,
            Without<AnimatedBlock>,
            Without<AnimatedPusher>,
            Without<WeldSpark>,
            Without<WeldBurstParticle>,
            Without<LaserBeamBurst>,
            Without<BreakDebrisParticle>,
        ),
    >,
    mut sparks: Query<
        (Entity, &mut Transform, &mut WeldSpark),
        (
            Without<AnimatedBlock>,
            Without<AnimatedPusher>,
            Without<SpinningDrillHead>,
            Without<WeldBurstParticle>,
            Without<LaserBeamBurst>,
            Without<BreakDebrisParticle>,
        ),
    >,
    mut weld_bursts: Query<
        (
            Entity,
            &mut Transform,
            &mut WeldBurstParticle,
            &mut Visibility,
        ),
        (
            Without<AnimatedBlock>,
            Without<AnimatedPusher>,
            Without<SpinningDrillHead>,
            Without<WeldSpark>,
            Without<LaserBeamBurst>,
            Without<BreakDebrisParticle>,
        ),
    >,
    mut debris: Query<
        (Entity, &mut Transform, &mut BreakDebrisParticle),
        (
            Without<AnimatedBlock>,
            Without<AnimatedPusher>,
            Without<SpinningDrillHead>,
            Without<WeldSpark>,
            Without<WeldBurstParticle>,
            Without<LaserBeamBurst>,
        ),
    >,
    mut laser_beams: Query<
        (Entity, &mut Transform, &mut LaserBeamBurst),
        (
            Without<AnimatedBlock>,
            Without<AnimatedPusher>,
            Without<SpinningDrillHead>,
            Without<WeldSpark>,
            Without<WeldBurstParticle>,
            Without<BreakDebrisParticle>,
        ),
    >,
) {
    for (entity, mut transform, mut animation) in &mut blocks {
        animation.elapsed += time.delta_secs();
        *transform = animation.transform();
        if animation.elapsed >= animation.timing.duration {
            commands.entity(entity).remove::<AnimatedBlock>();
        }
    }

    for (entity, mut transform, mut animation) in &mut pushers {
        animation.elapsed += time.delta_secs();
        let t = (animation.elapsed / animation.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
        let extension = animation.from_extension.lerp(animation.to_extension, t);
        transform.translation = animation.base_translation
            + animation.direction * (extension * animation.extension_factor);

        if t >= 1.0 {
            transform.translation = animation.base_translation
                + animation.direction * (animation.to_extension * animation.extension_factor);
            commands.entity(entity).remove::<AnimatedPusher>();
        }
    }

    if simulation.is_active() {
        // 约每模拟回合转两圈
        let delta = time.delta_secs() * (std::f32::consts::TAU * 2.0 / SIMULATION_TURN_SECONDS);
        for mut transform in &mut drill_heads {
            transform.rotate_local_z(delta);
        }
    }

    for (entity, mut transform, mut spark) in &mut sparks {
        let previous_active = (spark.elapsed - spark.delay).max(0.0);
        spark.elapsed += time.delta_secs();
        if spark.elapsed < spark.delay {
            transform.scale = Vec3::ZERO;
            continue;
        }
        let active = spark.elapsed - spark.delay;
        let t = (active / spark.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
        transform.translation += spark.velocity * (active - previous_active);
        transform.scale = spark.scale * (1.0 - t);

        if t >= 1.0 {
            commands.entity(entity).despawn();
        }
    }

    for (entity, mut transform, mut particle, mut visibility) in &mut weld_bursts {
        particle.elapsed += time.delta_secs();
        if particle.elapsed < particle.delay {
            continue;
        }
        if *visibility == Visibility::Hidden {
            *visibility = Visibility::Inherited;
        }
        let active = particle.elapsed - particle.delay;
        let t = (active / particle.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
        // 火星先快后慢，长度和宽度逐渐收拢。
        let eased = 1.0 - (1.0 - t) * (1.0 - t);
        let radius = particle.target_radius * eased;
        transform.translation = particle.origin + particle.dir * radius;
        let fade = (1.0 - t).max(0.0);
        transform.scale = Vec3::new(3.4 * fade, fade.sqrt(), 1.0) * particle.size;

        if t >= 1.0 {
            commands.entity(entity).despawn();
        }
    }

    let camera_pos = camera
        .iter()
        .next()
        .map(|t| t.translation())
        .unwrap_or(Vec3::ZERO);
    let dt = time.delta_secs();
    for (entity, mut transform, mut particle) in &mut debris {
        particle.elapsed += dt;
        if particle.elapsed >= particle.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        transform.translation = particle.origin + particle.velocity * particle.elapsed
            - Vec3::Y * (9.0 * particle.elapsed * particle.elapsed);
        let to_cam = (camera_pos - transform.translation).normalize_or_zero();
        if to_cam != Vec3::ZERO {
            transform.rotation = Quat::from_rotation_arc(Vec3::Z, to_cam);
        }
        let life_t = (particle.elapsed / particle.lifetime.max(f32::EPSILON)).clamp(0.0, 1.0);
        if life_t > 0.7 {
            transform.scale = Vec3::splat(particle.size * ((1.0 - life_t) / 0.3));
        }
    }

    for (entity, mut transform, mut beam) in &mut laser_beams {
        beam.elapsed += time.delta_secs();
        let t = (beam.elapsed / beam.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
        let thickness = (1.0 - t).max(0.0);
        beam.apply(thickness, &mut transform);

        if t >= 1.0 {
            commands.entity(entity).despawn();
        }
    }
}

/// 模拟运行时滚动传送带皮带 UV（独立系统，避免与 animate_blocks 的 Transform 查询冲突）
pub(crate) fn scroll_conveyor_belts(
    time: Res<Time>,
    mode: Res<State<crate::game::state::GameMode>>,
    simulation: Res<crate::game::state::SimulationState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    belts: Query<
        (
            &MeshMaterial3d<StandardMaterial>,
            Option<&crate::game::world::rendering::ReflectionSource>,
        ),
        With<ScrollingConveyorBelt>,
    >,
) {
    let showcase_running = *mode.get() == crate::game::state::GameMode::StartMenu;
    if !simulation.running && !showcase_running {
        return;
    }
    // 皮带动画的速度，数字越大，速度越慢。
    const BELT_WORLD_PER_V: f32 = 1.21;
    let speed = if simulation.running {
        simulation.speed.max(0.001)
    } else {
        1.0
    };
    let delta_v = time.delta_secs() * speed * (crate::game::blocks::BLOCK_SIZE / BELT_WORLD_PER_V)
        / SIMULATION_TURN_SECONDS;
    let mut updated = std::collections::HashSet::new();
    for (handle, reflected) in &belts {
        let handle =
            crate::game::world::rendering::ReflectionSource::original(reflected, &handle.0);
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
pub fn update_lifter_disk_glow(
    simulation: Res<crate::game::state::SimulationState>,
    presentation: Res<crate::sim_bridge::SimulationPresentationState>,
    world: Res<crate::game::world::grid::WorldBlocks>,
    mut disks: Query<(&LifterDiskGlow, &mut MeshMaterial3d<StandardMaterial>)>,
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

    if !active {
        for (glow, mut material) in &mut disks {
            if material.0 != glow.idle {
                material.0 = glow.idle.clone();
            }
        }
        return;
    }

    let id_to_pos: std::collections::HashMap<_, _> = world
        .blocks()
        .iter()
        .map(|(pos, block)| (block.id, *pos))
        .collect();
    for (glow, mut material) in &mut disks {
        let lit = id_to_pos
            .get(&glow.block_id)
            .is_some_and(|pos| !presentation.last_powered_devices.contains(pos));
        let target = if lit { &glow.lit } else { &glow.idle };
        if material.0 != *target {
            material.0 = target.clone();
        }
    }
}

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

/// 从半途创建或逐帧走到同一进度，都应得到同一条运动轨迹。
#[test]
fn block_pose_matches_resumed_motion_at_each_phase() {
    use crate::game::blocks::BlockKind;
    let data = BlockData::new(BlockKind::Conveyor, Facing::North);
    let timing = AnimationTiming::edit();
    for kind in [
        BlockAnimationKind::Move,
        BlockAnimationKind::Rotate {
            pivot: IVec3::ZERO,
            clockwise: true,
        },
        BlockAnimationKind::SpawnScale,
    ] {
        let motion = BlockAnimation {
            block_id: data.id,
            from_pos: IVec3::X,
            to_pos: IVec3::Z,
            from_facing: Facing::North,
            to_facing: Facing::East,
            kind,
            duration: None,
            progress: None,
        };
        let model_pose = |pos, facing| block_pose(data, pos, facing, false);
        let mut running = AnimatedBlock::new(motion, timing, model_pose);
        for progress in [0., 0.5, 1.] {
            let resumed = AnimatedBlock::new(
                BlockAnimation {
                    progress: Some(progress),
                    ..motion
                },
                timing,
                model_pose,
            );
            running.elapsed = timing.duration * progress;
            let pose = resumed.transform();
            assert_eq!(pose, running.transform());
            let expected = match kind {
                BlockAnimationKind::Rotate { pivot, clockwise } => {
                    rotate_world_pos_y(grid_to_world(IVec3::X), pivot, clockwise, progress)
                }
                _ => grid_to_world(IVec3::X).lerp(grid_to_world(IVec3::Z), progress),
            };
            assert!(pose.translation.abs_diff_eq(expected, 1e-5));
            assert_eq!(
                pose.scale,
                if matches!(kind, BlockAnimationKind::SpawnScale) {
                    Vec3::splat(progress)
                } else {
                    Vec3::ONE
                }
            );
        }
    }
}
