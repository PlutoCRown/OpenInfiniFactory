use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::game::simulation::{LaserBeam, LaserBeamStop, core::PresentationPhase};
use crate::game::world::animation::Tween;
use crate::game::world::grid::grid_to_world;
use crate::game::world::render_assets::WorldRenderAssets;
use oif_sim::simulation::core::TurnOutput;

/// 生命周期组件同时供关卡清理、橱窗归属及逐帧采样使用。
pub(crate) type SceneEffect = Tween<EffectPath>;

/// 短时特效的采样参数，统一在播放完毕时销毁实体。
#[derive(Clone, Copy)]
pub(crate) enum EffectPath {
    Beam {
        start: Vec3,
        direction: Vec3,
        length: f32,
        traveled: f32,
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
}

/// 推进光束和设备火花，方块碎裂由独立材质驱动。
pub(super) fn animate_effects(
    time: Res<Time>,
    mut commands: Commands,
    mut effects: Query<(Entity, &mut Transform, &mut Visibility, &mut SceneEffect)>,
) {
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
            EffectPath::Beam {
                start,
                direction,
                length,
                traveled,
            } => {
                // 与命中动画共用光程函数的反函数，光束从发射口依次穿过各块。
                let reach = 4.0 * t / (0.68 - t).max(0.0001);
                let visible = (reach - traveled).clamp(0.0, length);
                pose.translation = start + direction * (visible * 0.5);
                pose.scale = if visible > 0.0 {
                    Vec3::new(fade.sqrt(), fade.sqrt(), visible / LASER_BEAM_LENGTH)
                } else {
                    Vec3::ZERO
                };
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

/// 统一挂载瞬时特效。焊接火星和激光跟随回合运动时钟。
pub(super) fn spawn_turn_effects(
    commands: &mut Commands,
    assets: &WorldRenderAssets,
    output: &TurnOutput,
    duration: f32,
) {
    let delay = output.presentation_delay(PresentationPhase::AfterMotion, duration);
    let mut batch = Vec::new();
    let mut emit = |mesh: &Handle<Mesh>,
                    material: &Handle<StandardMaterial>,
                    (pose, path): (Transform, EffectPath),
                    lifetime: f32,
                    start: f32| {
        let visibility = match path {
            EffectPath::Burst { .. } => Visibility::Hidden,
            _ => Visibility::Inherited,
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
                delay,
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
                0.0,
            );
        }
    }
    // 激光按实际行程缩放并持续整个动作时段。
    for beam in &output.laser_beams {
        let direction = beam.direction.as_vec3();
        let (start, end) = laser_beam_segment(beam);
        let full_length = (end - start).length().max(0.01);
        // 统一用 Z 向杆再旋转到发射方向；按轴向选 X/Y mesh 会导致竖直激光几乎看不见
        let rotation = Quat::from_rotation_arc(Vec3::Z, direction);
        let transform = Transform::from_translation(start + (end - start) * 0.5)
            .with_rotation(rotation)
            .with_scale(Vec3::ZERO);

        let path = EffectPath::Beam {
            start,
            direction,
            length: full_length,
            traveled: beam.traveled_before as f32 + if beam.emits_from_center { 0.0 } else { 0.5 },
        };
        emit(
            &assets.laser_beam,
            &assets.laser_beam_material,
            (transform, path),
            duration,
            0.0,
        );
    }

    // 相同组件的特效使用一次批量命令，空回合不排队。
    if !batch.is_empty() {
        commands.spawn_batch(batch);
    }
}
