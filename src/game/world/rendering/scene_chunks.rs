//! 静态场景方块按 chunk 合并 mesh，降低 Transform / 阴影可见性成本

use std::collections::{HashMap, HashSet};

use bevy::light::NotShadowCaster;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;

use super::components::GameplayScene;
use super::connected_texture::matching_face;
use super::scene_mesh::{MeshBucket, cells};
use super::shared_faces::SurfaceMesh;
use crate::game::blocks::BlockData;
use crate::game::world::direction::Facing;
use crate::game::world::grid::{WorldBlocks, grid_to_world};
use crate::game::world::render_assets::WorldRenderAssets;

/// 每个区块在单轴上容纳的格数。
const SCENE_CHUNK_SIZE: i32 = 16;

/// 合并后的场景 chunk 绘制实体
#[derive(Component)]
pub struct SceneChunkMesh;

/// 一次区块绘制对应的实体和网格。
struct ChunkDraw {
    entity: Entity,
    mesh: Handle<Mesh>,
}

/// 场景 chunk 合并网格索引
#[derive(Resource, Default)]
pub struct SceneChunkMeshes {
    by_chunk: HashMap<IVec3, Vec<ChunkDraw>>,
}

/// 格子坐标 → chunk 坐标
fn chunk_coord(pos: IVec3) -> IVec3 {
    pos.div_euclid(IVec3::splat(SCENE_CHUNK_SIZE))
}

/// chunk 原点（世界空间，对应 chunk 角格的整数坐标）
fn chunk_origin(chunk: IVec3) -> Vec3 {
    (chunk * SCENE_CHUNK_SIZE).as_vec3()
}

/// 销毁全部场景 chunk 绘制实体
pub fn clear_scene_chunks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    scene_chunks: &mut SceneChunkMeshes,
) {
    for draw in scene_chunks.by_chunk.values().flatten() {
        commands.entity(draw.entity).despawn();
    }
    forget_scene_chunks(meshes, scene_chunks);
}

/// 实体已由别处销毁时，只清索引并释放 mesh 资源
pub fn forget_scene_chunks(meshes: &mut Assets<Mesh>, scene_chunks: &mut SceneChunkMeshes) {
    for draw in scene_chunks.by_chunk.drain().flat_map(|(_, draws)| draws) {
        meshes.remove(draw.mesh.id());
    }
}

/// 全量重建所有含场景方块的 chunk
pub fn rebuild_all_scene_chunks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    scene_chunks: &mut SceneChunkMeshes,
) {
    clear_scene_chunks(commands, meshes, scene_chunks);
    let mut needed = HashSet::new();
    for (pos, data) in world.blocks() {
        if data.kind.is_scene() {
            needed.insert(chunk_coord(*pos));
        }
    }
    for chunk in needed {
        rebuild_one_chunk(commands, meshes, world, assets, scene_chunks, chunk);
    }
}

/// 按改动格标脏并立刻重建
pub fn sync_scene_chunks_for_positions(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    scene_chunks: &mut SceneChunkMeshes,
    positions: impl IntoIterator<Item = IVec3>,
) {
    // 直接枚举邻域涉及的区块，不必对每格进行 27 次哈希插入。
    let dirty: HashSet<_> = positions
        .into_iter()
        .flat_map(|pos| cells(chunk_coord(pos - IVec3::ONE), chunk_coord(pos + IVec3::ONE)))
        .collect();
    for chunk in dirty {
        rebuild_one_chunk(commands, meshes, world, assets, scene_chunks, chunk);
    }
}

/// 替换单个区块的绘制实体，按材质和投影能力合批。
fn rebuild_one_chunk(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    scene_chunks: &mut SceneChunkMeshes,
    chunk: IVec3,
) {
    if let Some(draws) = scene_chunks.by_chunk.remove(&chunk) {
        for draw in draws {
            commands.entity(draw.entity).despawn();
            meshes.remove(draw.mesh.id());
        }
    }

    let origin = chunk_origin(chunk);
    let min = chunk * SCENE_CHUNK_SIZE;
    let max = min + IVec3::splat(SCENE_CHUNK_SIZE - 1);

    // 共材质的方块仍须按投影设置分组，避免透光玻璃影响同区块的实体阴影。
    let mut buckets: HashMap<(Handle<StandardMaterial>, bool), MeshBucket> = HashMap::new();
    let mut shapes = HashMap::new();

    for pos in cells(min, max) {
        let Some(&data) = world.blocks().get(&pos).filter(|b| b.kind.is_scene()) else {
            continue;
        };
        let material = assets
            .scene_material(data.kind)
            .unwrap_or_else(|| assets.block_material(data.kind));
        let bucket = buckets
            .entry((material, assets.scene_casts_shadows(data.kind)))
            .or_default();
        let first = bucket.positions.len();
        append_scene_block(
            bucket,
            &mut shapes,
            meshes,
            assets,
            world,
            pos,
            data,
            origin,
        );
        // 合批顶点已完成朝向变换，补回区块原点后再计算纹理坐标。
        if let Some(projection) = assets.world_projection(data.kind) {
            for (uv, vertex) in bucket.uvs[first..]
                .iter_mut()
                .zip(&bucket.positions[first..])
            {
                *uv = projection.uv(origin + Vec3::from(*vertex));
            }
        }
    }

    let mut draws = Vec::with_capacity(buckets.len());
    for ((material, casts_shadow), bucket) in buckets {
        if bucket.indices.is_empty() {
            continue;
        }
        let mesh = meshes.add(bucket.into_mesh());
        let mut entity = commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(origin),
            Visibility::default(),
            SceneChunkMesh,
            GameplayScene,
            Pickable::IGNORE,
        ));
        if !casts_shadow {
            entity.insert(NotShadowCaster);
        }
        draws.push(ChunkDraw {
            entity: entity.id(),
            mesh,
        });
    }
    if !draws.is_empty() {
        scene_chunks.by_chunk.insert(chunk, draws);
    }
}

/// 把一个场景块可见的三角形加入所属区块。
fn append_scene_block(
    bucket: &mut MeshBucket,
    shapes: &mut HashMap<AssetId<Mesh>, SurfaceMesh>,
    meshes: &Assets<Mesh>,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    pos: IVec3,
    data: BlockData,
    origin: Vec3,
) {
    let connected_uvs = assets.connected_texture(data.kind).map(|texture| {
        let facing = if data.kind.is_directional() {
            data.facing
        } else {
            Facing::North
        };
        let tiles = texture.tiles(facing, |offset, normal| {
            matching_face(world, assets, data, pos + offset, normal)
        });
        texture.world_uvs(tiles, facing)
    });
    let world_uvs = assets
        .world_texture(data.kind)
        .map(|texture| texture.uvs(pos, Facing::North));
    if let Some(face_uvs) = world_uvs
        .as_ref()
        .or(connected_uvs.as_ref())
        .or_else(|| assets.scene_face_uvs(data.kind))
    {
        bucket.append_cube(pos, world, assets, face_uvs, origin, Some(data.kind));
        return;
    }

    let template = assets
        .scene_mesh(data.kind)
        .unwrap_or_else(|| assets.block_mesh(data.kind));
    let Some(template_mesh) = meshes.get(template.id()) else {
        return;
    };
    let rotation = |block: BlockData| {
        if block.kind.is_directional() {
            Quat::from_rotation_y(block.facing.yaw())
        } else {
            Quat::IDENTITY
        }
    };
    let shape = shapes
        .entry(template.id())
        .or_insert_with(|| SurfaceMesh::read(template_mesh));
    let mask = shape.hidden_faces(rotation(data), |offset| {
        world
            .blocks()
            .get(&(pos + offset))
            .copied()
            .filter(|neighbor| neighbor.kind == data.kind)
            .map(rotation)
    });
    let translation = grid_to_world(pos) - origin;
    append_transformed_mesh(
        bucket,
        template_mesh,
        shape.indices(mask),
        translation,
        rotation(data),
    );
}

/// 保留异形块原本的网格属性，并合入经过邻面剔除的索引。
fn append_transformed_mesh(
    bucket: &mut MeshBucket,
    template: &Mesh,
    indices: impl Iterator<Item = u32>,
    translation: Vec3,
    rotation: Quat,
) {
    let Some(VertexAttributeValues::Float32x3(src_pos)) =
        template.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let normals = match template.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => n.as_slice(),
        _ => &[],
    };
    let uvs = match template.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(u)) => u.as_slice(),
        _ => &[],
    };
    let base = bucket.positions.len() as u32;
    for (i, p) in src_pos.iter().enumerate() {
        let local = rotation * Vec3::from(*p) + translation;
        bucket.positions.push(local.to_array());
        let n = normals
            .get(i)
            .copied()
            .map(|n| (rotation * Vec3::from(n)).normalize_or_zero().to_array())
            .unwrap_or([0.0, 1.0, 0.0]);
        bucket.normals.push(n);
        bucket.uvs.push(uvs.get(i).copied().unwrap_or([0.0, 0.0]));
        bucket.colors.push([1.0, 1.0, 1.0, 1.0]);
    }
    for idx in indices {
        bucket.indices.push(base + idx);
    }
}
