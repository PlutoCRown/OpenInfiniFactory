//! 由共面邻接关系选择图集面片，场景网格和材料实体使用同一套规则。

use std::collections::HashSet;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::game::blocks::BlockData;
use crate::game::world::animation::AnimatedBlock;
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::{BlockEntityIndex, PendingTeleportSnap};

use super::scene_mesh::{CUBE_FACES, SCENE_FACE_NEIGHBOR};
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
            let [a, b, _, d] = CUBE_FACES[i].0.map(Vec3::from);
            let normal = local_to_world(facing, SCENE_FACE_NEIGHBOR[i]);
            let right = local_to_world(facing, (b - a).as_ivec3());
            let up = local_to_world(facing, (d - a).as_ivec3());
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
            return std::array::from_fn(|i| self.uv(tiles[i / 4])[i % 4]);
        }
        std::array::from_fn(|i| {
            let face = i / 4;
            let local_normal = facing.inverse_rotate_offset(SCENE_FACE_NEIGHBOR[face]);
            let local_face = SCENE_FACE_NEIGHBOR
                .iter()
                .position(|&normal| normal == local_normal)
                .expect("cube face is axis-aligned");
            let world_corner = Vec3::from(CUBE_FACES[face].0[i % 4]);
            let local_corner = facing
                .inverse_rotate_offset((world_corner * 2.0).as_ivec3())
                .as_vec3()
                * 0.5;
            let local_corners = CUBE_FACES[local_face].0;
            let corner = local_corners
                .iter()
                .position(|&p| p == local_corner.to_array())
                .expect("cube corner has a local counterpart");
            self.uv(tiles[local_face])[corner]
        })
    }

    /// 六面完整材料立方体保留公共边，分离动画可以立刻显示侧面。
    pub fn mesh_for(&self, tiles: FaceTiles) -> Mesh {
        let positions: Vec<_> = CUBE_FACES
            .into_iter()
            .flat_map(|(corners, _)| corners)
            .collect();
        let normals: Vec<_> = CUBE_FACES
            .into_iter()
            .flat_map(|(_, normal)| [normal; 4])
            .collect();
        let uvs: Vec<_> = tiles.into_iter().flat_map(|tile| self.uv(tile)).collect();
        let indices: Vec<_> = (0..6)
            .flat_map(|face| [0, 1, 2, 0, 2, 3].map(|i| face * 4 + i))
            .collect();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_indices(Indices::U32(indices))
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    }

    /// 将一个面片格投影为左下、右下、右上、左上的四个 UV。
    fn uv(&self, tile: u8) -> [[f32; 2]; 4] {
        let tile = u32::from(tile);
        let left = (tile % ATLAS_COLUMNS) as f32 * self.step;
        let top = (tile / ATLAS_COLUMNS) as f32 * self.step;
        let (u0, u1) = (left + self.inset, left + self.step - self.inset);
        let (v0, v1) = (top + self.inset, top + self.step - self.inset);
        [[u0, v1], [u1, v1], [u1, v0], [u0, v0]]
    }
}

/// 把方块局部偏移旋转到世界网格。
pub(super) fn local_to_world(facing: Facing, offset: IVec3) -> IVec3 {
    match facing {
        Facing::East => Facing::West.inverse_rotate_offset(offset),
        Facing::West => Facing::East.inverse_rotate_offset(offset),
        _ => facing.inverse_rotate_offset(offset),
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
        && !world.blocks().get(&(pos + normal)).is_some_and(|cover| {
            cover.kind == block.kind || assets.scene_occludes_faces(cover.kind)
        })
}

/// 动态材料当前所用的格号，只有格号改变时才替换网格。
#[derive(Component)]
pub(super) struct ConnectedMaterialTiles(pub FaceTiles);

/// 记录逻辑格更新和动画落点，合并到同一次外观更新。
#[derive(Resource, Default)]
pub(super) struct ConnectedMaterialDirty(HashSet<IVec3>);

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
                .0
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
            dirty.0.insert(block.pos);
        }
    }
    if dirty.0.is_empty() {
        return;
    }
    let Some(assets) = assets.filter(|assets| assets.has_connected_materials()) else {
        dirty.0.clear();
        return;
    };
    let mut affected = HashSet::new();
    for pos in dirty.0.drain() {
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    affected.insert(pos + IVec3::new(x, y, z));
                }
            }
        }
    }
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
        let tiles = texture.tiles(block.facing, |offset, normal| {
            let neighbor = pos + offset;
            if pending || !matching_face(&world, &assets, block, neighbor, normal) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 检验孤立面、凹角以及完整内部面均选到正确的图集格。
    #[test]
    fn chooses_valid_atlas_tiles_from_coplanar_neighbors() {
        let mut meshes = Assets::default();
        let texture = ConnectedTexture::new(&mut meshes, 1024, false, false);
        let tiles = texture.tiles(Facing::North, |_, _| false);
        assert_eq!(tiles, [0; 6]);

        let l = HashSet::from([IVec3::Y, IVec3::X]);
        let tiles = texture.tiles(Facing::North, |offset, normal| {
            normal == IVec3::Z && l.contains(&offset)
        });
        assert_eq!(tiles[0], TILE_LOOKUP[0b0000_0011]);
        let filled = texture.tiles(Facing::North, |offset, normal| {
            normal == IVec3::Z && (l.contains(&offset) || offset == IVec3::Y + IVec3::X)
        });
        assert_eq!(filled[0], TILE_LOOKUP[0b0010_0011]);
        assert_ne!(filled[0], tiles[0]);
        assert_eq!(texture.tiles(Facing::North, |_, _| true), [46; 6]);
    }

    /// 顶底面固定选独立贴图；旋转方块只改变它们在世界中的 UV 方向。
    #[test]
    fn separate_top_and_bottom_remain_independent() {
        let mut meshes = Assets::default();
        let texture = ConnectedTexture::new(&mut meshes, 1024, true, true);
        let tiles = texture.tiles(Facing::East, |_, _| true);
        assert_eq!(tiles, [46, 46, 46, 46, TOP, BOTTOM]);
        let north = texture.world_uvs(tiles, Facing::North);
        let east = texture.world_uvs(tiles, Facing::East);
        assert_ne!(north[16..20], east[16..20]);
        assert!(east[16..20].iter().all(|uv| texture.uv(TOP).contains(uv)));
    }

    /// 运行正式方块生成和动画刷新，验证移动中不会提前连接目标邻居。
    #[test]
    fn material_joins_stationary_neighbors_after_landing() {
        use bevy::ecs::system::RunSystemOnce;

        use crate::game::blocks::{BlockKind, MaterialBlockId};
        use crate::game::connected_texture::ConnectedTexturePack;
        use crate::game::material_blocks::{MaterialBlockPresentation, MaterialBlockRegistry};
        use crate::game::world::animation::{AnimationTiming, BlockAnimation, BlockAnimationKind};

        let kind = BlockKind::Material(MaterialBlockId(u16::MAX - 10));
        let BlockKind::Material(id) = kind else {
            unreachable!()
        };
        let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/material_blocks/joined_enamel");
        let mut registry = MaterialBlockRegistry::default();
        registry.insert(MaterialBlockPresentation {
            id,
            string_id: "test_connected_material".to_owned(),
            model_path: None,
            texture_path: Some(pack.join("texture.png")),
            world_texture: None,
            connected_texture: Some(ConnectedTexturePack {
                atlas: pack.join("connected.png"),
                top: false,
                bottom: false,
            }),
            normal_path: None,
            icon_path: None,
            color: crate::game::blocks::rgb(0.5, 0.5, 0.5),
        });
        let mut meshes = Assets::default();
        let mut materials = Assets::default();
        let mut images = Assets::default();
        let mut assets = WorldRenderAssets::new(
            &mut meshes,
            &mut materials,
            &mut Assets::default(),
            &mut images,
            &Default::default(),
            &registry,
            &Default::default(),
            &Default::default(),
        );
        assert!(assets.connected_texture(kind).is_some());

        let texture = |handle: Handle<StandardMaterial>| {
            materials
                .get(&handle)
                .unwrap()
                .base_color_texture
                .clone()
                .unwrap()
        };
        let base = texture(assets.block_material(kind));
        let atlas = texture(assets.scene_material(kind).unwrap());
        assert_ne!(base, atlas);
        assert_eq!(texture(assets.break_debris_material(kind)), base);
        assert_eq!(texture(assets.block_preview_material(kind)), atlas);
        assert!(assets.scene_material(BlockKind::Conveyor).is_none());
        let mut ghosts = Assets::default();
        assets.install_goal_ghost_materials(&materials, &mut ghosts, &mut images);
        assert_eq!(
            ghosts
                .get(&assets.goal_ghost_material(kind).unwrap())
                .unwrap()
                .base_color_texture,
            atlas
        );

        let left = IVec3::Y;
        let right = left + IVec3::X;
        let mut world = WorldBlocks::default();
        for pos in [left, right] {
            world.insert(pos, BlockData::new(kind, Facing::North));
        }

        let mut app = App::new();
        app.insert_resource(meshes)
            .insert_resource(assets)
            .insert_resource(world)
            .init_resource::<BlockEntityIndex>()
            .init_resource::<ConnectedMaterialDirty>()
            .add_systems(Update, update_material_tiles);
        let (left_entity, right_entity) = app
            .world_mut()
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      world: Res<WorldBlocks>,
                      assets: Res<WorldRenderAssets>,
                      mut index: ResMut<BlockEntityIndex>| {
                    let left_data = world.blocks()[&left];
                    let left_entity = super::super::spawn::spawn_block_model(
                        &mut commands,
                        &mut meshes,
                        &assets,
                        &world,
                        left,
                        left_data,
                        super::super::spawn::WorldRenderPhase::Editing
                            .options(&assets, &mut index, left, left_data),
                    );
                    let right_data = world.blocks()[&right];
                    let right_entity = super::super::spawn::spawn_block_model(
                        &mut commands,
                        &mut meshes,
                        &assets,
                        &world,
                        right,
                        right_data,
                        super::super::SpawnBlockOpts {
                            animation: Some(BlockAnimation {
                                block_id: right_data.id,
                                from_pos: right + IVec3::X,
                                to_pos: right,
                                from_facing: Facing::North,
                                to_facing: Facing::North,
                                kind: BlockAnimationKind::Move,
                                duration: None,
                                progress: None,
                            }),
                            ..super::super::spawn::WorldRenderPhase::Editing
                                .options(&assets, &mut index, right, right_data)
                        },
                    );
                    queue_material_tiles(&mut commands, [right]);
                    (left_entity, right_entity)
                },
            )
            .unwrap();
        app.update();
        let tiles =
            |app: &App, entity| app.world().get::<ConnectedMaterialTiles>(entity).unwrap().0;
        assert_eq!(tiles(&app, left_entity), [0; 6]);
        assert_eq!(tiles(&app, right_entity), [0; 6]);

        app.world_mut()
            .entity_mut(right_entity)
            .remove::<AnimatedBlock>();
        app.update();
        assert_eq!(tiles(&app, left_entity)[0], TILE_LOOKUP[2]);
        assert_eq!(tiles(&app, right_entity)[0], TILE_LOOKUP[8]);

        // 同一个结构的两块材料一起平移时，保持拼在一起。
        for (pos, entity) in [(left, left_entity), (right, right_entity)] {
            let data = app.world().resource::<WorldBlocks>().blocks()[&pos];
            app.world_mut()
                .entity_mut(entity)
                .insert(AnimatedBlock::new(
                    BlockAnimation {
                        block_id: data.id,
                        from_pos: pos - IVec3::Z,
                        to_pos: pos,
                        from_facing: Facing::North,
                        to_facing: Facing::North,
                        kind: BlockAnimationKind::Move,
                        duration: None,
                        progress: None,
                    },
                    AnimationTiming::edit(),
                    |pos, facing| {
                        crate::game::world::animation::block_pose(data, pos, facing, true)
                    },
                ));
        }
        app.world_mut()
            .resource_mut::<ConnectedMaterialDirty>()
            .0
            .insert(left);
        app.update();
        assert_eq!(tiles(&app, left_entity)[0], TILE_LOOKUP[2]);
        assert_eq!(tiles(&app, right_entity)[0], TILE_LOOKUP[8]);
    }
}
