//! 由共面邻接关系选择图集面片，场景网格和材料实体使用同一套规则。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::prelude::*;

use crate::game::blocks::{BlockData, BlockId, BlockKind};
use crate::game::simulation::structure_state::StructureState;
use crate::game::world::animation::AnimatedBlock;
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::{BlockEntityIndex, PendingTeleportSnap};

use super::scene_mesh::{CUBE_FACES, Face, cells, covered, face_index};
use super::{BlockEntity, WorldRenderAssets};

/// 图集采用 8 × 8 格，边缘扩展占每格四周 8 个像素。
pub(crate) const ATLAS_COLUMNS: u32 = 8;
/// 图集内每个面片四周重复的像素数。
pub(crate) const ATLAS_PADDING: u32 = 8;
/// 47 种连接面片之后是独立顶面。
const TOP: u8 = 47;
/// 图集中的独立底面。
const BOTTOM: u8 = 48;
/// 位序为上、右、下、左，再顺时针从左上开始排列四个角。
const CORNERS: [(usize, usize); 4] = [(0, 3), (0, 1), (2, 1), (2, 3)];

/// 六个局部面在图集中所用的格号。
pub(crate) type FaceTiles = [u8; 6];

/// 预先将有效的连接掩码映射为紧凑的格号。
const TILE_LOOKUP: [u8; 256] = {
    let mut slots = [0; 256];
    let mut next = 0;
    let mut mask = 0;
    while mask < 256 {
        if canonical_mask(mask as u8) == mask as u8 {
            slots[mask] = next;
            next += 1;
        }
        mask += 1;
    }
    assert!(next == TOP);
    slots
};

/// 对角必须同时连接围住它的两条边。
const fn canonical_mask(mut mask: u8) -> u8 {
    let mut corner = 0;
    while corner < 4 {
        let (a, b) = CORNERS[corner];
        let required = (1 << a) | (1 << b);
        if mask & required != required {
            mask &= !(1 << (4 + corner));
        }
        corner += 1;
    }
    mask
}

/// 共用图集的采样区域与单块模型。
#[derive(Clone)]
pub(crate) struct ConnectedTexture {
    step: f32,
    inset: f32,
    pub isolated: FaceTiles,
    pub mesh: Handle<Mesh>,
}

impl ConnectedTexture {
    /// 生成单块预览模型，并通过尺寸确定每个格子的 UV 范围。
    pub fn new(meshes: &mut Assets<Mesh>, size: u32, top: bool, bottom: bool) -> Self {
        let mut isolated = [0; 6];
        if top {
            isolated[4] = TOP;
        }
        if bottom {
            isolated[5] = BOTTOM;
        }
        let mut texture = Self {
            step: 1.0 / ATLAS_COLUMNS as f32,
            inset: ATLAS_PADDING as f32 / size as f32,
            isolated,
            mesh: Handle::default(),
        };
        texture.mesh = meshes.add(texture.mesh_for(isolated));
        texture
    }

    /// 选择各面的图集格号，邻接只通过当前渲染使用的逻辑格和朝向读取。
    pub fn tiles(&self, facing: Facing, connects: impl Fn(IVec3, IVec3) -> bool) -> FaceTiles {
        let mut tiles = self.isolated;
        for (i, tile) in tiles.iter_mut().enumerate() {
            if *tile >= TOP {
                continue;
            }
            let Face(normal, right, up) = CUBE_FACES[i].rotated(facing);
            let sides = [up, right, -up, -right];
            let mut mask = 0u8;
            for (index, side) in sides.into_iter().enumerate() {
                mask |= (connects(side, normal) as u8) << index;
            }
            for (index, (a, b)) in CORNERS.into_iter().enumerate() {
                let required = (1 << a) | (1 << b);
                if mask & required == required && connects(sides[a] + sides[b], normal) {
                    mask |= 1 << (4 + index);
                }
            }
            *tile = TILE_LOOKUP[mask as usize];
        }
        tiles
    }

    /// 生成世界顶点顺序所需 UV，让有朝向的顶底面随方块旋转。
    pub fn world_uvs(&self, tiles: FaceTiles, facing: Facing) -> [[f32; 2]; 24] {
        if facing == Facing::North {
            return tiles
                .map(|tile| self.uv(tile))
                .as_flattened()
                .try_into()
                .unwrap();
        }
        let mut result = [[0.; 2]; 24];
        for (face, uvs) in CUBE_FACES.into_iter().zip(result.chunks_exact_mut(4)) {
            let local = face_index(facing.inverse_rotate_offset(face.0));
            let tile = self.uv(tiles[local]);
            let corners = CUBE_FACES[local].rotated(facing).corners();
            for (uv, corner) in uvs.iter_mut().zip(face.corners()) {
                *uv = tile[corners.iter().position(|&p| p == corner).unwrap()];
            }
        }
        result
    }

    /// 六面完整材料立方体保留公共边，分离动画可以立刻显示侧面。
    pub fn mesh_for(&self, tiles: FaceTiles) -> Mesh {
        super::scene_mesh::cube_with_uvs(self.world_uvs(tiles, Facing::North))
    }

    /// 将一个面片格投影为左下、右下、右上、左上的四个 UV。
    fn uv(&self, tile: u8) -> [[f32; 2]; 4] {
        let cell = super::world_texture::atlas_cell(tile.into(), UVec2::splat(ATLAS_COLUMNS));
        let [left, top] = (cell.as_vec2() * self.step).to_array();
        let (u0, u1) = (left + self.inset, left + self.step - self.inset);
        let (v0, v1) = (top + self.inset, top + self.step - self.inset);
        [[u0, v1], [u1, v1], [u1, v0], [u0, v0]]
    }
}

/// 共面邻居必须同种，且其对应面未被同种邻块或不透明场景块盖住。
pub(super) fn matching_face(
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    block: BlockData,
    pos: IVec3,
    normal: IVec3,
) -> bool {
    world
        .blocks()
        .get(&pos)
        .is_some_and(|neighbor| neighbor.kind == block.kind)
        && !covered(world, assets, pos + normal, Some(block.kind))
}

/// 验收格按六面相邻成组，对角也只有两条相邻边都接通时才会参与选片。
pub(super) fn goal_mesh(
    meshes: &mut Assets<Mesh>,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    pos: IVec3,
    kind: BlockKind,
    facing: Facing,
) -> Handle<Mesh> {
    let Some(texture) = assets.connected_texture(kind) else {
        return assets.goal_ghost_mesh(kind);
    };
    let matches = |p| {
        world
            .system_blocks()
            .get(&p)
            .is_some_and(|b| b.kind == BlockKind::Goal)
            && world.goal_settings(p).material.map(BlockKind::Material) == Some(kind)
    };
    let facing = if kind.is_directional() {
        facing
    } else {
        Facing::North
    };
    let tiles = texture.tiles(facing, |offset, normal| {
        matches(pos + offset) && !matches(pos + offset + normal)
    });
    if tiles == texture.isolated {
        texture.mesh.clone()
    } else {
        meshes.add(texture.mesh_for(tiles))
    }
}

/// 动态材料当前所用的格号，只有格号改变时才替换网格。
#[derive(Component)]
pub(super) struct ConnectedMaterialTiles(pub FaceTiles);

/// 记录逻辑格更新和动画落点，合并到同一次外观更新。
#[derive(Resource, Default)]
pub(super) struct ConnectedMaterialDirty {
    seeds: HashSet<IVec3>,
    exact: HashSet<IVec3>,
    groups: Arc<HashMap<BlockId, BlockId>>,
}

/// 初次生成和重建的材料统一在结构表和实体索引就绪后选片。
pub(super) fn queue_new_material(
    event: On<Add<ConnectedMaterialTiles>>,
    blocks: Query<&BlockEntity>,
    mut dirty: ResMut<ConnectedMaterialDirty>,
) {
    if let Ok(block) = blocks.get(event.entity) {
        dirty.exact.insert(block.pos);
    }
}

/// 编辑或模拟提交时将受影响的种子格加入外观更新。
pub(crate) fn queue_material_tiles(
    commands: &mut Commands,
    positions: impl IntoIterator<Item = IVec3>,
) {
    let positions: Vec<_> = positions.into_iter().collect();
    if !positions.is_empty() {
        commands.queue(move |world: &mut World| {
            world
                .resource_mut::<ConnectedMaterialDirty>()
                .seeds
                .extend(positions);
        });
    }
}

/// 只刷新变动格的一圈，动画过程中仅允许同步刚体运动的邻块连纹理。
pub(super) fn update_material_tiles(
    mut dirty: ResMut<ConnectedMaterialDirty>,
    mut finished_moves: RemovedComponents<AnimatedBlock>,
    mut finished_teleports: RemovedComponents<PendingTeleportSnap>,
    assets: Option<Res<WorldRenderAssets>>,
    world: Res<WorldBlocks>,
    index: Res<BlockEntityIndex>,
    structures: Res<StructureState>,
    showcase: Option<Res<crate::game::showcase::StartMenuShowcase>>,
    blocks: Query<&BlockEntity>,
    mut meshes: ResMut<Assets<Mesh>>,
    motion: Query<
        (
            &BlockEntity,
            Option<&AnimatedBlock>,
            Has<PendingTeleportSnap>,
        ),
        With<ConnectedMaterialTiles>,
    >,
    mut surfaces: Query<(&mut Mesh3d, &mut ConnectedMaterialTiles, &mut Transform)>,
) {
    for entity in finished_moves.read().chain(finished_teleports.read()) {
        if let Ok((block, _, _)) = motion.get(entity) {
            dirty.seeds.insert(block.pos);
        }
    }
    let (world, index, structures) =
        showcase
            .as_deref()
            .map_or((&*world, &*index, &*structures), |showcase| {
                let (world, index) = showcase.goal_scene();
                (world, index, showcase.material_structures())
            });
    let groups = world.material_groups();
    if dirty.seeds.is_empty() && dirty.exact.is_empty() && Arc::ptr_eq(groups, &dirty.groups) {
        return;
    }
    let Some(assets) = assets.filter(|assets| assets.has_connected_materials()) else {
        dirty.seeds.clear();
        dirty.exact.clear();
        dirty.groups = groups.clone();
        return;
    };
    let dirty = &mut *dirty;
    // 即使焊点本身没有移动，合并或拆分也会影响远端相邻的材料。
    if !Arc::ptr_eq(groups, &dirty.groups) {
        let changed: HashSet<_> = groups
            .iter()
            .chain(dirty.groups.iter())
            .filter(|(id, _)| groups.get(id) != dirty.groups.get(id))
            .flat_map(|(&id, &rep)| [id, rep])
            .filter_map(|id| index.get_by_id(id))
            .filter_map(|entity| blocks.get(entity).ok())
            .filter_map(|block| structures.id_at(block.pos))
            .collect();
        for id in changed {
            if let Some(positions) = structures.structure_positions(id) {
                dirty.exact.extend(positions);
            }
        }
        dirty.groups = groups.clone();
    }
    dirty.exact.extend(
        dirty
            .seeds
            .drain()
            .flat_map(|pos| cells(pos - IVec3::ONE, pos + IVec3::ONE)),
    );
    let affected = dirty.exact.drain();
    for pos in affected {
        let Some(block) = world
            .blocks()
            .get(&pos)
            .copied()
            .filter(|data| data.kind.is_material())
        else {
            continue;
        };
        let Some(texture) = assets.connected_texture(block.kind) else {
            continue;
        };
        let Some(entity) = index.get_by_id(block.id) else {
            continue;
        };
        let Ok((_, animation, pending)) = motion.get(entity) else {
            continue;
        };
        let structure = structures.id_at(pos);
        let tiles = texture.tiles(block.facing, |offset, normal| {
            let neighbor = pos + offset;
            if pending
                || structure.is_none()
                || !matching_face(world, &assets, block, neighbor, normal)
                || structures.id_at(neighbor) != structure
            {
                return false;
            }
            let Some(neighbor) = index.get_animatable(neighbor) else {
                return false;
            };
            let Ok((_, other, false)) = motion.get(neighbor) else {
                return false;
            };
            match (animation, other) {
                (None, None) => true,
                (Some(a), Some(b)) => a.shares_rigid_motion(b),
                _ => false,
            }
        });
        let Ok((mut mesh, mut current, mut transform)) = surfaces.get_mut(entity) else {
            continue;
        };
        if animation.is_none() && !pending {
            transform.set_if_neq(Transform {
                rotation: Quat::from_rotation_y(block.facing.yaw()),
                ..*transform
            });
        }
        if current.0 != tiles {
            mesh.0 = if tiles == texture.isolated {
                texture.mesh.clone()
            } else {
                meshes.add(texture.mesh_for(tiles))
            };
            current.0 = tiles;
        }
    }
}
