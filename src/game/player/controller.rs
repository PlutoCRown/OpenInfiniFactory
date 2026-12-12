use crate::game::blocks::{BlockData, BlockKind};
use crate::shared::config::{GameConfig, alt_modifier_pressed, shift_modifier_pressed};
use crate::shared::save::PlayerSave;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow, WindowFocused};

use crate::game::scene_blocks::SceneBlockRegistry;
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::world::animation::{AnimatedBlock, CutMaterial, conveyor_distance};
use crate::game::world::grid::{WorldBlocks, grid_to_world};
use crate::game::world::rendering::BlockEntity;

/// 站立时的视点高度。
pub const EYE_HEIGHT: f32 = 1.7;
/// 水平碰撞半径。
pub const PLAYER_RADIUS: f32 = 0.28;
/// 玩家附近正在平移的方块碰撞代理。
struct DynamicBlockCollision {
    target: IVec3,
    bounds: Bounds,
    delta: Vec3,
}

/// 玩家最低视点高度。
const SPAWN_EYE_Y: f32 = 1.0 + EYE_HEIGHT + 0.08;
/// 步行速度。
const PLAYER_SPEED: f32 = 5.5;
/// 飞行速度。
const FLY_SPEED: f32 = 7.0;
/// 飞行松开移动键后的惯性：0.5 秒内线性减速滑过约 0.5 格
const FLY_DRIFT_DURATION: f32 = 0.5;
/// 飞行松手后的漂移距离。
const FLY_DRIFT_DISTANCE: f32 = 0.5;
/// 基础重力加速度。
const GRAVITY: f32 = 18.0;
/// 跳跃时眼睛相对起点的最大抬升。
const ONE_BLOCK_JUMP_HEIGHT: f32 = 1.5;
/// 双击跳跃切换飞行的时间窗口。
const DOUBLE_TAP_WINDOW: f32 = 0.28;
/// 网格碰撞边界容差。
const AABB_EPSILON: f32 = 0.001;
/// 水平被挡时允许的最大抬升（斜坡/半砖）；整格高墙仍需跳
const STEP_HEIGHT: f32 = 0.55;
/// 鼠标视角基础灵敏度，X/Y 轴倍率由设置中的 mouse_sensitivity_x/y 控制。
const BASE_MOUSE_SENSITIVITY: f32 = 0.0025;
/// 飞行惯性只在有输入或尚未滑停时存在。
#[derive(Clone, Copy)]
enum Drift {
    Held(Vec3),
    Coasting(Vec3, f32),
}

/// 玩家第一人称视角及移动状态
#[derive(Component)]
pub struct FlyCamera {
    yaw: f32,
    pitch: f32,
    velocity_y: f32,
    grounded: bool,
    flying: bool,
    last_space_press: f32,
    drift: Option<Drift>,
}

impl Default for FlyCamera {
    /// 初始化相机朝向及静止状态。
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -0.15,
            velocity_y: 0.0,
            grounded: false,
            flying: false,
            last_space_press: -10.0,
            drift: None,
        }
    }
}

impl FlyCamera {
    /// 由当前偏航和俯仰生成玩家视角旋转
    pub(crate) fn view_rotation(&self) -> Quat {
        Quat::from_axis_angle(Vec3::Y, self.yaw) * Quat::from_axis_angle(Vec3::X, self.pitch)
    }
}

/// 保存玩家视角和飞行状态。
pub fn capture_player_save(camera: &FlyCamera, transform: &Transform) -> PlayerSave {
    PlayerSave {
        x: transform.translation.x,
        y: transform.translation.y,
        z: transform.translation.z,
        yaw: camera.yaw,
        pitch: camera.pitch,
        flying: camera.flying,
    }
}

/// 还原视角并清除上一次游玩的运动状态。
pub fn apply_player_save(camera: &mut FlyCamera, transform: &mut Transform, save: &PlayerSave) {
    transform.translation = Vec3::new(save.x, save.y, save.z);
    *camera = FlyCamera {
        yaw: save.yaw,
        pitch: save.pitch,
        flying: save.flying,
        ..default()
    };
    transform.rotation = camera.view_rotation();
}

/// 消费载入存档时暂存的玩家出生位置。
pub fn apply_pending_player_spawn(
    mut pending: ResMut<crate::game::state::PendingPlayerSpawn>,
    mut player: Query<(&mut FlyCamera, &mut Transform)>,
) {
    if let Some(save) = pending.0.take()
        && let Ok((mut camera, mut transform)) = player.single_mut()
    {
        apply_player_save(&mut camera, &mut transform, &save);
    }
}

/// 回合提交后新动画会立即推进一帧，补上玩家移动阶段尚未出现的平移。
pub(crate) fn follow_new_block_motion(
    time: Res<Time>,
    gate: GameplayPlayGate,
    world: Res<WorldBlocks>,
    registry: Res<SceneBlockRegistry>,
    mut player: Query<(&FlyCamera, &mut Transform)>,
    animated_blocks: Query<
        (&Transform, &BlockEntity, &AnimatedBlock),
        (Without<FlyCamera>, Without<CutMaterial>),
    >,
) {
    if !gate.allows_active_play() || !gate.simulation.is_active() {
        return;
    }
    let Ok((camera, mut transform)) = player.single_mut() else {
        return;
    };
    if camera.flying {
        return;
    }
    let mut scene = CollisionScene {
        world: &world,
        registry: &registry,
        dynamic: Vec::new(),
    };
    // 复用实体时动画组件会被覆盖，不能用 Added 判断是否刚开始。
    scene.sample_motion(
        transform.translation,
        time.delta_secs(),
        animated_blocks
            .iter()
            .filter(|(_, _, motion)| motion.elapsed == 0.0),
    );
    scene.apply_motion(&mut transform.translation);
}

/// 依次结算平台推动、水平输入和垂直运动。
pub(crate) fn camera_move(
    time: Res<Time>,
    input: Res<crate::game::input::GameplayInputState>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<GameConfig>,
    gate: GameplayPlayGate,
    world: Res<WorldBlocks>,
    scene_registry: Res<SceneBlockRegistry>,
    mut query: Query<(&mut FlyCamera, &mut Transform)>,
    animated_blocks: Query<
        (&Transform, &BlockEntity, &AnimatedBlock),
        (Without<FlyCamera>, Without<CutMaterial>),
    >,
) {
    if !gate.allows_active_play() {
        return;
    }

    let Ok((mut camera, mut transform)) = query.single_mut() else {
        return;
    };

    let simulation = &gate.simulation;
    let dt = time.delta_secs();
    let pos = &mut transform.translation;
    let mut scene = CollisionScene {
        world: &world,
        registry: &scene_registry,
        dynamic: Vec::new(),
    };
    if simulation.is_active() {
        scene.sample_motion(*pos, dt, &animated_blocks);
    }
    if !camera.flying {
        scene.apply_motion(pos);
        if simulation.running {
            let feet = Bounds::player(*pos).feet();
            let conveyor = scene
                .static_hits(feet, feet.min.y.floor() as i32 - 1)
                .find_map(|(_, b)| match b.kind {
                    BlockKind::Conveyor => Some(b.facing.forward_ivec3()),
                    BlockKind::ReverseConveyor => Some(-b.facing.forward_ivec3()),
                    _ => None,
                });
            if let Some(dir) = conveyor {
                let distance = conveyor_distance(dt, simulation.speed);
                scene.sweep_aabb(pos, dir.as_vec3() * distance, false, false);
            }
        }
    }
    let now = time.elapsed_secs();

    if input.jump.just_pressed {
        if now - camera.last_space_press <= DOUBLE_TAP_WINDOW {
            camera.flying = !camera.flying;
            camera.velocity_y = 0.0;
            camera.grounded = false;
            camera.drift = None;
        } else if camera.grounded {
            camera.velocity_y =
                (2.0 * GRAVITY * settings.gravity_scale * ONE_BLOCK_JUMP_HEIGHT).sqrt();
            camera.grounded = false;
        }
        camera.last_space_press = now;
    }

    let yaw = Quat::from_rotation_y(camera.yaw);
    let direction = (yaw * Vec3::NEG_Z) * input.move_axis.y + (yaw * Vec3::X) * input.move_axis.x;
    if direction.length_squared() > 0.0 {
        let dir = direction.normalize();
        let speed = if camera.flying {
            FLY_SPEED
        } else {
            PLAYER_SPEED
        };
        camera.drift = camera.flying.then_some(Drift::Held(dir));
        scene.sweep_aabb(
            pos,
            dir * speed * dt,
            true,
            camera.grounded && !camera.flying,
        );
    } else if let Some(drift) = camera.drift.take() {
        // 只在松手瞬间检查 Shift，已经开始的惯性不受后续按键影响。
        let (dir, remaining) = match drift {
            Drift::Held(_) if shift_modifier_pressed(&keys) => (Vec3::ZERO, 0.0),
            Drift::Held(dir) => (dir, FLY_DRIFT_DURATION),
            Drift::Coasting(dir, remaining) => (dir, remaining),
        };
        let step = dt.min(remaining);
        let speed =
            (2.0 * FLY_DRIFT_DISTANCE / FLY_DRIFT_DURATION) * (remaining / FLY_DRIFT_DURATION);
        scene.sweep_aabb(pos, dir * speed * step, true, false);
        if remaining > step {
            camera.drift = Some(Drift::Coasting(dir, remaining - step));
        }
    }
    let speed = if camera.flying {
        (i8::from(input.fly_up) - i8::from(input.fly_down)) as f32 * FLY_SPEED
    } else {
        camera.velocity_y -= GRAVITY * settings.gravity_scale * dt;
        camera.velocity_y
    };
    let before = pos.y;
    scene.sweep_aabb(pos, Vec3::Y * speed * dt, false, false);
    if camera.flying {
        if speed < 0. && (pos.y == before || scene.supported(*pos)) {
            camera.flying = false;
            camera.grounded = true;
            camera.velocity_y = 0.;
            camera.drift = None;
        }
    } else {
        if pos.y == before && speed <= 0. {
            camera.velocity_y = 0.;
        }
        camera.grounded = !(pos.y != before && speed > 0.) && scene.supported(*pos);
    }
    if pos.y < SPAWN_EYE_Y {
        pos.y = SPAWN_EYE_Y;
        camera.velocity_y = 0.;
        camera.grounded = true;
    }
}

/// 按视角灵敏度更新镜头旋转。
pub fn camera_look(
    keys: Res<ButtonInput<KeyCode>>,
    input: Res<crate::game::input::GameplayInputState>,
    gate: GameplayPlayGate,
    settings: Res<GameConfig>,
    mut query: Query<(&mut FlyCamera, &mut Transform)>,
) {
    let delta = input.look_delta;
    if delta == Vec2::ZERO || !gate.allows_active_play() || alt_modifier_pressed(&keys) {
        return;
    }
    let Ok((mut camera, mut transform)) = query.single_mut() else {
        return;
    };

    camera.yaw -= delta.x * BASE_MOUSE_SENSITIVITY * settings.mouse_sensitivity_x;
    camera.pitch = (camera.pitch - delta.y * BASE_MOUSE_SENSITIVITY * settings.mouse_sensitivity_y)
        .clamp(-1.45, 1.45);
    transform.rotation = camera.view_rotation();
}

/// 锁鼠回中后的视角基准：下一次非零 MouseMotion 只同步基准，不转镜头
#[derive(Resource, Default)]
pub struct MouseLookBaseline {
    pub resync_on_next_motion: bool,
}

/// 根据焦点、平台和当前玩法状态同步指针锁定。
pub fn sync_cursor_grab(
    launch: Option<Res<crate::shared::launch::LaunchOptions>>,
    keys: Res<ButtonInput<KeyCode>>,
    touch: Res<crate::shared::touch_profile::TouchProfile>,
    gate: GameplayPlayGate,
    mut look_baseline: ResMut<MouseLookBaseline>,
    mut focus_events: MessageReader<WindowFocused>,
    mut windows: Query<(Entity, &mut Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    let Ok((window_entity, mut window, mut cursor)) = windows.single_mut() else {
        return;
    };

    // 快捷键失焦后再点回窗口时，系统光标可能仍在窗外；需要重新回中
    let regained_focus = focus_events
        .read()
        .any(|event| event.window == window_entity && event.focused);

    let benchmark = launch.is_some_and(|launch| launch.benchmark_render);
    // 后台窗口与自动基准都不应捕获桌面鼠标，触屏也始终保留系统光标。
    let lock = !touch.enabled
        && !benchmark
        && window.focused
        && gate.allows_active_play()
        && !alt_modifier_pressed(&keys);
    if lock && (cursor.grab_mode != CursorGrabMode::Locked || regained_focus) {
        let center = window.size() * 0.5;
        window.set_cursor_position(Some(center));
        look_baseline.resync_on_next_motion = true;
    }
    cursor.grab_mode = if lock {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    cursor.visible = !lock;
}

/// 传送时保留玩家相对传送门的偏移。
pub fn teleport_player_preserve_offset(
    source: IVec3,
    partner: IVec3,
    transform: &mut Transform,
    camera: &mut FlyCamera,
) {
    let offset = transform.translation - grid_to_world(source);
    transform.translation = grid_to_world(partner) + offset;
    camera.velocity_y = 0.0;
}

/// 放置方块前检查它是否与玩家相交。
pub fn player_intersects_block(position: Vec3, block: IVec3) -> bool {
    Bounds::player(position).intersects(Bounds::block(block))
}

/// 返回玩家碰撞盒，供调试视图绘制。
pub fn player_collision_box(position: Vec3) -> (Vec3, Vec3) {
    let bounds = Bounds::player(position);
    (bounds.min, bounds.max)
}

/// 玩家、脚底探针与方块共用的轴对齐包围盒。
#[derive(Clone, Copy)]
struct Bounds {
    min: Vec3,
    max: Vec3,
}

impl Bounds {
    /// 由眼睛位置推导玩家占用空间。
    fn player(eye: Vec3) -> Self {
        Self {
            min: eye - Vec3::new(PLAYER_RADIUS, EYE_HEIGHT, PLAYER_RADIUS),
            max: eye + Vec3::new(PLAYER_RADIUS, -0.05, PLAYER_RADIUS),
        }
    }

    /// 获取一个完整方块的包围盒。
    fn block(pos: IVec3) -> Self {
        Self {
            min: pos.as_vec3(),
            max: pos.as_vec3() + Vec3::ONE,
        }
    }

    /// 从玩家底面向下探测支撑。
    fn feet(self) -> Self {
        Self {
            min: self.min - Vec3::Y * 0.04,
            max: self.max.with_y(self.min.y),
        }
    }

    /// 平移包围盒以预测动态方块下一帧位置。
    fn shift(self, delta: Vec3) -> Self {
        Self {
            min: self.min + delta,
            max: self.max + delta,
        }
    }

    /// 严格相交，贴面不算穿入。
    fn intersects(self, other: Self) -> bool {
        self.min.cmplt(other.max).all() && self.max.cmpgt(other.min).all()
    }

    /// 计算交叠体积，允许玩家从已卡入的方块逐步退出。
    fn overlap(self, other: Self) -> f32 {
        let d = (self.max.min(other.max) - self.min.max(other.min)).max(Vec3::ZERO);
        d.x * d.y * d.z
    }

    /// 三角形分离轴检测，用于非整格的场景碰撞网格。
    fn hits_triangle(self, [a, b, c]: [Vec3; 3]) -> bool {
        if !self.intersects(Self {
            min: a.min(b).min(c),
            max: a.max(b).max(c),
        }) {
            return false;
        }
        let center = (self.min + self.max) * 0.5;
        let extents = (self.max - self.min) * 0.5;
        let [a, b, c] = [a, b, c].map(|v| v - center);
        let edges = [b - a, c - b, a - c];
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let overlaps = |axis: Vec3| {
            if axis.length_squared() < 1e-12 {
                return true;
            }
            let [p, q, r] = [a, b, c].map(|v| v.dot(axis));
            let radius = extents.dot(axis.abs());
            p.max(q).max(r) >= -radius && p.min(q).min(r) <= radius
        };
        axes.into_iter().all(overlaps)
            && overlaps(edges[0].cross(edges[1]))
            && edges
                .into_iter()
                .all(|edge| axes.into_iter().all(|axis| overlaps(axis.cross(edge))))
    }
}

/// 同一帧所有位移共用的静态网格、模型碰撞面和移动方块。
struct CollisionScene<'a> {
    world: &'a WorldBlocks,
    registry: &'a SceneBlockRegistry,
    dynamic: Vec<DynamicBlockCollision>,
}

impl CollisionScene<'_> {
    /// 从动画当前姿态取样玩家附近的碰撞盒和本帧位移。
    fn sample_motion<'a>(
        &mut self,
        pos: Vec3,
        dt: f32,
        animated_blocks: impl IntoIterator<Item = (&'a Transform, &'a BlockEntity, &'a AnimatedBlock)>,
    ) {
        let radius = Vec3::splat(2.5);
        for (transform, entity, animation) in animated_blocks {
            let Some(delta) = animation.translation_delta(dt) else {
                continue;
            };
            let min = transform.translation - Vec3::splat(0.5);
            let max = transform.translation + Vec3::splat(0.5);
            // 仅采样当前帧扫过玩家附近的有碰撞方块。
            if max.max(max + delta).cmplt(pos - radius).any()
                || min.min(min + delta).cmpgt(pos + radius).any()
            {
                continue;
            }
            let solid = |b: &BlockData| b.id == entity.id && b.kind.has_collision();
            if self.world.blocks().get(&entity.pos).is_some_and(solid)
                || self.world.blocks().values().any(solid)
            {
                self.dynamic.push(DynamicBlockCollision {
                    target: entity.pos,
                    bounds: Bounds { min, max },
                    delta,
                });
            }
        }
    }

    /// 让玩家随脚下方块移动，并处理迎面推来的方块。
    fn apply_motion(&self, pos: &mut Vec3) {
        // 承载与侧推共享移动前的探测位置，每种推动只取首个命中。
        let body = Bounds::player(*pos);
        let support = body.feet();
        let carrier = self.dynamic.iter().find(|b| support.intersects(b.bounds));
        let push = self
            .dynamic
            .iter()
            .find(|b| body.intersects(b.bounds.shift(b.delta)));
        for block in [carrier, push].into_iter().flatten() {
            self.sweep_aabb(pos, block.delta, false, false);
        }
    }

    /// 按 X、Y、Z 顺序查询相交静态格，跳过已经由动画接管的落点。
    fn static_hits(
        &self,
        bounds: Bounds,
        min_y: i32,
    ) -> impl Iterator<Item = (IVec3, BlockData)> + '_ {
        let lo = bounds.min.floor().as_ivec3();
        let hi = (bounds.max - Vec3::splat(AABB_EPSILON)).floor().as_ivec3();
        (lo.x..=hi.x)
            .flat_map(move |x| {
                (min_y..=hi.y).flat_map(move |y| (lo.z..=hi.z).map(move |z| IVec3::new(x, y, z)))
            })
            .filter_map(move |pos| {
                let block = *self.world.blocks().get(&pos)?;
                if !block.kind.has_collision() || self.dynamic.iter().any(|b| b.target == pos) {
                    return None;
                }
                let hit = if let Some(tris) = self.registry.collision_tris(block.kind) {
                    let rot = Quat::from_rotation_y(block.facing.yaw());
                    tris.iter()
                        .any(|tri| bounds.hits_triangle(tri.map(|v| grid_to_world(pos) + rot * v)))
                } else {
                    bounds.intersects(Bounds::block(pos))
                };
                hit.then_some((pos, block))
            })
    }

    /// 合并静态和动态碰撞查询，支撑探测忽略地面以下的格子。
    fn collides(&self, bounds: Bounds, min_y: i32) -> bool {
        self.static_hits(bounds, min_y).next().is_some()
            || self.dynamic.iter().any(|b| bounds.intersects(b.bounds))
    }

    /// 检查脚底是否有支撑面。
    fn supported(&self, pos: Vec3) -> bool {
        let feet = Bounds::player(pos).feet();
        feet.max.y >= AABB_EPSILON && self.collides(feet, (feet.min.y.floor() as i32).max(0))
    }

    /// 静态模型按顶点外包盒计分，移动方块按当前帧位置计分。
    fn overlap(&self, body: Bounds) -> f32 {
        let hits = self
            .static_hits(body, body.min.y.floor() as i32)
            .map(|(pos, block)| {
                let Some(tris) = self.registry.collision_tris(block.kind) else {
                    return Bounds::block(pos);
                };
                let rot = Quat::from_rotation_y(block.facing.yaw());
                let mut bounds = Bounds {
                    min: Vec3::splat(f32::INFINITY),
                    max: Vec3::splat(f32::NEG_INFINITY),
                };
                for &v in tris.iter().flatten() {
                    let p = grid_to_world(pos) + rot * v;
                    bounds.min = bounds.min.min(p);
                    bounds.max = bounds.max.max(p);
                }
                bounds
            });
        hits.chain(self.dynamic.iter().map(|b| b.bounds))
            .map(|b| body.overlap(b))
            .sum()
    }

    /// 逐轴求解，沿用 X、Z、贴地、Y 的顺序和每轴独立的脱困阈值。
    fn sweep_aabb(&self, pos: &mut Vec3, delta: Vec3, step: bool, snap: bool) {
        for axis in [0, 2, 1] {
            if axis == 1 && snap {
                let blocked = |p| {
                    let body = Bounds::player(p);
                    self.collides(body, body.min.y.floor() as i32)
                };
                let below = *pos - Vec3::Y * STEP_HEIGHT;
                if !blocked(*pos) && (blocked(below) || self.supported(below + Vec3::Y * 0.02)) {
                    let (drop, _) = step_boundary(|h| blocked(*pos - Vec3::Y * h));
                    pos.y = pos.y - drop + AABB_EPSILON * 2.;
                }
            }
            if delta[axis] == 0. {
                continue;
            }
            let mut next = *pos;
            next[axis] += delta[axis];
            let current = Bounds::player(*pos);
            let mut overlap = None;
            let mut allowed = |p| {
                let body = Bounds::player(p);
                if !self.collides(body, body.min.y.floor() as i32) {
                    return true;
                }
                let score = *overlap.get_or_insert_with(|| self.overlap(current));
                score > 0. && self.overlap(body) < score
            };
            if allowed(next) {
                *pos = next;
            } else if step
                && axis != 1
                && delta[axis].abs() > AABB_EPSILON
                && allowed(next + Vec3::Y * STEP_HEIGHT)
            {
                let (_, rise) = step_boundary(|h| allowed(next + Vec3::Y * h));
                *pos = next + Vec3::Y * rise;
            }
        }
    }
}

/// 二分找出抬阶或贴地时的临界高度。
fn step_boundary(mut crossed: impl FnMut(f32) -> bool) -> (f32, f32) {
    let (mut lo, mut hi) = (0., STEP_HEIGHT);
    for _ in 0..12 {
        let mid = (lo + hi) * 0.5;
        if crossed(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    (lo, hi)
}
