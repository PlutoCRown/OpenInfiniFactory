//! 场景刷新时使用的实体、网格和分块索引。

use super::spawn::{SpawnBlockOpts, SpawnMode, spawn_block_model};
use super::{
    BlockEntity, BlockEntityIndex, BlockEntityLayer, SceneChunkMeshes, WorldRenderAssets,
    clear_scene_chunks, rebuild_all_scene_chunks,
};
use crate::game::blocks::{BlockData, BlockKind};
use crate::game::simulation::motion::PusherMotion;
use crate::game::world::animation::{AnimationTiming, BlockAnimation};
use crate::game::world::grid::WorldBlocks;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

/// 编辑刷新与回合视觉共用的渲染可变内核
pub struct SceneRenderMut<'a, 'b, 's> {
    pub commands: &'a mut Commands<'b, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub render_assets: &'a WorldRenderAssets,
    pub block_index: &'a mut BlockEntityIndex,
    pub scene_chunks: &'a mut SceneChunkMeshes,
}

impl SceneRenderMut<'_, '_, '_> {
    /// 一次移除某一格的模型和登记，保留同格其他层。
    pub(super) fn despawn_at(&mut self, layer: BlockEntityLayer, pos: IVec3) {
        if let Some(entity) = self.block_index.remove_at(layer, pos) {
            self.commands.entity(entity).try_despawn();
        }
    }

    /// 编辑与模拟都只将变动的格子交给分块系统去重刷新。
    pub(super) fn sync_chunks(
        &mut self,
        world: &WorldBlocks,
        positions: impl IntoIterator<Item = IVec3>,
    ) {
        super::sync_scene_chunks_for_positions(
            self.commands,
            self.meshes,
            world,
            self.render_assets,
            self.scene_chunks,
            positions,
        );
    }
}

/// 一批世界实体共用的显示阶段和运动索引，整体重建与增量刷新使用相同规则。
#[derive(Clone, Copy)]
pub(super) struct VisualFrame<'a> {
    pub world: &'a WorldBlocks,
    pub animations: &'a HashMap<IVec3, BlockAnimation>,
    pub simulation: Option<SimulationVisuals<'a>>,
}

/// 同一回合的时间、电线状态和推杆动作始终一起提供，编辑态不读取这些数据。
#[derive(Clone, Copy)]
pub(super) struct SimulationVisuals<'a> {
    pub timing: AnimationTiming,
    pub powered_wires: &'a HashSet<IVec3>,
    pub pushers: &'a HashMap<IVec3, PusherMotion>,
}

impl<'a> VisualFrame<'a> {
    /// 编辑、切换验收外观与初次进入场景共用编辑时序。
    pub(super) fn editing(
        world: &'a WorldBlocks,
        animations: &'a HashMap<IVec3, BlockAnimation>,
    ) -> Self {
        Self {
            world,
            animations,
            simulation: None,
        }
    }

    /// 编辑帧没有模拟推杆动作。
    pub(super) fn pusher(&self, pos: IVec3) -> Option<&PusherMotion> {
        self.simulation?.pushers.get(&pos)
    }

    /// 统一挂载或更新实体，重叠系统层不使用同格工厂的推杆动作。
    pub(super) fn spawn(&self, scene: &mut SceneRenderMut, pos: IVec3, data: BlockData) {
        let animation = self
            .animations
            .get(&pos)
            .copied()
            .filter(|a| a.block_id == data.id);
        let pusher_animation = if data.kind.is_system_layer() {
            None
        } else {
            self.pusher(pos).copied()
        };
        self.spawn_or_sync_block_visual(scene, pos, data, animation, pusher_animation, None);
    }

    /// 运动实体先解绑再更新位置；其余实体通过与预览、图标相同的模型入口创建。
    pub(super) fn spawn_or_sync_block_visual(
        &self,
        scene: &mut SceneRenderMut,
        pos: IVec3,
        data: BlockData,
        animation: Option<BlockAnimation>,
        pusher_animation: Option<PusherMotion>,
        reuse: Option<Entity>,
    ) {
        let assets = scene.render_assets;
        let powered = data.kind == BlockKind::Wire
            && self
                .simulation
                .is_some_and(|sim| sim.powered_wires.contains(&pos));
        let opts = SpawnBlockOpts {
            material: if powered {
                assets.active_wire_material.clone()
            } else {
                assets.block_material(data.kind)
            },
            timing: self
                .simulation
                .map_or(AnimationTiming::edit(), |sim| sim.timing),
            animation,
            pusher_animation,
            mode: SpawnMode::World {
                index: scene.block_index,
                reuse,
                show_generator_preview: self.simulation.is_none(),
            },
        };
        spawn_block_model(
            scene.commands,
            scene.meshes,
            scene.render_assets,
            self.world,
            pos,
            data,
            opts,
        );
    }

    /// 只在场景切换时清空索引并重建全部非分块实体。
    pub(super) fn rebuild(&self, scene: &mut SceneRenderMut) {
        scene.block_index.clear();
        for (&pos, &data) in self
            .world
            .blocks()
            .iter()
            .filter(|(_, data)| !data.kind.is_scene())
            .chain(self.world.system_blocks())
        {
            self.spawn(scene, pos, data);
        }
        rebuild_all_scene_chunks(
            scene.commands,
            scene.meshes,
            self.world,
            scene.render_assets,
            scene.scene_chunks,
        );
    }
}

/// 无动画全量重建世界方块实体。
pub fn rebuild_world(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    index: &mut BlockEntityIndex,
    scene_chunks: &mut SceneChunkMeshes,
) {
    VisualFrame::editing(world, &HashMap::new()).rebuild(&mut SceneRenderMut {
        commands,
        meshes,
        render_assets: assets,
        block_index: index,
        scene_chunks,
    });
}

/// 销毁全部方块实体并清空索引
pub fn despawn_world(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    block_entities: &Query<Entity, With<BlockEntity>>,
    index: &mut BlockEntityIndex,
    scene_chunks: &mut SceneChunkMeshes,
) {
    index.clear();
    clear_scene_chunks(commands, meshes, scene_chunks);
    for entity in block_entities {
        commands.entity(entity).despawn();
    }
}

/// 运行时重建：含推动动画与通电电线材质
pub fn rebuild_world_with_runtime_animations(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    animations: &HashMap<IVec3, BlockAnimation>,
    pusher_animations: &HashMap<IVec3, PusherMotion>,
    timing: AnimationTiming,
    powered_wires: &HashSet<IVec3>,
    index: &mut BlockEntityIndex,
    scene_chunks: &mut SceneChunkMeshes,
) {
    VisualFrame {
        world,
        animations,
        simulation: Some(SimulationVisuals {
            timing,
            powered_wires,
            pushers: pusher_animations,
        }),
    }
    .rebuild(&mut SceneRenderMut {
        commands,
        meshes,
        render_assets: assets,
        block_index: index,
        scene_chunks,
    });
}
