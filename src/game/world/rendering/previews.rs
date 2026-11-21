use bevy::prelude::*;

use super::components::EditPreview;
use super::spawn::{SpawnBlockOpts, SpawnMode, spawn_block_model};
use crate::game::blocks::BlockData;
use crate::game::world::animation::AnimationTiming;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;

/// 清除所有编辑预览实体
pub fn despawn_edit_previews(commands: &mut Commands, previews: &Query<Entity, With<EditPreview>>) {
    for entity in previews {
        commands.entity(entity).despawn();
    }
}

/// 生成带完整模型的放置预览方块
pub fn spawn_block_preview(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    pos: IVec3,
    data: BlockData,
) {
    spawn_block_model(
        commands,
        meshes,
        assets,
        world,
        pos,
        data,
        SpawnBlockOpts {
            material: assets.block_preview_material(data.kind),
            animation: None,
            pusher_animation: None,
            timing: AnimationTiming::edit(),
            mode: SpawnMode::Preview,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::blocks::BlockKind;
    use crate::game::world::direction::Facing;
    use crate::game::world::rendering::{FactoryDebugOverlay, ShadowProxyMaterial};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::light::{NotShadowCaster, NotShadowReceiver};

    /// 验证预览与传送带免投影，真实钻头仍保留两个阴影代理。
    #[test]
    fn placement_previews_exclude_child_meshes_and_shadow_proxies() {
        let mut meshes = Assets::default();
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
        let mut ecs = World::new();
        ecs.insert_resource(meshes);
        ecs.insert_resource(assets);
        let overlay = ecs.spawn(FactoryDebugOverlay).id();
        assert!(ecs.get::<NotShadowCaster>(overlay).is_some());
        ecs.run_system_once(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             assets: Res<WorldRenderAssets>| {
                let mut world = WorldBlocks::default();
                for (x, kind) in [
                    BlockKind::Conveyor,
                    BlockKind::ReverseConveyor,
                    BlockKind::Drill,
                ]
                .into_iter()
                .enumerate()
                {
                    let pos = IVec3::X * x as i32;
                    let data = BlockData::new(kind, Facing::North);
                    spawn_block_preview(&mut commands, &mut meshes, &assets, &world, pos, data);
                    let placed = pos + IVec3::Z;
                    world.insert(placed, data);
                    super::super::spawn::spawn_block_model(
                        &mut commands,
                        &mut meshes,
                        &assets,
                        &world,
                        placed,
                        world.blocks()[&placed],
                        super::super::spawn::WorldRenderPhase::Editing.options(
                            &assets,
                            &mut Default::default(),
                            placed,
                            data,
                        ),
                    );
                }
            },
        )
        .unwrap();
        let previews: Vec<_> = ecs
            .query_filtered::<Entity, With<EditPreview>>()
            .iter(&ecs)
            .collect();
        assert_eq!(previews.len(), 3);
        let conveyors: Vec<_> = ecs
            .query::<(Entity, &super::super::BlockEntity)>()
            .iter(&ecs)
            .filter_map(|(entity, block)| (block.pos.x < 2).then_some(entity))
            .collect();
        assert_eq!(conveyors.len(), 2);
        let children = ecs.query::<&Children>();
        let children = children.query_manual(&ecs);
        for root in previews.into_iter().chain(conveyors) {
            let parts: Vec<_> = children
                .iter_descendants::<Children>(root)
                .filter(|entity| ecs.get::<Mesh3d>(*entity).is_some())
                .collect();
            assert!(!parts.is_empty());
            for part in parts {
                assert!(ecs.get::<NotShadowCaster>(part).is_some());
                assert!(ecs.get::<NotShadowReceiver>(part).is_none());
                assert!(
                    ecs.get::<MeshMaterial3d<ShadowProxyMaterial>>(part)
                        .is_none()
                );
            }
        }
        assert_eq!(
            ecs.query_filtered::<Entity, (
                With<MeshMaterial3d<ShadowProxyMaterial>>,
                Without<NotShadowCaster>
            )>()
            .iter(&ecs)
            .count(),
            2
        );
    }
}
