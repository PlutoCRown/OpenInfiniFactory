//! 按世界格坐标在六个面上展开周期纹理。

use bevy::prelude::*;
use serde::Deserialize;
use std::{num::NonZeroU16, path::Path};

use super::PendingTeleportSnap;
use super::components::BlockEntity;
use super::scene_mesh::{CUBE_FACES, SCENE_FACE_NEIGHBOR, scene_block_mesh};
use crate::game::world::animation::AnimatedBlock;
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;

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
        let [w, h] = self.size;
        let period = if normal.y != 0 {
            IVec3::new(w, 1, h)
        } else if normal.z != 0 {
            IVec3::new(w, h, 1)
        } else {
            IVec3::new(1, h, w)
        };
        let key = match self.scope {
            VariantScope::Cell => pos,
            VariantScope::Tile => pos.div_euclid(period),
        };
        let draw = position_hash(key) % total;
        self.weights.partition_point(|&end| end <= draw) as u32
    }

    /// 为生成器和验收器的小模型生成一个定位在世界原点的图集模板。
    pub(crate) fn preview_mesh(&self) -> Mesh {
        let mut mesh = super::scene_mesh::cube_with_uvs(self.uvs(IVec3::ZERO, Facing::North));
        mesh.generate_tangents()
            .expect("world texture preview has nondegenerate UVs");
        mesh
    }

    /// 为材料及预览生成独立立方体网格，附带法线贴图所需切线。
    pub(super) fn mesh(
        &self,
        pos: IVec3,
        facing: Facing,
        world: &WorldBlocks,
        assets: &WorldRenderAssets,
    ) -> Mesh {
        let mut mesh = scene_block_mesh(pos, world, assets, &self.uvs(pos, facing));
        mesh.generate_tangents()
            .expect("world texture cube has six nondegenerate UV rectangles");
        mesh
    }

    /// 在浮点转换前取整格余数，令远处和负坐标共享原点处的板缝。
    pub(crate) fn uvs(&self, pos: IVec3, facing: Facing) -> [[f32; 2]; 24] {
        let [w, h] = self.size;
        let mut uvs = [[0.; 2]; 24];
        for (face, face_uvs) in uvs.chunks_exact_mut(4).enumerate() {
            let normal =
                super::connected_texture::local_to_world(facing, SCENE_FACE_NEIGHBOR[face]);
            let tile = self.variant(pos, normal);
            let col = (tile % self.grid.x) as f32;
            let row = (tile / self.grid.x) as f32;
            for (uv, corner) in face_uvs.iter_mut().zip(CUBE_FACES[face].0) {
                let corner = (Vec3::from(corner) * 2.).as_ivec3();
                let offset =
                    (super::connected_texture::local_to_world(facing, corner) + IVec3::ONE) / 2;
                let (a, b, da, db) = if normal.y != 0 {
                    (pos.x, pos.z, offset.x, offset.z)
                } else if normal.z != 0 {
                    (pos.x, pos.y, offset.x, offset.y)
                } else {
                    (pos.z, pos.y, offset.z, offset.y)
                };
                let u = (a.rem_euclid(w) + da) as f32 / w as f32;
                let v = (b.rem_euclid(h) + db) as f32 / h as f32;
                let u = if normal.z < 0 || normal.x > 0 {
                    1. - u
                } else {
                    u
                };
                let v = if normal.y > 0 { v } else { 1. - v };
                *uv = [
                    (u + col) / self.grid.x as f32,
                    (v + row) / self.grid.y as f32,
                ];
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 在一片草地上验证相对权重、六面一致和重新解析后的确定性。
    #[test]
    fn weighted_cells_repeat_after_reload() {
        let config = r#"{"size":[1,1],"variant_scope":"cell","variants":[
            {"texture":"grass.png","weight":95},{"texture":"flowers.png","weight":5}]}"#;
        let load = || {
            serde_json::from_str::<WorldTextureConfig>(config)
                .unwrap()
                .layout()
        };
        let (first, reloaded) = (load(), load());
        let mut flowers = 0;
        for z in -50..50 {
            for x in -50..50 {
                let pos = IVec3::new(x, -3, z);
                let variant = first.variant(pos, IVec3::Y);
                flowers += variant;
                let uvs = first.uvs(pos, Facing::East);
                assert_eq!(uvs, reloaded.uvs(pos, Facing::East));
                for face in uvs.chunks_exact(4) {
                    let center_u = (face[0][0] + face[2][0]) * 0.5;
                    assert_eq!((center_u * 2.0) as u32, variant);
                }
            }
        }
        assert!((400..600).contains(&flowers), "{flowers} flower cells");
    }

    /// 验证跨负坐标区块边界的整幅 2×3 瓷板在各个面向共用同一变体。
    #[test]
    fn whole_tiles_keep_one_variant_across_chunks() {
        let texture = serde_json::from_str::<WorldTextureConfig>(
            r#"{"size":[2,3],"variants":[
            {"texture":"a.png","weight":1},{"texture":"b.png","weight":1},
            {"texture":"c.png","weight":1}]}"#,
        )
        .unwrap()
        .layout();
        for (face, normal) in SCENE_FACE_NEIGHBOR.into_iter().enumerate() {
            let (a, b) = if normal.y != 0 {
                (IVec3::X, IVec3::Z)
            } else if normal.z != 0 {
                (IVec3::X, IVec3::Y)
            } else {
                (IVec3::Z, IVec3::Y)
            };
            let mut seen = [false; 3];
            for col in -15..15 {
                let origin = a * (col * 2) - b * 18;
                let variant = texture.variant(origin, normal);
                seen[variant as usize] = true;
                for x in 0..2 {
                    for y in 0..3 {
                        let pos = origin + x * a + y * b;
                        let uvs = texture.uvs(pos, Facing::North);
                        let corners = &uvs[4 * face..4 * face + 4];
                        let center_u = corners.iter().map(|uv| uv[0]).sum::<f32>() / 4.;
                        let center_v = corners.iter().map(|uv| uv[1]).sum::<f32>() / 4.;
                        assert_eq!(variant, (center_u * 2.) as u32 + 2 * (center_v * 2.) as u32);
                    }
                }
            }
            assert_eq!(seen, [true; 3]);
        }
    }

    /// 用非方形周期验证六个面的连续性、负坐标和跨区块后相同的采样相位。
    #[test]
    fn seams_follow_world_cells() {
        let texture = serde_json::from_str::<WorldTextureConfig>(r#"{"size":[2,3]}"#)
            .unwrap()
            .layout();
        for face in 0..6 {
            let [a, b, _, d] = CUBE_FACES[face].0.map(Vec3::from);
            let right = (b - a).as_ivec3();
            let up = (d - a).as_ivec3();
            for pos in [IVec3::splat(-17), IVec3::ZERO, IVec3::splat(15)] {
                let i = face * 4;
                let here = texture.uvs(pos, Facing::North);
                let same = |x: f32, y: f32| ((x - y) - (x - y).round()).abs() < 1e-6;
                let next = texture.uvs(pos + right, Facing::North);
                let above = texture.uvs(pos + up, Facing::North);
                for axis in 0..2 {
                    assert!(same(here[i + 1][axis], next[i][axis]));
                    assert!(same(here[i + 3][axis], above[i][axis]));
                }
                assert_eq!(
                    here[i..i + 4],
                    texture.uvs(pos + 2 * right + 3 * up, Facing::North)[i..i + 4]
                );
            }
        }
    }

    /// 同一世界角点在材料的四种朝向中应当采样相同像素。
    #[test]
    fn rotated_mesh_samples_the_same_world_corners() {
        let texture = serde_json::from_str::<WorldTextureConfig>(r#"{"size":[4,3]}"#)
            .unwrap()
            .layout();
        let pos = IVec3::new(-17, 9, 16);
        let original = texture.uvs(pos, Facing::North);
        for facing in [Facing::East, Facing::South, Facing::West] {
            let rotation = Quat::from_rotation_y(facing.yaw());
            let rotated = texture.uvs(pos, facing);
            for i in 0..24 {
                let (corners, normal) = CUBE_FACES[i / 4];
                let n = rotation * Vec3::from(normal);
                let p = rotation * Vec3::from(corners[i % 4]);
                let face = CUBE_FACES
                    .iter()
                    .position(|(_, axis)| n.abs_diff_eq(Vec3::from(*axis), 1e-5))
                    .unwrap();
                let corner = CUBE_FACES[face]
                    .0
                    .iter()
                    .position(|v| p.abs_diff_eq(Vec3::from(*v), 1e-5))
                    .unwrap();
                assert_eq!(rotated[i], original[4 * face + corner]);
            }
        }
    }
}
