//! 按世界格坐标在六个面上展开周期纹理。

use bevy::prelude::*;
use serde::Deserialize;
use std::{num::NonZeroU16, path::Path};

use super::PendingTeleportSnap;
use super::components::BlockEntity;
use super::scene_mesh::{CUBE_FACES, Face, face_index, scene_block_mesh};
use crate::game::world::animation::AnimatedBlock;
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;

/// 图集构建和 UV 采样按同一行优先顺序定位花色。
pub(crate) fn atlas_cell(index: u32, grid: UVec2) -> UVec2 {
    UVec2::new(index % grid.x, index / grid.x)
}

/// 声明一种外观的 PNG 和相对出现权重。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TextureVariant {
    pub texture: String,
    pub weight: NonZeroU16,
}

/// 决定一个世界格或一整幅共面的纹理共享同一次抽样。
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum VariantScope {
    Cell,
    #[default]
    Tile,
}

/// 定义纹理周期、材质系数及可选的加权外观。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorldTextureConfig {
    pub size: [NonZeroU16; 2],
    pub roughness: Option<f32>,
    pub reflectance: Option<f32>,
    #[serde(default)]
    pub variants: Vec<TextureVariant>,
    #[serde(default)]
    variant_scope: VariantScope,
}

impl WorldTextureConfig {
    /// 检查立方体材质参数，并限制变体文件位于本资源包内。
    pub(crate) fn validate(&self, dir: &Path, model: bool, connected: bool) -> Result<(), String> {
        if model
            || connected
            || [self.roughness, self.reflectance]
                .into_iter()
                .flatten()
                .any(|v| !(0.0..=1.0).contains(&v))
        {
            return Err(format!(
                "{}: world_texture requires a plain textured cube and PBR factors in 0..=1",
                dir.display()
            ));
        }
        for variant in &self.variants {
            let name = &variant.texture;
            if name.contains(['/', '\\', ':'])
                || Path::new(name).extension().and_then(|s| s.to_str()) != Some("png")
            {
                return Err(format!(
                    "{}: invalid world texture filename {name:?}",
                    dir.display()
                ));
            }
        }
        Ok(())
    }

    /// 为一次资源加载预计算图集行列和权重区间。
    pub(crate) fn layout(&self) -> WorldTexture {
        let mut total = 0u64;
        let weights: Vec<_> = self
            .variants
            .iter()
            .map(|v| {
                total += u64::from(v.weight.get());
                total
            })
            .collect();
        let count = weights.len().max(1) as u32;
        let columns = (count - 1).isqrt() + 1;
        WorldTexture {
            size: self.size.map(|n| i32::from(n.get())),
            grid: UVec2::new(columns, count.div_ceil(columns)),
            weights,
            scope: self.variant_scope,
        }
    }
}

/// 用累计权重和图集布局生成静态区块、预览和运动材料的 UV。
#[derive(Clone)]
pub(crate) struct WorldTexture {
    size: [i32; 2],
    pub grid: UVec2,
    weights: Vec<u64>,
    scope: VariantScope,
}

/// 混合整格坐标的所有位，使同一坐标在各平台和各次加载中产生相同抽样。
fn position_hash(pos: IVec3) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for axis in pos.to_array() {
        h = (h ^ u64::from(axis as u32)).wrapping_mul(0x100000001b3);
    }
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58476d1ce4e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d049bb133111eb);
    h ^ (h >> 31)
}

impl WorldTexture {
    /// 变体资源不可读时，保留纹理周期并恢复底图的完整采样范围。
    pub(crate) fn use_base_texture(&mut self) {
        self.weights.clear();
        self.grid = UVec2::ONE;
    }

    /// 按世界面的两个轴划分整幅纹理，并保留垂直轴上的层号。
    fn variant(&self, pos: IVec3, normal: IVec3) -> u32 {
        let Some(&total) = self.weights.last() else {
            return 0;
        };
        let Face(_, right, up) = CUBE_FACES[face_index(normal)];
        let period = normal.abs() + right.abs() * self.size[0] + up.abs() * self.size[1];
        let key = match self.scope {
            VariantScope::Cell => pos,
            VariantScope::Tile => pos.div_euclid(period),
        };
        let draw = position_hash(key) % total;
        self.weights.partition_point(|&end| end <= draw) as u32
    }

    /// 为生成器和验收器的小模型生成一个定位在世界原点的图集模板。
    pub(crate) fn preview_mesh(&self) -> Mesh {
        super::scene_mesh::cube_with_uvs(self.uvs(IVec3::ZERO, Facing::North))
            .with_generated_tangents()
            .expect("world texture preview has nondegenerate UVs")
    }

    /// 为材料及预览生成独立立方体网格，附带法线贴图所需切线。
    pub(super) fn mesh(
        &self,
        pos: IVec3,
        facing: Facing,
        world: &WorldBlocks,
        assets: &WorldRenderAssets,
    ) -> Mesh {
        scene_block_mesh(pos, world, assets, &self.uvs(pos, facing))
            .with_generated_tangents()
            .expect("world texture cube has six nondegenerate UV rectangles")
    }

    /// 在浮点转换前取整格余数，令远处和负坐标共享原点处的板缝。
    pub(crate) fn uvs(&self, pos: IVec3, facing: Facing) -> [[f32; 2]; 24] {
        let [w, h] = self.size;
        let mut uvs = [[0.; 2]; 24];
        for (face, face_uvs) in CUBE_FACES.into_iter().zip(uvs.chunks_exact_mut(4)) {
            let rotated = face.rotated(facing);
            let Face(normal, right, up) = CUBE_FACES[face_index(rotated.0)];
            let tile = atlas_cell(self.variant(pos, normal), self.grid).as_vec2();
            // 纹理轴固定在世界面上，模型旋转只改变四个顶点的对应关系。
            let project = |axis: IVec3, period: i32, offset: IVec3| {
                let positive = axis.abs();
                let local = pos.dot(positive).rem_euclid(period) + offset.dot(positive);
                let value = local as f32 / period as f32;
                if axis == positive { value } else { 1. - value }
            };
            for (uv, corner) in face_uvs.iter_mut().zip(rotated.corners()) {
                let offset = (corner + IVec3::ONE) / 2;
                let local = Vec2::new(project(right, w, offset), project(-up, h, offset));
                *uv = ((local + tile) / self.grid.as_vec2()).to_array();
            }
        }
        uvs
    }
}

/// 标记拥有独立 UV 网格的运动材料，并记住当前纹理位置。
#[derive(Component)]
pub(super) struct WorldTexturePose(pub IVec3, pub Facing);

/// 在移动或传送落定时重新投影，运动中保留起点的纹理。
pub(super) fn settle_world_textures(
    mut ended: RemovedComponents<AnimatedBlock>,
    mut teleported: RemovedComponents<PendingTeleportSnap>,
    changed: Query<Entity, (Changed<BlockEntity>, With<WorldTexturePose>)>,
    mut surfaces: Query<
        (
            &BlockEntity,
            &mut Mesh3d,
            &mut WorldTexturePose,
            &mut super::JoiningBlock,
            &mut Transform,
        ),
        (Without<AnimatedBlock>, Without<PendingTeleportSnap>),
    >,
    world: Res<WorldBlocks>,
    assets: Option<Res<WorldRenderAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(assets) = assets else { return };
    for entity in ended.read().chain(teleported.read()).chain(changed.iter()) {
        let Ok((block, mut mesh, mut pose, mut joining, mut transform)) = surfaces.get_mut(entity)
        else {
            continue;
        };
        let Some(data) = world.blocks().get(&block.pos) else {
            continue;
        };
        let facing = data.facing;
        let rotation = Quat::from_rotation_y(facing.yaw());
        if transform.rotation != rotation {
            transform.rotation = rotation;
        }
        if pose.0 == block.pos && pose.1 == facing {
            continue;
        }
        if let Some(texture) = assets.world_texture(data.kind) {
            mesh.0 = meshes.add(texture.mesh(block.pos, facing, &world, &assets));
            joining.set_changed();
            pose.0 = block.pos;
            pose.1 = facing;
        }
    }
}
