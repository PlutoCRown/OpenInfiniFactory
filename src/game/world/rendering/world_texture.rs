//! 按世界格坐标在六个面上展开周期纹理。

use bevy::prelude::*;
use serde::Deserialize;
use std::num::NonZeroU16;

use super::PendingTeleportSnap;
use super::components::BlockEntity;
use super::scene_mesh::{CUBE_FACES, SCENE_FACE_NEIGHBOR, scene_block_mesh};
use crate::game::world::animation::AnimatedBlock;
use crate::game::world::direction::Facing;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;

/// 定义一张纹理沿面内两个世界轴各覆盖多少格。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorldTexture {
    pub size: [NonZeroU16; 2],
    pub roughness: Option<f32>,
    pub reflectance: Option<f32>,
}

impl WorldTexture {
    /// 校验只能在普通立方体上使用世界纹理，两项 PBR 系数均在单位区间内。
    pub(crate) fn validate(
        self,
        dir: &std::path::Path,
        model: bool,
        connected: bool,
    ) -> Result<(), String> {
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
        Ok(())
    }

    /// 为材料及预览生成独立立方体网格，附带法线贴图所需切线。
    pub(super) fn mesh(
        self,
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
    pub(crate) fn uvs(self, pos: IVec3, facing: Facing) -> [[f32; 2]; 24] {
        let [w, h] = self.size.map(|n| i32::from(n.get()));
        std::array::from_fn(|i| {
            let face = i / 4;
            let normal =
                super::connected_texture::local_to_world(facing, SCENE_FACE_NEIGHBOR[face]);
            let corner = (Vec3::from(CUBE_FACES[face].0[i % 4]) * 2.).as_ivec3();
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
            [
                if normal.z < 0 || normal.x > 0 {
                    1. - u
                } else {
                    u
                },
                if normal.y > 0 { v } else { 1. - v },
            ]
        })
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

    /// 用非方形周期验证六个面的连续性、负坐标和跨区块后相同的采样相位。
    #[test]
    fn seams_follow_world_cells() {
        let texture: WorldTexture = serde_json::from_str(r#"{"size":[2,3]}"#).unwrap();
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
        let texture: WorldTexture = serde_json::from_str(r#"{"size":[4,3]}"#).unwrap();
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
