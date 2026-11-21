//! 在可移动方块、机器外壳和放置预览之间剔除重合的网格边界面。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

use super::scene_mesh::SCENE_FACE_NEIGHBOR;
use crate::game::blocks::BlockKind;

/// 同种、同一显示用途的方块才合并接触面。
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct JoiningBlock {
    pub kind: BlockKind,
    pub preview: bool,
}

/// 以格长的 1/4096 为单位比较顶点，容纳模型烘焙和旋转的浮点误差。
const PRECISION: f32 = 4096.0;

/// 无方向的边，端点排序使共享三角边可以互相抵消。
type Edge = [[i64; 3]; 2];

/// 量化线段并统一端点顺序。
fn edge(a: Vec3, b: Vec3) -> Edge {
    let mut ends = [a, b].map(|p| {
        (p.as_dvec3() * f64::from(PRECISION))
            .round()
            .as_i64vec3()
            .to_array()
    });
    ends.sort_unstable();
    ends
}

/// 原始网格各格面的轮廓、三角形所属面及按需生成的索引变体。
#[derive(Default)]
pub(super) struct SurfaceMesh {
    outlines: [Vec<[Vec3; 2]>; 6],
    triangles: Vec<([u32; 3], u8)>,
    variants: HashMap<u8, Handle<Mesh>>,
}

impl SurfaceMesh {
    /// 只收集整片落在单位格边界上的三角形，抵消内部边后保留真实轮廓与孔洞。
    pub(super) fn read(mesh: &Mesh) -> Self {
        let mut result = Self::default();
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return result;
        };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return result;
        }
        let indices: Vec<u32> = match mesh.indices() {
            Some(indices) => indices.iter().map(|i| i as u32).collect(),
            None => (0..positions.len() as u32).collect(),
        };
        let mut borders: [HashSet<Edge>; 6] = Default::default();
        for triangle in indices.chunks_exact(3) {
            let indices = [triangle[0], triangle[1], triangle[2]];
            let [Some(a), Some(b), Some(c)] =
                indices.map(|i| positions.get(i as usize).copied().map(Vec3::from))
            else {
                continue;
            };
            let mut bit = 0;
            for (i, normal) in SCENE_FACE_NEIGHBOR.into_iter().enumerate() {
                if [a, b, c]
                    .into_iter()
                    .all(|p| (p.dot(normal.as_vec3()) - 0.5).abs() < 0.5 / PRECISION)
                {
                    bit = 1 << i;
                    for line in [edge(a, b), edge(b, c), edge(c, a)] {
                        if !borders[i].insert(line) {
                            borders[i].remove(&line);
                        }
                    }
                    break;
                }
            }
            result.triangles.push((indices, bit));
        }
        result.outlines = borders.map(|lines| {
            lines
                .into_iter()
                .map(|line| line.map(|p| bevy::math::I64Vec3::from_array(p).as_vec3() / PRECISION))
                .collect()
        });
        result
    }

    /// 投影并排序面的边界线段，使两侧三角划分不同时也能比较轮廓。
    fn outline(&self, face: usize, pose: bevy::math::Affine3A) -> Vec<Edge> {
        let mut outline: Vec<_> = self.outlines[face]
            .iter()
            .map(|&[a, b]| edge(pose.transform_point3(a), pose.transform_point3(b)))
            .collect();
        outline.sort_unstable();
        outline
    }

    /// 返回静态模型与同种相邻模型完全贴合的局部面。
    pub(super) fn hidden_faces(
        &self,
        rotation: Quat,
        neighbor_rotation: impl Fn(IVec3) -> Option<Quat>,
    ) -> u8 {
        let mut mask = 0;
        let pose = bevy::math::Affine3A::from_quat(rotation);
        for (face, normal) in SCENE_FACE_NEIGHBOR.into_iter().enumerate() {
            if self.outlines[face].is_empty() {
                continue;
            }
            let offset = (rotation * normal.as_vec3()).round().as_ivec3();
            let Some(other_rotation) = neighbor_rotation(offset) else {
                continue;
            };
            let opposite = (other_rotation.inverse() * -offset.as_vec3())
                .round()
                .as_ivec3();
            let other_face = SCENE_FACE_NEIGHBOR
                .iter()
                .position(|&n| n == opposite)
                .unwrap();
            let other_pose =
                bevy::math::Affine3A::from_rotation_translation(other_rotation, offset.as_vec3());
            if self.outline(face, pose) == self.outline(other_face, other_pose) {
                mask |= 1 << face;
            }
        }
        mask
    }

    /// 按接触面掩码返回要绘制的三角形索引。
    pub(super) fn indices(&self, mask: u8) -> impl Iterator<Item = u32> + '_ {
        self.triangles
            .iter()
            .filter(move |(_, face)| mask & face == 0)
            .flat_map(|(triangle, _)| *triangle)
    }

    /// 只改索引并复用相同掩码的网格，保留 UV、切线和其余顶点属性。
    fn masked(
        &mut self,
        meshes: &mut Assets<Mesh>,
        original: &Handle<Mesh>,
        mask: u8,
    ) -> Handle<Mesh> {
        if mask == 0 {
            return original.clone();
        }
        if let Some(handle) = self.variants.get(&mask) {
            return handle.clone();
        }
        let mut mesh = meshes
            .get(original)
            .expect("joining block owns its mesh")
            .clone();
        mesh.insert_indices(Indices::U32(self.indices(mask).collect()));
        let handle = meshes.add(mesh);
        self.variants.insert(mask, handle.clone());
        handle
    }
}

/// 确认模型的十二个三角形完整覆盖六个格面，避免把同样有 24 个顶点的异形块当成立方体。
pub(crate) fn has_unit_cube_faces(mesh: &Mesh) -> bool {
    let shape = SurfaceMesh::read(mesh);
    shape.triangles.len() == 12
        && super::scene_mesh::CUBE_FACES
            .iter()
            .enumerate()
            .all(|(face, (corners, _))| {
                let corners = corners.map(Vec3::from);
                let mut sides =
                    std::array::from_fn::<_, 4, _>(|i| edge(corners[i], corners[(i + 1) % 4]));
                sides.sort_unstable();
                shape.outline(face, bevy::math::Affine3A::IDENTITY) == sides
            })
}

/// 同一世界轮廓上的面按朝向分开，避免同向共面的表面互相剔除。
#[derive(Hash, PartialEq, Eq, Clone)]
struct SurfaceKey {
    block: JoiningBlock,
    outline: Arc<[Edge]>,
}

/// 实体原始网格和上一帧进入邻接索引的面。
struct BlockSurface {
    source: Handle<Mesh>,
    faces: Vec<(SurfaceKey, bool, u8)>,
    mask: u8,
}

/// 只在模型移动、增删时更新接触面，同时复用原网格派生的索引。
#[derive(Default)]
pub(super) struct SurfaceIndex {
    shapes: HashMap<AssetId<Mesh>, SurfaceMesh>,
    blocks: HashMap<Entity, BlockSurface>,
    neighbors: HashMap<SurfaceKey, Vec<(Entity, bool)>>,
}

impl SurfaceIndex {
    /// 撤销旧位置的接触关系，并通知留下的邻居恢复其表面。
    fn detach(&mut self, entity: Entity, dirty: &mut HashSet<Entity>) -> Option<BlockSurface> {
        let mut block = self.blocks.remove(&entity)?;
        for (key, _, _) in block.faces.drain(..) {
            let neighbors = self.neighbors.get_mut(&key).unwrap();
            neighbors.retain(|(other, _)| *other != entity);
            dirty.extend(neighbors.iter().map(|&(other, _)| other));
            if neighbors.is_empty() {
                self.neighbors.remove(&key);
            }
        }
        Some(block)
    }
}

/// 在变换传播后同步两侧的面，移动和旋转中的模型使用它们的实际位置。
pub(super) fn sync_shared_faces(
    mut index: Local<SurfaceIndex>,
    changed: Query<
        (Entity, Ref<JoiningBlock>, &GlobalTransform),
        Or<(Changed<GlobalTransform>, Changed<JoiningBlock>)>,
    >,
    mut removed: RemovedComponents<JoiningBlock>,
    mut surfaces: Query<&mut Mesh3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mesh_events: MessageReader<AssetEvent<Mesh>>,
) {
    for event in mesh_events.read() {
        if let AssetEvent::Removed { id } = event {
            index.shapes.remove(id);
        }
    }
    let mut dirty = HashSet::new();
    for entity in removed.read() {
        if let Some(block) = index.detach(entity, &mut dirty)
            && block.mask != 0
            && let Ok(mut mesh) = surfaces.get_mut(entity)
        {
            mesh.0 = block.source;
        }
    }
    for (entity, group, transform) in &changed {
        let Ok(mesh) = surfaces.get(entity) else {
            continue;
        };
        let mut block = index
            .detach(entity, &mut dirty)
            .unwrap_or_else(|| BlockSurface {
                source: mesh.0.clone(),
                faces: Vec::new(),
                mask: 0,
            });
        // 材料落定后替换了完整 UV 网格，重新从这份网格派生接触面。
        if group.is_changed() {
            block.source = mesh.0.clone();
            block.mask = 0;
        }
        let Some(original) = meshes.get(&block.source) else {
            continue;
        };
        let state = &mut *index;
        let shape = state
            .shapes
            .entry(block.source.id())
            .or_insert_with(|| SurfaceMesh::read(original));
        let pose = transform.affine();
        // 安卓系统壳为抗共面而放大，接触面仍按格界比较。
        #[cfg(target_os = "android")]
        let pose = if group.kind.is_system_block() {
            let mut nominal = pose;
            nominal.matrix3 *= 1.0 / super::depth_bias::SYSTEM_SHELL_SCALE;
            nominal
        } else {
            pose
        };
        for (i, lines) in shape.outlines.iter().enumerate() {
            if lines.is_empty() {
                continue;
            }
            let normal = pose.transform_vector3(SCENE_FACE_NEIGHBOR[i].as_vec3());
            if normal.length_squared() < 0.000001 {
                continue;
            }
            let key = SurfaceKey {
                block: *group,
                outline: shape.outline(i, pose).into(),
            };
            let side = normal[normal.abs().max_position()] > 0.0;
            let neighbors = state.neighbors.entry(key.clone()).or_default();
            dirty.extend(neighbors.iter().map(|&(other, _)| other));
            neighbors.push((entity, side));
            block.faces.push((key, side, 1 << i));
        }
        state.blocks.insert(entity, block);
        dirty.insert(entity);
    }
    let state = &mut *index;
    for entity in dirty {
        let Some(block) = state.blocks.get_mut(&entity) else {
            continue;
        };
        let mut mask = 0;
        for (key, side, bit) in &block.faces {
            if state.neighbors[key]
                .iter()
                .any(|&(other, facing)| other != entity && facing != *side)
            {
                mask |= bit;
            }
        }
        if mask != block.mask {
            if let Ok(mut mesh) = surfaces.get_mut(entity) {
                mesh.0 = state.shapes.get_mut(&block.source.id()).unwrap().masked(
                    &mut meshes,
                    &block.source,
                    mask,
                );
            }
            block.mask = mask;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::blocks::{BlockData, fallback_material_id, fallback_scene_id};
    use crate::game::world::direction::Facing;
    use crate::game::world::grid::WorldBlocks;
    use crate::game::world::rendering::BlockEntityIndex;
    use crate::game::world::rendering::{WorldRenderAssets, spawn_block_preview};
    use bevy::ecs::system::RunSystemOnce;

    /// 两个同向斜坡剔除贴合的三角侧面，一个反向时保留各自露出的部分。
    #[test]
    fn slopes_only_join_matching_profiles() {
        let mut meshes = Assets::default();
        let model = crate::game::scene_blocks::load_scene_glb(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets/material_blocks/gypsum_slope/model.glb"),
            &mut meshes,
            &mut Assets::default(),
            &mut Assets::default(),
        )
        .unwrap();
        assert!(model.face_uvs.is_none());
        let shape = SurfaceMesh::read(meshes.get(&model.mesh).unwrap());
        let side = |rotation| {
            shape.hidden_faces(Quat::IDENTITY, |offset| {
                (offset == IVec3::X).then_some(rotation)
            })
        };
        assert_eq!(
            shape.indices(side(Quat::IDENTITY)).count() + 3,
            shape.indices(0).count()
        );
        assert_eq!(side(Quat::from_rotation_y(std::f32::consts::PI)), 0);
    }

    /// 通过实际生成入口检查外壳、传送特效子节点和批量放置预览，并验证分开后补面。
    #[test]
    fn culls_both_touching_faces_and_restores_on_separation() {
        let mut meshes = Assets::<Mesh>::default();
        let assets = WorldRenderAssets::new(
            &mut meshes,
            &mut Assets::default(),
            &mut Assets::default(),
            &mut Assets::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );
        let mut app = App::new();
        app.add_plugins(bevy::transform::TransformPlugin)
            .add_message::<AssetEvent<Mesh>>()
            .insert_resource(meshes)
            .insert_resource(assets)
            .init_resource::<WorldBlocks>()
            .init_resource::<BlockEntityIndex>()
            .add_systems(
                PostUpdate,
                sync_shared_faces.after(bevy::transform::TransformSystems::Propagate),
            );
        let scene = BlockKind::Scene(fallback_scene_id());
        app.world_mut()
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      assets: Res<WorldRenderAssets>,
                      mut world: ResMut<WorldBlocks>,
                      mut index: ResMut<BlockEntityIndex>| {
                    for (row, kind) in [
                        BlockKind::Generator,
                        BlockKind::Goal,
                        BlockKind::Teleport,
                        BlockKind::Material(fallback_material_id()),
                        scene,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        for x in [0, 1] {
                            let pos = IVec3::new(x, row as i32, 0);
                            let data = BlockData::new(kind, Facing::North);
                            world.insert(pos, data);
                            if kind == scene {
                                spawn_block_preview(
                                    &mut commands,
                                    &mut meshes,
                                    &assets,
                                    &world,
                                    pos,
                                    data,
                                );
                            } else {
                                super::super::spawn::spawn_block_model(
                                    &mut commands,
                                    &mut meshes,
                                    &assets,
                                    &world,
                                    pos,
                                    data,
                                    super::super::spawn::WorldRenderPhase::Editing
                                        .options(&assets, &mut index, pos, data),
                                );
                            }
                        }
                    }
                },
            )
            .unwrap();
        app.update();
        let mut surfaces = app
            .world_mut()
            .query::<(Entity, &JoiningBlock, &Mesh3d, &GlobalTransform)>();
        let count = |app: &App, entity: Entity| {
            let handle = &app.world().get::<Mesh3d>(entity).unwrap().0;
            app.world()
                .resource::<Assets<Mesh>>()
                .get(handle)
                .unwrap()
                .indices()
                .unwrap()
                .len()
        };
        let mut generators = Vec::new();
        let mut total = 0;
        for (entity, group, _, pose) in surfaces.iter(app.world()) {
            assert_eq!(
                count(&app, entity),
                30,
                "{:?} should have five faces",
                group.kind
            );
            if group.kind == BlockKind::Generator {
                generators.push((pose.translation().x as i32, entity));
            }
            total += 1;
        }
        assert_eq!(total, 10);
        generators.sort_unstable();
        let [(_, a), (_, b)] = generators[..] else {
            panic!("expected two generators")
        };
        app.world_mut()
            .get_mut::<Transform>(b)
            .unwrap()
            .translation
            .x += 0.25;
        app.update();
        assert_eq!((count(&app, a), count(&app, b)), (36, 36));
        app.world_mut()
            .get_mut::<Transform>(b)
            .unwrap()
            .translation
            .x -= 0.25;
        app.update();
        assert_eq!((count(&app, a), count(&app, b)), (30, 30));
        app.world_mut().despawn(b);
        app.update();
        assert_eq!(count(&app, a), 36);
    }
}
