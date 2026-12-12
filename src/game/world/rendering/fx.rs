use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::game::simulation::{LaserBeam, LaserBeamStop, core::PresentationPhase};
use crate::game::world::animation::Tween;
use crate::game::world::grid::{WorldBlocks, grid_to_world, world_to_grid};
use crate::game::world::render_assets::WorldRenderAssets;
use oif_sim::simulation::core::TurnOutput;

/// 生命周期组件同时供关卡清理、橱窗归属及逐帧采样使用。
pub(crate) type SceneEffect = Tween<EffectPath>;

/// 短时特效的采样参数，统一在播放完毕时销毁实体。
#[derive(Clone, Copy)]
pub(crate) enum EffectPath {
    Beam {
        center: Vec3,
        length: f32,
    },
    Spark {
        velocity: Vec3,
        scale: Vec3,
    },
    Burst {
        origin: Vec3,
        radial: Vec3,
        drop_distance: f32,
    },
    Debris {
        bottom: Vec3,
        velocity: Vec3,
        size: f32,
        flight_time: f32,
    },
}

/// 逐帧取样特效，碎片按解析弹道飞行并始终面向主摄像机。
pub(super) fn animate_effects(
    time: Res<Time>,
    camera: Query<&GlobalTransform, With<crate::game::cameras::WorldViewCamera>>,
    mut commands: Commands,
    mut effects: Query<(Entity, &mut Transform, &mut Visibility, &mut SceneEffect)>,
) {
    // 所有碎片与屏幕平行，避免逐片朝向相机位置时出现不同的倾角。
    let billboard_rotation = camera
        .iter()
        .next()
        .map_or(Quat::IDENTITY, GlobalTransform::rotation);
    for (entity, mut pose, mut visibility, mut effect) in &mut effects {
        let previous = effect.elapsed.max(0.0);
        let finished = effect.tick(time.delta_secs());
        if effect.elapsed < 0.0 {
            pose.scale = Vec3::ZERO;
            continue;
        }
        if finished {
            commands.entity(entity).despawn();
            continue;
        }
        let t = effect.progress();
        let fade = 1.0 - t;
        let elapsed = effect.elapsed;
        match effect.path {
            EffectPath::Beam { center, length } => {
                pose.translation = center;
                pose.scale = Vec3::new(fade, fade, length);
            }
            EffectPath::Spark { velocity, scale } => {
                pose.translation += velocity * (elapsed - previous);
                pose.scale = scale * fade;
            }
            EffectPath::Burst {
                origin,
                radial,
                drop_distance,
            } => {
                if *visibility == Visibility::Hidden {
                    *visibility = Visibility::Inherited;
                }
                // 径向速度按剩余时间的平方衰减，重力让末段轨迹逐渐向下弯。
                let fall = Vec3::Y * drop_distance;
                pose.translation = origin + radial * (1.0 - fade * fade * fade) - fall * t * t;
                // 沿轨迹切线摆放火星，减速后收成仍然可见的光点。
                let tangent = radial * (3.0 * fade * fade) - fall * (2.0 * t);
                if let Some(direction) = tangent.try_normalize() {
                    pose.rotation = Quat::from_rotation_arc(Vec3::X, direction);
                }
                pose.scale = Vec3::new(1.0 + 2.4 * fade * fade, 1.0, 1.0) * (0.055 * fade.sqrt());
            }
            EffectPath::Debris {
                bottom,
                velocity,
                size,
                flight_time,
            } => {
                let flight = elapsed.min(flight_time);
                let width = size * (fade / 0.3).min(1.0);
                pose.translation =
                    bottom + velocity * flight + Vec3::Y * (width * 0.5 - 9.0 * flight * flight);
                pose.scale = Vec3::splat(width);
                if elapsed > flight_time {
                    // 落地后只向上轻弹一次，缩小时让碎片底边贴着地面。
                    let bounce = (elapsed - flight_time).min(0.14);
                    pose.translation.y += 9.0 * bounce * (0.14 - bounce);
                }
                pose.rotation = billboard_rotation;
            }
        }
    }
}

/// 单种特效每回合最多采样的事件数，避免同拍触发时挤满渲染队列。
const MAX_BURSTS_PER_TURN: usize = 32;

/// 保留覆盖整个事件列表的样本，避免大产线只显示第一组特效。
fn sampled_bursts<T>(events: &[T]) -> impl Iterator<Item = &T> {
    let count = events.len().min(MAX_BURSTS_PER_TURN);
    (0..count).map(move |index| &events[index * events.len() / count])
}

/// 初始化可共享的 4×4 UV 网格，粒子尺寸由实例变换控制。
pub(crate) fn debris_quads(meshes: &mut Assets<Mesh>) -> [Handle<Mesh>; 16] {
    std::array::from_fn(|cell| {
        let u = (cell % 4) as f32 * 0.25;
        let v = (cell / 4) as f32 * 0.25;
        let mut quad = Mesh::from(Rectangle::new(1.0, 1.0));
        // 保留引擎的顶点次序和绕序，仅将矩形原有 UV 缩放到对应图块。
        if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
            quad.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        {
            for [x, y] in uvs {
                *x = *x * 0.25 + u;
                *y = *y * 0.25 + v;
            }
        }
        meshes.add(quad)
    })
}

/// 激光杆默认长度（用于按实际距离缩放）
const LASER_BEAM_LENGTH: f32 = 0.55;

/// 由激光束数据算出世界空间起终点
fn laser_beam_segment(beam: &LaserBeam) -> (Vec3, Vec3) {
    let dir = beam.direction.as_vec3();
    let hit = beam.pos + beam.direction * beam.range;
    let start = if beam.emits_from_center {
        grid_to_world(beam.pos)
    } else {
        grid_to_world(beam.pos) + dir * 0.5
    };
    let end = match beam.stop {
        LaserBeamStop::Mirror => grid_to_world(hit),
        LaserBeamStop::Solid => grid_to_world(hit) - dir * 0.5,
        LaserBeamStop::Open => grid_to_world(hit) + dir * 0.5,
    };
    (start, end)
}

/// 计算碎片底边首次落在实体格顶面的时间，悬空时让碎片自然消散。
fn debris_landing_time(
    world: &WorldBlocks,
    origin: Vec3,
    velocity: Vec3,
    limit: f32,
) -> Option<f32> {
    let highest = world_to_grid(origin + Vec3::Y * (velocity.y * velocity.y / 36.0)).y;
    let lowest = world_to_grid(origin + velocity * limit - Vec3::Y * (9.0 * limit * limit)).y;
    for y in (lowest..=highest).rev() {
        let surface = y as f32 + 1.0;
        let discriminant = velocity.y * velocity.y + 36.0 * (origin.y - surface);
        if discriminant < 0.0 {
            continue;
        }
        let time = (velocity.y + discriminant.sqrt()) / 18.0;
        if !(0.0..limit).contains(&time) {
            continue;
        }
        let mut cell = world_to_grid(origin + velocity * time);
        cell.y = y;
        if world
            .blocks()
            .get(&cell)
            .is_some_and(|block| block.kind.has_collision())
        {
            return Some(time);
        }
    }
    None
}

/// 统一挂载瞬时特效。只有焊接火星等到运动结束，其余特效随回合开始。
pub(super) fn spawn_turn_effects(
    commands: &mut Commands,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    output: &TurnOutput,
    duration: f32,
) {
    let delay = output.presentation_delay(PresentationPhase::AfterMotion, duration);
    let mut batch = Vec::new();
    let mut emit = |mesh: &Handle<Mesh>,
                    material: &Handle<StandardMaterial>,
                    (pose, path): (Transform, EffectPath),
                    lifetime: f32| {
        let (visibility, start) = match path {
            EffectPath::Burst { .. } => (Visibility::Hidden, delay),
            _ => (Visibility::Inherited, 0.0),
        };
        batch.push((
            super::GameplayScene,
            NotShadowCaster,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            pose,
            visibility,
            SceneEffect::linear(path, lifetime, start),
        ));
    };

    // 焊接火星沿接缝平面飞散，飞行时间越长，下坠越明显。
    const COUNT: i32 = 36;
    const DISTANCE_SCALE: f32 = 2.0;
    const BASE_SPEED: f32 = 5.55;
    const LIFETIME_SCALE: f32 = 1.25;
    const GRAVITY: f32 = 6.0;
    for &(a, b) in sampled_bursts(&output.weld_sparks) {
        let wa = grid_to_world(a);
        let wb = grid_to_world(b);
        let origin = (wa + wb) * 0.5;
        let axis = (wb - wa).normalize_or_zero();
        if axis == Vec3::ZERO {
            continue;
        }
        let tangent = if axis.cross(Vec3::Y).length_squared() > 0.05 {
            axis.cross(Vec3::Y).normalize()
        } else {
            axis.cross(Vec3::X).normalize()
        };
        let bitangent = axis.cross(tangent);

        let phase = (wa.dot(Vec3::new(1.27, 2.51, 0.83))).sin() * 1.9;
        for i in 0..COUNT {
            let angle = phase
                + std::f32::consts::TAU * (i as f32) / (COUNT as f32)
                + (i as f32 * 2.37).sin() * 0.25;
            let dir = (tangent * angle.cos()
                + bitangent * angle.sin()
                + axis * ((i as f32 * 2.4).sin() * 0.24))
                .normalize();
            let base_radius = 0.45 + ((i as f32 * 2.13).sin() * 0.5 + 0.5) * 0.78;
            let lifetime = base_radius / BASE_SPEED * LIFETIME_SCALE;
            let pose = Transform::from_translation(origin).with_scale(Vec3::ZERO);
            let path = EffectPath::Burst {
                origin,
                radial: dir * (base_radius * DISTANCE_SCALE),
                drop_distance: 0.5 * GRAVITY * lifetime * lifetime,
            };
            emit(
                &assets.weld_quad,
                &assets.weld_burst_material,
                (pose, path),
                lifetime,
            );
        }
    }

    // 行为火花和验收脉冲共用匀速位移和缩小曲线。
    let spark = |position, velocity, scale| {
        let pose = Transform::from_translation(position).with_scale(scale);
        (pose, EffectPath::Spark { velocity, scale })
    };
    const VELOCITIES: [Vec3; 6] = [
        Vec3::new(1.60, 2.70, 0.42),
        Vec3::new(-1.44, 2.46, 0.76),
        Vec3::new(0.50, 2.86, -1.50),
        Vec3::new(-0.66, 2.28, -1.26),
        Vec3::new(1.18, 1.92, 1.34),
        Vec3::new(-1.26, 2.10, -0.34),
    ];

    for pos in sampled_bursts(&output.behavior_sparks) {
        let origin = grid_to_world(*pos);
        for (index, velocity) in VELOCITIES.into_iter().enumerate() {
            let offset = Vec3::new(
                (index as f32 * 1.37).sin() * 0.20,
                0.04,
                (index as f32 * 2.11).cos() * 0.20,
            );
            emit(
                &assets.weld_spark,
                &assets.laser_beam_material,
                spark(origin + offset, velocity, Vec3::splat(0.33)),
                0.24,
            );
        }
    }
    // 每格按 4×4×4 分层取样，大批破碎时在同回合的方块间均分粒子预算。
    const DEBRIS_BUDGET: usize = 1024;
    let burst_count = output.break_debris.len().clamp(1, MAX_BURSTS_PER_TURN);
    let debris_count = (DEBRIS_BUDGET / burst_count).min(64);
    for item in sampled_bursts(&output.break_debris) {
        let origin = grid_to_world(item.pos);
        let material = assets.break_debris_material(item.kind);
        // 混入回合编号，让同一位置连续破碎时的消散顺序也有变化。
        let mut seed = (item.pos.x.wrapping_mul(73856093)
            ^ item.pos.y.wrapping_mul(19349663)
            ^ item.pos.z.wrapping_mul(83492791)) as u32
            ^ (output.turn as u32).wrapping_mul(2654435761);
        let mut random = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.0
        };
        for i in 0..debris_count {
            // 用与 64 互质的步长交错遍历各层，减量时也能覆盖整个方块。
            let cell = i * 37 % 64;
            let grid = Vec3::new((cell % 4) as f32, (cell / 4 % 4) as f32, (cell / 16) as f32);
            let jitter = Vec3::new(random(), random(), random()) - Vec3::splat(0.5);
            let offset = (grid - Vec3::splat(1.5)) * 0.25 + jitter * 0.1;
            let position = origin + offset;
            let velocity = offset * (1.8 + random() * 1.8) + Vec3::Y * (1.6 + random() * 1.4);
            let size = 0.055 + random() * 0.095;
            let limit = 0.85 + random() * 0.65;
            let bottom = position - Vec3::Y * (size * 0.5);
            let landing = debris_landing_time(world, bottom, velocity, limit);
            let linger = 0.35 + random() * 0.85;
            let lifetime = landing.map_or(limit, |time| time + linger);
            // 首次采样相机姿态后再显示，避免生成帧短暂露出侧面。
            let pose = Transform::from_translation(position).with_scale(Vec3::ZERO);
            let path = EffectPath::Debris {
                bottom,
                velocity,
                size,
                flight_time: landing.unwrap_or(limit),
            };
            emit(
                &assets.debris_quads[(random() * 16.0) as usize],
                &material,
                (pose, path),
                lifetime,
            );
        }
    }

    // 激光按实际行程缩放并持续整个动作时段。
    for beam in &output.laser_beams {
        let direction = beam.direction.as_vec3();
        let (start, end) = laser_beam_segment(beam);
        let full_length = (end - start).length().max(0.01);
        let axis_scale = full_length / LASER_BEAM_LENGTH;
        // 统一用 Z 向杆再旋转到发射方向；按轴向选 X/Y mesh 会导致竖直激光几乎看不见
        let rotation = Quat::from_rotation_arc(Vec3::Z, direction);
        let transform = Transform::from_translation(start + (end - start) * 0.5)
            .with_rotation(rotation)
            .with_scale(Vec3::new(1.0, 1.0, axis_scale));

        let path = EffectPath::Beam {
            center: start + direction * (full_length * 0.5),
            length: axis_scale,
        };
        emit(
            &assets.laser_beam,
            &assets.laser_beam_material,
            (transform, path),
            duration,
        );
    }

    // 验收口发出向内聚拢的青绿色脉冲。
    for item in sampled_bursts(&output.acceptance_sparks) {
        let origin = grid_to_world(item.pos);
        for i in 0..6 {
            let angle = std::f32::consts::TAU * i as f32 / 6.0;
            let radial = Vec3::new(angle.cos(), 0.0, angle.sin());
            let scale = Vec3::new(0.17, 0.62, 0.17);
            let position = origin + Vec3::Y * 0.48 + radial * 0.29;
            emit(
                &assets.weld_spark,
                &assets.acceptance_spark_material,
                spark(position, Vec3::Y * 1.65 - radial * 0.26, scale),
                0.37,
            );
        }
    }

    // 相同组件的特效使用一次批量命令，空回合不排队。
    if !batch.is_empty() {
        commands.spawn_batch(batch);
    }
}
