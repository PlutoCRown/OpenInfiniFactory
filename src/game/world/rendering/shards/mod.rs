//! 接触时将原模型切换为共享的三维碎裂模板，顶点着色器独立推进每一块。

use super::{ReflectionSource, scene_mesh::CUBE_FACES};
use crate::game::simulation::BreakCause;
use crate::game::world::animation::{AnimatedBlock, BlockAnimationKind, Fracture};
use crate::game::world::grid::{WorldBlocks, grid_to_world};
use bevy::camera::{primitives::Aabb, visibility::NoFrustumCulling};
use bevy::material::OpaqueRendererMethod;
use bevy::mesh::VertexAttributeValues;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

/// 启动时生成可重复使用的碎裂模型。
mod templates;

/// 仅破坏期间使用自定义顶点着色器，片元仍由标准材质负责。
type ShardMaterial = ExtendedMaterial<StandardMaterial, ShardMotion>;

/// 单位为秒，依次为最短寿命、常规上限、收缩时长、长尾上限。
const LIFETIME: Vec4 = Vec4::new(0.88, 1.58, 0.44, 3.6);

/// 注册碎裂材质、模板与整块回收系统。
pub(super) struct ShardPlugin;

impl Plugin for ShardPlugin {
    /// 等待共面剔除恢复原始网格，再读取六面纹理。
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<ShardMaterial>::default())
            .add_systems(Startup, templates::prepare)
            .add_systems(
                PostUpdate,
                release.after(super::shared_faces::sync_shared_faces),
            )
            .add_systems(Update, (warm_up, retire));
    }
}

/// 一次提交起始时间、施力与原运动轨迹，六对投影向量将坐标映射回方块原图集。
#[derive(Clone, Debug, Default, PartialEq, ShaderType)]
struct Params {
    clock: Vec4,
    lifetime: Vec4,
    feed: Vec3,
    layers: u32,
    travel: Vec4,
    pivot: Vec4,
    tool: Vec4,
    uv: [Vec4; 12],
    support: [UVec4; 8],
}

/// 材质扩展仅在开始时上传一次。
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct ShardMotion {
    #[uniform(100)]
    params: Params,
}

impl MaterialExtension for ShardMotion {
    /// 碎片平移、自旋、落地和收缩共用同一个顶点入口。
    fn vertex_shader() -> ShaderRef {
        "shaders/shards.wesl".into()
    }

    /// 避免预通道把完整方块写入已碎裂区域。
    fn enable_prepass() -> bool {
        false
    }

    /// 短时碎片接收场景光照，不投射原方块阴影。
    fn enable_shadows() -> bool {
        false
    }
}

/// 加载首个游玩场景时用零面积模板预热渲染管线，避免第一次破坏丢帧。
fn warm_up(
    mut commands: Commands,
    camera: Query<(), Added<crate::game::cameras::GameplayCamera>>,
    mut ready: Local<bool>,
    time: Res<Time>,
    templates: Res<templates::Templates>,
    mut shards: ResMut<Assets<ShardMaterial>>,
) {
    if *ready || camera.is_empty() {
        return;
    }
    *ready = true;
    for alpha_mode in [AlphaMode::Opaque, AlphaMode::Blend] {
        let material = shards.add(ExtendedMaterial {
            base: StandardMaterial {
                alpha_mode,
                opaque_render_method: OpaqueRendererMethod::Forward,
                ..default()
            },
            extension: ShardMotion {
                params: Params::default(),
            },
        });
        commands.spawn((
            Mesh3d(templates.0[2][0].clone()),
            MeshMaterial3d(material),
            NoFrustumCulling,
            RetireAt(time.elapsed_secs_f64() + 0.5),
        ));
    }
}

/// 每个方块只保留一个销毁时刻。
#[derive(Component)]
struct RetireAt(f64);

/// 最后一片消失后释放整个实体和材质句柄。
fn retire(mut commands: Commands, time: Res<Time>, shards: Query<(Entity, &RetireAt)>) {
    for (entity, deadline) in &shards {
        if time.elapsed_secs_f64() >= deadline.0 {
            commands.entity(entity).despawn();
        }
    }
}

/// 从原始模型相应面取三角点，构造模板空间到 UV 的仿射映射。
fn projections(mesh: &Mesh, rotation: Quat) -> [Vec4; 12] {
    let mut rows = [Vec4::ZERO; 12];
    let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION);
    let normals = mesh.attribute(Mesh::ATTRIBUTE_NORMAL);
    let uvs = mesh.attribute(Mesh::ATTRIBUTE_UV_0);
    for (face, pair) in CUBE_FACES.into_iter().zip(rows.chunks_exact_mut(2)) {
        let [normal, right, up] = [face.0, face.1, face.2].map(|v| v.as_vec3());
        let mut corners = [Vec2::Y, Vec2::ONE, Vec2::X, Vec2::ZERO];
        if let (
            Some(VertexAttributeValues::Float32x3(points)),
            Some(VertexAttributeValues::Float32x2(uvs)),
        ) = (points, uvs)
        {
            let direction = rotation * normal;
            for (vertex, uv) in face.vertices().into_iter().zip(&mut corners) {
                let corner = rotation * vertex;
                let score = |i: usize| {
                    let alignment = match normals {
                        Some(VertexAttributeValues::Float32x3(ns)) => {
                            Vec3::from(ns[i]).dot(direction)
                        }
                        _ => 0.,
                    };
                    Vec3::from(points[i]).distance_squared(corner) - 0.1 * alignment
                };
                if let Some(i) =
                    (0..points.len().min(768)).min_by(|&i, &j| score(i).total_cmp(&score(j)))
                {
                    *uv = uvs[i].into();
                }
            }
        }
        let [a, b, _, d] = corners;
        for i in 0..2 {
            pair[i] = (right * (b[i] - a[i]) + up * (d[i] - a[i])).extend((b[i] + d[i]) * 0.5);
        }
    }
    rows
}

/// 碎裂时一次性打包周围的支撑面，每层 11×11 格放入一个 128 位掩码。
fn support_grid(world: &WorldBlocks, pos: IVec3) -> (u32, [UVec4; 8]) {
    let mut layers = 0;
    let mut support = [UVec4::ZERO; 8];
    for (layer, mask) in support.iter_mut().enumerate() {
        // 从上方一格到下方六格，与着色器的落点索引一致。
        let y = 1 - layer as i32;
        for z in -5..=5 {
            for x in -5..=5 {
                let cell = pos + IVec3::new(x, y, z);
                if cell != pos
                    && world
                        .blocks()
                        .get(&cell)
                        .is_some_and(|b| b.kind.has_collision())
                {
                    let bit = ((z + 5) * 11 + x + 5) as usize;
                    mask[bit / 32] |= 1 << (bit % 32);
                    layers |= 1 << layer;
                }
            }
        }
    }
    (layers, support)
}

/// 命中时冻结模板坐标系，将后续的进料、脱离和飞行交给 GPU。
fn release(
    mut commands: Commands,
    time: Res<Time>,
    templates: Res<templates::Templates>,
    world: Res<WorldBlocks>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    mut shards: ResMut<Assets<ShardMaterial>>,
    pending: Query<(
        Entity,
        &Fracture,
        &AnimatedBlock,
        &Transform,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
        Option<&ReflectionSource>,
    )>,
) {
    // 同批同材质的并排设备可共用参数，随机性由每个实例的世界坐标提供。
    let mut previous = None;
    let mut last_uv = None;
    for (entity, fracture, motion, pose, mesh, material, reflection) in &pending {
        if motion.progress() < fracture.start {
            continue;
        }
        let source = ReflectionSource::original(reflection, &material.0);
        let (Some(original), Some(base)) = (meshes.get(mesh.id()), materials.get(source)) else {
            commands.entity(entity).despawn();
            continue;
        };
        let pos = fracture.event.pos;
        let kind = match fracture.event.cause {
            BreakCause::Drill { .. } => 0,
            BreakCause::Laser { .. } => 1,
            BreakCause::Crush { .. } => 2,
        };
        let variant = ((pos.x ^ pos.y ^ pos.z ^ time.elapsed_secs().to_bits() as i32) & 1) as usize;
        let from = motion.transform_at(fracture.start);
        let to = motion.transform_at(1.);
        let remaining = 1. - fracture.start;
        let mut pivot = Vec4::ZERO;
        if let Some(m) = fracture.motion
            && let BlockAnimationKind::Rotate {
                pivot: cell,
                clockwise,
            } = m.kind
        {
            let angle = if clockwise { 1. } else { -1. } * std::f32::consts::FRAC_PI_2;
            pivot = (grid_to_world(cell) - to.translation).extend(angle * remaining);
        }
        let duration = motion.duration();
        let elapsed = motion.elapsed - fracture.start * duration;
        let span = (fracture.end - fracture.start) * duration;
        let rotation = to.rotation.inverse() * pose.rotation;
        let uv = match last_uv {
            Some((id, r, uv)) if id == mesh.id() && r == rotation => uv,
            _ => {
                let uv = projections(original, rotation);
                last_uv = Some((mesh.id(), rotation, uv));
                uv
            }
        };
        let (layers, support) = support_grid(&world, pos);
        let params = Params {
            lifetime: LIFETIME,
            clock: Vec4::new(
                time.elapsed_secs_wrapped() - elapsed,
                span,
                kind as f32,
                time.wrap_period().as_secs_f32(),
            ),
            feed: fracture.normal,
            layers,
            support,
            travel: (from.translation - to.translation).extend(remaining * duration),
            pivot,
            tool: (fracture.tool_center(0.) - from.translation).extend(
                if fracture.event.block.kind.is_material() {
                    1.
                } else {
                    0.1
                },
            ),
            uv,
        };
        let handle = match &previous {
            Some((id, last, handle)) if *id == source.id() && last == &params => {
                Handle::clone(handle)
            }
            _ => {
                let mut base = base.clone();
                base.opaque_render_method = OpaqueRendererMethod::Forward;
                // 断面没有烘焙切线，使用随碎片旋转的几何法线。
                base.normal_map_texture = None;
                let handle = shards.add(ExtendedMaterial {
                    base,
                    extension: ShardMotion {
                        params: params.clone(),
                    },
                });
                previous = Some((source.id(), params, handle.clone()));
                handle
            }
        };
        // 碎片可飞出原方块包围盒，保守扩展以免在视野边缘提前消失。
        let reach = Vec3::splat(11. + from.translation.distance(to.translation));
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .remove::<(
                AnimatedBlock,
                MeshMaterial3d<StandardMaterial>,
                ReflectionSource,
            )>()
            .insert((
                Mesh3d(templates.0[kind][variant].clone()),
                MeshMaterial3d(handle),
                Aabb::from_min_max(-reach, reach),
                RetireAt(time.elapsed_secs_f64() + (span + LIFETIME.w - elapsed) as f64),
            ));
    }
}
