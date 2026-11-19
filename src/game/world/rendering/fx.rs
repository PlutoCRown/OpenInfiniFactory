use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::game::simulation::{BreakDebris, LaserBeam, LaserBeamStop};
use crate::game::world::animation::{
    BreakDebrisParticle, LaserBeamBurst, WeldBurstParticle, WeldSpark,
};
use crate::game::world::grid::{WorldBlocks, grid_to_world, world_to_grid};
use crate::game::world::render_assets::WorldRenderAssets;

/// 标记需要跟随关卡清理且不参与阴影绘制的瞬时特效。
#[derive(Component)]
#[require(super::components::GameplayScene, NotShadowCaster)]
pub(crate) struct SceneEffect;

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
        meshes.add(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![
                    [-0.5, -0.5, 0.0],
                    [0.5, -0.5, 0.0],
                    [0.5, 0.5, 0.0],
                    [-0.5, 0.5, 0.0],
                ],
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_UV_0,
                vec![[u, v + 0.25], [u + 0.25, v + 0.25], [u + 0.25, v], [u, v]],
            )
            .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3])),
        )
    })
}

/// 连接器/激光杆默认长度（用于按实际距离缩放）
const CONNECTOR_BEAM_LENGTH: f32 = 0.55;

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

/// 生成激光束可视化实体
pub fn spawn_laser_beams(
    commands: &mut Commands,
    assets: &WorldRenderAssets,
    beams: &[LaserBeam],
    duration: f32,
) {
    for beam in beams {
        let direction = beam.direction.as_vec3();
        let (start, end) = laser_beam_segment(beam);
        let full_length = (end - start).length().max(0.01);
        let axis_scale = full_length / CONNECTOR_BEAM_LENGTH;
        // 统一用 Z 向杆再旋转到发射方向；按轴向选 X/Y mesh 会导致竖直激光几乎看不见
        let rotation = Quat::from_rotation_arc(Vec3::Z, direction);
        let transform = Transform::from_translation(start + (end - start) * 0.5)
            .with_rotation(rotation)
            .with_scale(Vec3::new(1.0, 1.0, axis_scale));

        commands.spawn((
            SceneEffect,
            Mesh3d(assets.connector_mesh(IVec3::Z)),
            MeshMaterial3d(assets.laser_beam_material.clone()),
            transform,
            LaserBeamBurst::new(start, direction, full_length, axis_scale, duration),
        ));
    }
}

/// 激光等非焊接行为的立方火花（焊接已改用 `spawn_weld_bursts`）
pub fn spawn_weld_sparks(
    commands: &mut Commands,
    assets: &WorldRenderAssets,
    positions: &[IVec3],
    delay: f32,
) {
    const VELOCITIES: [Vec3; 6] = [
        Vec3::new(1.60, 2.70, 0.42),
        Vec3::new(-1.44, 2.46, 0.76),
        Vec3::new(0.50, 2.86, -1.50),
        Vec3::new(-0.66, 2.28, -1.26),
        Vec3::new(1.18, 1.92, 1.34),
        Vec3::new(-1.26, 2.10, -0.34),
    ];

    for pos in sampled_bursts(positions) {
        let origin = grid_to_world(*pos);
        for (index, velocity) in VELOCITIES.into_iter().enumerate() {
            let offset = Vec3::new(
                (index as f32 * 1.37).sin() * 0.20,
                0.04,
                (index as f32 * 2.11).cos() * 0.20,
            );
            commands.spawn((
                SceneEffect,
                Mesh3d(assets.weld_spark.clone()),
                MeshMaterial3d(assets.laser_beam_material.clone()),
                Transform::from_translation(origin + offset).with_scale(Vec3::splat(0.33)),
                WeldSpark::with_scale(velocity, 0.24, delay, Vec3::splat(0.33)),
            ));
        }
    }
}

/// 焊接成功时从接缝沿法平面附近飞出白热火星。
pub fn spawn_weld_bursts(
    commands: &mut Commands,
    assets: &WorldRenderAssets,
    pairs: &[(IVec3, IVec3)],
    delay: f32,
) {
    const COUNT: i32 = 12;
    const SPEED: f32 = 5.55;
    const SIZE: f32 = 0.055;

    for &(a, b) in sampled_bursts(pairs) {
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
            let rotation = Quat::from_rotation_arc(Vec3::X, dir);
            let target_radius = 0.45 + ((i as f32 * 2.13).sin() * 0.5 + 0.5) * 0.78;
            let duration = target_radius / SPEED;
            commands.spawn((
                SceneEffect,
                Mesh3d(assets.weld_burst_quad.clone()),
                MeshMaterial3d(assets.weld_burst_material.clone()),
                Transform::from_translation(origin)
                    .with_rotation(rotation)
                    .with_scale(Vec3::ZERO),
                Visibility::Hidden,
                WeldBurstParticle::new(origin, dir, target_radius, duration, delay, SIZE),
            ));
        }
    }
}

/// 计算碎片下降时第一次穿过现有实体格顶面的时间。
fn debris_lifetime(world: &WorldBlocks, origin: Vec3, velocity: Vec3) -> f32 {
    const MAX_LIFETIME: f32 = 0.72;
    let highest = world_to_grid(origin + Vec3::Y * (velocity.y * velocity.y / 36.0)).y;
    let lowest = world_to_grid(
        origin + velocity * MAX_LIFETIME - Vec3::Y * (9.0 * MAX_LIFETIME * MAX_LIFETIME),
    )
    .y;
    for y in (lowest..=highest).rev() {
        let surface = y as f32 + 1.0;
        let discriminant = velocity.y * velocity.y + 36.0 * (origin.y - surface);
        if discriminant < 0.0 {
            continue;
        }
        let time = (velocity.y + discriminant.sqrt()) / 18.0;
        if !(0.0..MAX_LIFETIME).contains(&time) {
            continue;
        }
        let mut cell = world_to_grid(origin + velocity * time);
        cell.y = y;
        if world
            .blocks()
            .get(&cell)
            .is_some_and(|block| block.kind.has_collision())
        {
            return time;
        }
    }
    MAX_LIFETIME
}

/// 实体碎片受重力飞落，在接触支撑面前收尾。
pub fn spawn_break_debris(
    commands: &mut Commands,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    debris: &[BreakDebris],
) {
    for item in sampled_bursts(debris) {
        let origin = grid_to_world(item.pos);
        let material = assets.break_debris_material(item.kind);
        let seed = (item.pos.x.wrapping_mul(73856093)
            ^ item.pos.y.wrapping_mul(19349663)
            ^ item.pos.z.wrapping_mul(83492791)) as u32;
        for i in 0..8u32 {
            let n = seed.wrapping_add(i.wrapping_mul(2654435761));
            let fx = ((n >> 3) & 255) as f32 / 255.0;
            let fy = ((n >> 11) & 255) as f32 / 255.0;
            let fz = ((n >> 19) & 255) as f32 / 255.0;
            let position = origin + Vec3::new(fx - 0.5, fy * 0.6 + 0.05, fz - 0.5) * 0.7;
            let velocity = Vec3::new((fx - 0.5) * 2.8, 1.1 + fy * 1.9, (fz - 0.5) * 2.8);
            let size = 0.09 + ((n >> 7) & 7) as f32 * 0.011;
            let lifetime = debris_lifetime(world, position, velocity);
            commands.spawn((
                SceneEffect,
                Mesh3d(assets.debris_quads[(n & 15) as usize].clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(position).with_scale(Vec3::splat(size)),
                BreakDebrisParticle::new(position, velocity, lifetime, size),
            ));
        }
    }
}

/// 验收成功时在验收口发出聚拢的青绿上升脉冲。
pub fn spawn_acceptance_sparks(
    commands: &mut Commands,
    assets: &WorldRenderAssets,
    sparks: &[BreakDebris],
) {
    for item in sampled_bursts(sparks) {
        let origin = grid_to_world(item.pos);
        for i in 0..6 {
            let angle = std::f32::consts::TAU * i as f32 / 6.0;
            let radial = Vec3::new(angle.cos(), 0.0, angle.sin());
            let scale = Vec3::new(0.17, 0.62, 0.17);
            let position = origin + Vec3::Y * 0.48 + radial * 0.29;
            commands.spawn((
                SceneEffect,
                Mesh3d(assets.weld_spark.clone()),
                MeshMaterial3d(assets.acceptance_spark_material.clone()),
                Transform::from_translation(position).with_scale(scale),
                WeldSpark::with_scale(Vec3::Y * 1.65 - radial * 0.26, 0.37, 0.0, scale),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::blocks::{BlockData, BlockKind, Facing};

    /// 高台只能在实际落点承接碎片，虚空让碎片自然消散。
    #[test]
    fn debris_checks_the_landing_column() {
        let origin = Vec3::new(0.5, 5.5, 0.5);
        let velocity = Vec3::new(2.2, 1.0, 0.0);
        let mut world = WorldBlocks::default();
        let free = debris_lifetime(&world, origin, velocity);
        world.insert(
            IVec3::new(0, 4, 0),
            BlockData::new(BlockKind::Platform, Facing::North),
        );
        assert_eq!(debris_lifetime(&world, origin, velocity), free);
        world.insert(
            IVec3::new(1, 4, 0),
            BlockData::new(BlockKind::Platform, Facing::North),
        );
        assert!(debris_lifetime(&world, origin, velocity) < free);
    }

    /// 大量同步事件只显示固定数量的代表样本，每个 UV 网格只创建一次。
    #[test]
    fn dense_bursts_use_fixed_budget_and_reusable_geometry() {
        let events: Vec<_> = (0..128).collect();
        let sampled: Vec<_> = sampled_bursts(&events).copied().collect();
        assert_eq!(sampled.len(), MAX_BURSTS_PER_TURN);
        assert_eq!(sampled.first(), Some(&0));
        assert_eq!(sampled.last(), Some(&124));
        assert_eq!(sampled_bursts::<u8>(&[]).count(), 0);

        let mut meshes = Assets::<Mesh>::default();
        let quads = debris_quads(&mut meshes);
        assert_eq!(meshes.len(), 16);
        for quad in quads {
            assert_eq!(meshes.get(&quad).unwrap().count_vertices(), 4);
        }
    }
}
