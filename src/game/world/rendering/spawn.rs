use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::components::{
    BlockEntity, BlockEntityLayer, BlockIconRenderEntity, BlockIconRenderRoot, EditPreview,
    FactoryDebugOverlay, GeneratorConfigMaterialPreview, PendingGeneratedPreview,
};
use super::connected_texture::{ConnectedMaterialTiles, matching_face};
use super::connectors::{
    face_mark_transform, light_panel_transform, local_connector_offset, signal_neighbor_offsets,
    weld_neighbor_connects_to, wire_connects_to,
};
use super::scene_mesh::scene_block_mesh;
use crate::game::blocks::BlockPresent;
use crate::game::blocks::sign::visual::spawn_sign_visual;
use crate::game::blocks::teleport::visual::spawn_teleport_visual;
use crate::game::blocks::{
    BlockData, BlockKind, WeldConnectorBehavior, WireConnectorBehavior, spawn_factory_wire_arm,
    spawn_factory_wire_core, spawn_model_parts,
};
use crate::game::simulation::structure_state::StructureState;
use crate::game::world::animation::{
    AnimatedBlock, AnimationTiming, BlockAnimation, PusherAnimation, block_pose,
};
use crate::game::world::direction::Facing;
use crate::game::world::grid::{GoalSettings, MaterialFace, WorldBlocks};
use crate::game::world::render_assets::{FactoryVisual, WorldRenderAssets};
use crate::game::world::rendering::BlockEntityIndex;

/// 方块生成场景：决定索引、预览与图标等特殊行为
pub enum SpawnMode<'a> {
    /// 游玩/世界中的正式方块
    World {
        index: &'a mut BlockEntityIndex,
        show_generator_preview: bool,
    },
    /// 模拟待落地的半透明生成预览
    PendingGen,
    /// 离屏图标烘焙
    Icon {
        origin_offset: Vec3,
        layer: &'a RenderLayers,
    },
    /// 编辑放置预览
    Preview,
}

/// 方块模型生成的统一参数（材质、动画与时序 + 场景模式）
pub struct SpawnBlockOpts<'a> {
    pub material: Handle<StandardMaterial>,
    pub animation: Option<BlockAnimation>,
    pub pusher_animation: Option<PusherAnimation>,
    pub timing: AnimationTiming,
    pub mode: SpawnMode<'a>,
}

/// 世界当前的显示阶段，统一决定电线材质、编辑预览和动画时序。
#[derive(Clone, Copy)]
pub(super) enum WorldRenderPhase<'a> {
    Editing,
    Simulating {
        timing: AnimationTiming,
        powered_wires: &'a std::collections::HashSet<IVec3>,
    },
}

impl WorldRenderPhase<'_> {
    /// 按当前阶段取编辑或模拟的动画时序。
    pub(super) fn timing(self) -> AnimationTiming {
        match self {
            Self::Editing => AnimationTiming::edit(),
            Self::Simulating { timing, .. } => timing,
        }
    }

    /// 为正式世界实体选择材质与索引，具体运动由实际发生运动的调用者提供。
    pub(super) fn options<'i>(
        self,
        assets: &WorldRenderAssets,
        index: &'i mut BlockEntityIndex,
        pos: IVec3,
        data: BlockData,
    ) -> SpawnBlockOpts<'i> {
        let powered = matches!(self, Self::Simulating { powered_wires, .. } if data.kind == BlockKind::Wire && powered_wires.contains(&pos));
        SpawnBlockOpts {
            material: if powered {
                assets.active_wire_material.clone()
            } else {
                assets.block_material(data.kind)
            },
            timing: self.timing(),
            animation: None,
            pusher_animation: None,
            mode: SpawnMode::World {
                index,
                show_generator_preview: matches!(self, Self::Editing),
            },
        }
    }
}

/// 世界法线 → 方块局部法线（有向块的面片挂在已 yaw 的实体下）
fn face_mark_local_normal(data: BlockData, world_normal: IVec3) -> IVec3 {
    if data.kind.is_directional() {
        data.facing.inverse_rotate_offset(world_normal)
    } else {
        world_normal
    }
}

/// 工厂调试叠层材质（活动绿 / 固定红）
pub(crate) fn factory_debug_overlay_material(
    assets: &WorldRenderAssets,
    structure_state: &StructureState,
    pos: IVec3,
    kind: BlockKind,
) -> Option<Handle<StandardMaterial>> {
    if !kind.is_factory() {
        return None;
    }
    let anchored = structure_state
        .id_at(pos)
        .and_then(|id| structure_state.get(id))
        .is_some_and(|structure| structure.is_anchored());
    Some(if anchored {
        assets.inactive_factory_debug_material()
    } else {
        assets.active_factory_debug_material()
    })
}

/// 在方块子节点上挂工厂调试半透明壳
pub(crate) fn spawn_factory_debug_overlay(
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    material: Handle<StandardMaterial>,
) {
    parent.spawn((
        Mesh3d(assets.block.clone()),
        MeshMaterial3d(material),
        Transform::from_scale(Vec3::splat(1.03)),
        FactoryDebugOverlay,
        Pickable::IGNORE,
    ));
}

/// 在生成器/目标上挂所选材料的小预览块
fn spawn_selected_material_preview(
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    material: crate::game::blocks::MaterialBlockId,
    facing: crate::game::world::direction::Facing,
    stamps: [Option<crate::game::blocks::StampMaterialId>; 4],
    paints: [Option<crate::game::blocks::PaintMaterialId>; 4],
    icon_render: Option<(Vec3, &RenderLayers)>,
    mark_generator_config: bool,
) {
    let kind = BlockKind::material_block_kind(material);
    let rotation = if kind.is_directional() {
        Quat::from_rotation_y(facing.yaw())
    } else {
        Quat::IDENTITY
    };
    let mesh = assets
        .scene_mesh(kind)
        .unwrap_or_else(|| assets.block_mesh(kind));
    let mesh_material = assets
        .scene_material(kind)
        .unwrap_or_else(|| assets.block_material(kind));

    let mut child = parent.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(mesh_material),
        Transform {
            rotation,
            scale: Vec3::splat(0.76),
            ..default()
        },
    ));
    if mark_generator_config {
        child.insert(GeneratorConfigMaterialPreview);
    }
    if let Some((_, icon_layer)) = icon_render {
        child.insert((icon_layer.clone(), BlockIconRenderEntity));
    }
    child.with_children(|preview| {
        spawn_goal_attachment_previews(
            preview,
            assets,
            stamps,
            paints,
            icon_render.map(|(_, layer)| layer),
        );
    });
}

/// 按槽位把印花/漆挂到材料预览或验收幽灵上（像真实方块附着）
pub(crate) fn spawn_goal_attachment_previews(
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    stamps: [Option<crate::game::blocks::StampMaterialId>; 4],
    paints: [Option<crate::game::blocks::PaintMaterialId>; 4],
    icon_layer: Option<&RenderLayers>,
) {
    for (index, face) in GoalSettings::ATTACHMENT_FACES.iter().enumerate() {
        if let Some(paint) = paints[index] {
            let mut child = parent.spawn((
                Mesh3d(assets.face_mark_mesh(*face)),
                MeshMaterial3d(assets.face_mark_material(paint)),
                face_mark_transform(*face, 0.0),
            ));
            if let Some(layer) = icon_layer {
                child.insert((layer.clone(), BlockIconRenderEntity));
            }
        }
        if let Some(stamp) = stamps[index] {
            let kind = BlockKind::stamp_block_kind(stamp);
            // 与世界印花同 GLB：邻格中心 + facing.yaw（局部 +Z 朝宿主）
            let mesh = assets
                .scene_mesh(kind)
                .unwrap_or_else(|| assets.block_mesh(kind));
            let mesh_material = assets
                .scene_material(kind)
                .unwrap_or_else(|| assets.block_material(kind));
            let stamp_facing = match (face.x, face.y, face.z) {
                (1, 0, 0) => Facing::East,
                (-1, 0, 0) => Facing::West,
                (0, 0, 1) => Facing::South,
                (0, 0, -1) => Facing::North,
                _ => Facing::North,
            };
            let mut child = parent.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(mesh_material),
                Transform {
                    translation: face.as_vec3(),
                    rotation: Quat::from_rotation_y(stamp_facing.yaw()),
                    ..default()
                },
            ));
            if let Some(layer) = icon_layer {
                child.insert((layer.clone(), BlockIconRenderEntity));
            }
        }
    }
}

/// 生成待落地的半透明生成预览方块
pub fn spawn_pending_generated_block(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    pos: IVec3,
    data: BlockData,
    ready_turn: u64,
    animation: Option<BlockAnimation>,
    timing: AnimationTiming,
) {
    let entity = spawn_block_model(
        commands,
        meshes,
        assets,
        world,
        pos,
        data,
        SpawnBlockOpts {
            material: assets.block_material(data.kind),
            animation,
            pusher_animation: None,
            timing,
            mode: SpawnMode::PendingGen,
        },
    );
    commands.entity(entity).insert(PendingGeneratedPreview {
        pos,
        block: data,
        ready_turn,
    });
}

/// 核心：按数据生成方块模型、连接器与子部件
pub(crate) fn spawn_block_model(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    pos: IVec3,
    data: BlockData,
    opts: SpawnBlockOpts<'_>,
) -> Entity {
    let SpawnBlockOpts {
        material,
        animation,
        pusher_animation,
        timing,
        mode,
    } = opts;
    let (pending_generated_preview, show_generator_preview, icon_render, edit_preview, index) =
        match mode {
            SpawnMode::World {
                index,
                show_generator_preview,
            } => (false, show_generator_preview, None, None, Some(index)),
            SpawnMode::PendingGen => (true, false, None, None, None),
            SpawnMode::Icon {
                origin_offset,
                layer,
            } => (false, true, Some((origin_offset, layer)), None, None),
            SpawnMode::Preview => (false, true, None, Some(EditPreview), None),
        };

    let with_block_entity = index.is_some();
    let connected = assets.connected_texture(data.kind);
    let connected_material = connected.filter(|_| with_block_entity && data.kind.is_material());
    let tiles = connected_material.map(|texture| {
        if animation.is_some() {
            texture.isolated
        } else {
            texture.tiles(data.facing, |offset, normal| {
                matching_face(world, assets, data, pos + offset, normal)
            })
        }
    });

    let world_texture = assets.world_texture(data.kind);
    let (sample_pos, sample_facing) =
        animation.map_or((pos, data.facing), |a| (a.from_pos, a.from_facing));
    let sample_facing = if data.kind.is_directional() || data.kind.is_material() {
        sample_facing
    } else {
        Facing::North
    };

    let oriented_material =
        (connected.is_some() || world_texture.is_some()) && data.kind.is_material();
    let is_preview = edit_preview.is_some();
    let has_factory_visual = assets.factory_visual(data.kind).is_some();
    // 游玩态验收器：半透明目标材料 + 扫光；编辑/图标/放置预览仍用绿壳
    let use_goal_ghost = data.kind == BlockKind::Goal
        && assets.use_goal_play_visual()
        && !is_preview
        && icon_render.is_none();
    let goal_settings = use_goal_ghost.then(|| world.goal_settings(pos));
    let goal_material_kind =
        goal_settings.map(|settings| BlockKind::material_block_kind(settings.material));
    let ghost_rotation = goal_settings.map(|settings| {
        let material = BlockData::new(
            BlockKind::material_block_kind(settings.material),
            settings.facing,
        );
        block_pose(material, pos, settings.facing, false).rotation
    });
    let model_pose = |pos, facing| {
        let mut pose = block_pose(data, pos, facing, oriented_material);
        if let Some(rotation) = ghost_rotation {
            pose.rotation = rotation;
        }
        if let Some((origin, _)) = icon_render {
            pose.translation += origin;
        }
        pose
    };
    let animated = animation.map(|motion| AnimatedBlock::new(motion, timing, model_pose));
    let transform = animated
        .as_ref()
        .map(AnimatedBlock::transform)
        .unwrap_or_else(|| model_pose(pos, data.facing));

    // 根实体：验收器幽灵 / 零件壳 / 平台 / 场景或默认立方体
    let children_only = data.kind == BlockKind::Wire
        || data.kind == BlockKind::Teleport
        || data.kind == BlockKind::Sign
        || data.kind == BlockKind::WeldPoint
        || data.kind == BlockKind::PusherHead
        || data.kind == BlockKind::DrillHead
        || has_factory_visual;
    let mut entity = if let Some(mat_kind) = goal_material_kind {
        if let Some(ghost) = assets.goal_ghost_material(mat_kind) {
            commands.spawn((
                Mesh3d(assets.goal_ghost_mesh(mat_kind)),
                MeshMaterial3d(ghost),
                transform,
            ))
        } else {
            commands.spawn((
                Mesh3d(assets.block_mesh(data.kind)),
                MeshMaterial3d(material.clone()),
                transform,
            ))
        }
    } else if children_only {
        // 传送只用子节点 Portal 立方体，勿再挂默认实心壳（否则会叠 1.05 壳）
        commands.spawn((transform, Visibility::default()))
    } else {
        match assets.scene_material(data.kind) {
            Some(scene_material) => {
                let mesh = if let Some(texture) = world_texture {
                    meshes.add(texture.mesh(sample_pos, sample_facing, world, assets))
                } else if let Some((texture, tiles)) = connected_material.zip(tiles) {
                    if tiles == texture.isolated {
                        texture.mesh.clone()
                    } else {
                        meshes.add(texture.mesh_for(tiles))
                    }
                } else if icon_render.is_some() {
                    assets
                        .scene_mesh(data.kind)
                        .unwrap_or_else(|| assets.block_mesh(data.kind))
                } else if let Some(face_uvs) = assets.scene_face_uvs(data.kind) {
                    meshes.add(scene_block_mesh(pos, world, assets, face_uvs))
                } else {
                    assets
                        .scene_mesh(data.kind)
                        .unwrap_or_else(|| assets.block_mesh(data.kind))
                };
                commands.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(if is_preview {
                        material.clone()
                    } else {
                        scene_material
                    }),
                    transform,
                ))
            }
            None => commands.spawn((
                Mesh3d(assets.block_mesh(data.kind)),
                MeshMaterial3d(material.clone()),
                transform,
            )),
        }
    };

    // 连纹材料的网格由图集刷新系统管理；放置预览使用独立的静态模板。
    if !children_only
        && icon_render.is_none()
        && connected_material.is_none()
        && (is_preview || data.kind.is_material() || data.kind.is_transparent())
    {
        entity.insert(super::JoiningBlock {
            kind: data.kind,
            preview: is_preview || pending_generated_preview,
        });
    }

    if world_texture.is_some() && with_block_entity && data.kind.is_material() {
        entity.insert(super::world_texture::WorldTexturePose(
            sample_pos,
            sample_facing,
        ));
    }
    if let Some(tiles) = tiles {
        entity.insert(ConnectedMaterialTiles(tiles));
    }

    // 根实体组件：图标层 / BlockEntity / 预览 / 动画
    if let Some((_, icon_layer)) = icon_render {
        entity.insert((
            icon_layer.clone(),
            BlockIconRenderEntity,
            BlockIconRenderRoot,
        ));
    }

    if let Some(index) = index {
        let layer = BlockEntityLayer::from_kind(data.kind);
        entity.insert(BlockEntity {
            pos,
            id: data.id,
            layer,
        });
        index.insert(pos, data.id, layer, entity.id());
    }

    if let Some(edit_preview) = edit_preview {
        entity.insert(edit_preview);
    }

    if let Some(animated) = animated.filter(|_| !pending_generated_preview) {
        entity.insert(animated);
    }

    // 子节点：模型零件 → 焊接电弧 → 电线臂/灯板 → 材料漆 → 验收器附件 → 生成器预览 → 调试罩
    entity.with_children(|parent| {
        let mut model_root = parent.spawn((Transform::default(), Visibility::default()));
        if let Some((_, icon_layer)) = icon_render {
            model_root.insert((icon_layer.clone(), BlockIconRenderEntity));
        }
        model_root.with_children(|parent| {
            spawn_model_parts(
                parent,
                assets,
                data.kind,
                data.id,
                pusher_animation,
                icon_render.map(|(_, layer)| layer),
                is_preview,
            );
            if data.kind == BlockKind::Sign {
                spawn_sign_visual(
                    parent,
                    assets,
                    world,
                    pos,
                    data,
                    icon_render.map(|(_, layer)| layer),
                    is_preview,
                );
            }
            if data.kind == BlockKind::Teleport {
                spawn_teleport_visual(
                    parent,
                    assets,
                    pos,
                    icon_render.map(|(_, layer)| layer),
                    is_preview,
                );
            }
        });

        let render_behavior = data.kind.render_behavior(data.facing);

        if let Some(weld_connector) = render_behavior.weld_connector {
            let offsets = match weld_connector {
                WeldConnectorBehavior::AllSides => signal_neighbor_offsets().to_vec(),
                WeldConnectorBehavior::Offset(offset) => vec![offset],
            };
            for offset in offsets {
                let neighbor = pos + offset;
                if weld_neighbor_connects_to(world, neighbor, -offset) {
                    let local_offset = local_connector_offset(data, offset);
                    let mut child = parent.spawn(super::weld_arc::segment(
                        assets.weld_quad.clone(),
                        local_offset,
                    ));
                    if let Some((_, icon_layer)) = icon_render {
                        child.insert((icon_layer.clone(), BlockIconRenderEntity));
                    }
                }
            }
        }

        if let Some(wire_connector) = render_behavior.wire_connector {
            let face_allowed = |offset: IVec3| match wire_connector {
                WireConnectorBehavior::Device { blocked_offset } => offset != blocked_offset,
                WireConnectorBehavior::AllowOnly { offset: only } => offset == only,
                WireConnectorBehavior::Wire => true,
            };
            let factory_wire_ready = matches!(
                assets.factory_visual(BlockKind::Wire),
                Some(FactoryVisual::Wire { .. })
            );
            // 电线块 + 吸盘（中空，臂从腔内伸出）用工厂电线臂；其它设备仍用短黄柱
            let use_factory_wire = factory_wire_ready
                && (data.kind == BlockKind::Wire || data.kind == BlockKind::SuctionCup);
            let powered_wire = material == assets.active_wire_material;
            let mut connected_offsets = Vec::new();
            let mut panel_face_indices = std::collections::HashSet::new();
            for (face_index, offset) in signal_neighbor_offsets().into_iter().enumerate() {
                if !face_allowed(offset) {
                    continue;
                }
                // 本面有灯板：仍画该向臂（面板贴臂端）；信号隔断在 BFS，不在这里
                let has_panel = data.kind == BlockKind::Wire
                    && world
                        .wire_face_panels()
                        .contains(&MaterialFace::new(data.id, offset));
                let neighbor_connects = {
                    let neighbor = pos + offset;
                    let neighbor_block = world
                        .blocks()
                        .get(&neighbor)
                        .or_else(|| world.system_blocks().get(&neighbor));
                    neighbor_block.is_some_and(|block| {
                        if block.kind == BlockKind::Wire
                            && world
                                .wire_face_panels()
                                .contains(&MaterialFace::new(block.id, -offset))
                        {
                            return false;
                        }
                        wire_connects_to(block, -offset)
                    })
                };
                if !has_panel && !neighbor_connects {
                    continue;
                }
                if has_panel {
                    panel_face_indices.insert(face_index);
                }
                // 有向块：工厂臂按局部面选；世界 face_index 只给电线块用
                let arm_face = if data.kind == BlockKind::Wire {
                    face_index
                } else {
                    match local_connector_offset(data, offset) {
                        o if o == IVec3::X => 0,
                        o if o == IVec3::NEG_X => 1,
                        o if o == IVec3::Y => 2,
                        o if o == IVec3::NEG_Y => 3,
                        o if o == IVec3::Z => 4,
                        _ => 5,
                    }
                };
                connected_offsets.push((arm_face, offset));
                if !use_factory_wire {
                    let local_offset = local_connector_offset(data, offset);
                    let arm_scale = if has_panel { 0.8 } else { 1.0 };
                    let mut child = parent.spawn((
                        Mesh3d(assets.wire_connector_mesh(local_offset)),
                        MeshMaterial3d(if data.kind == BlockKind::Wire {
                            material.clone()
                        } else {
                            assets.wire_connector_material.clone()
                        }),
                        Transform {
                            translation: local_offset.as_vec3() * (0.174 * arm_scale),
                            scale: Vec3::new(
                                if local_offset.x != 0 { arm_scale } else { 1.0 },
                                if local_offset.y != 0 { arm_scale } else { 1.0 },
                                if local_offset.z != 0 { arm_scale } else { 1.0 },
                            ),
                            ..default()
                        },
                    ));
                    if let Some((_, icon_layer)) = icon_render {
                        child.insert((icon_layer.clone(), BlockIconRenderEntity));
                    }
                }
            }

            if use_factory_wire {
                // 中心核恒定显示，填拐角
                spawn_factory_wire_core(
                    parent,
                    assets,
                    icon_render.map(|(_, layer)| layer),
                    is_preview,
                );
                // 电线块：孤立/图标六向全画，单边连通补对向；吸盘：只画实际连通面
                let mut faces: Vec<usize> = if data.kind == BlockKind::Wire
                    && (connected_offsets.is_empty() || icon_render.is_some())
                {
                    (0..6).collect()
                } else {
                    connected_offsets.iter().map(|(i, _)| *i).collect()
                };
                if data.kind == BlockKind::Wire && connected_offsets.len() == 1 {
                    let only = connected_offsets[0].0;
                    let opposite = only ^ 1;
                    if !faces.contains(&opposite) {
                        faces.push(opposite);
                    }
                }
                for face_index in faces {
                    spawn_factory_wire_arm(
                        parent,
                        assets,
                        face_index,
                        icon_render.map(|(_, layer)| layer),
                        is_preview,
                        powered_wire && data.kind == BlockKind::Wire,
                        panel_face_indices.contains(&face_index),
                    );
                }
            } else if data.kind == crate::game::blocks::BlockKind::Wire
                && connected_offsets.is_empty()
            {
                let mut child = parent.spawn((
                    Mesh3d(assets.wire_node_mesh()),
                    MeshMaterial3d(material.clone()),
                ));
                if let Some((_, icon_layer)) = icon_render {
                    child.insert((icon_layer.clone(), BlockIconRenderEntity));
                }
            }

            if data.kind == BlockKind::Wire {
                let panel_lit = material == assets.active_wire_material;
                for face in world
                    .wire_face_panels()
                    .iter()
                    .filter(|face| face.block == data.id)
                {
                    let panel_material = if panel_lit {
                        assets.light_panel_lit_material.clone()
                    } else {
                        assets.light_panel_material.clone()
                    };
                    let mut child = parent.spawn((
                        Mesh3d(assets.light_panel_mesh()),
                        MeshMaterial3d(panel_material),
                        light_panel_transform(face.normal),
                    ));
                    if let Some((_, icon_layer)) = icon_render {
                        child.insert((icon_layer.clone(), BlockIconRenderEntity));
                    }
                }
            }
        }

        if data.kind.is_material() {
            for (face, paint) in world
                .material_paints()
                .iter()
                .filter(|(face, _)| face.block == data.id)
            {
                // 局部法线贴在真实附着面；有向块的 yaw 由父实体承担
                let local_normal = face_mark_local_normal(data, face.normal);
                let mut child = parent.spawn((
                    Mesh3d(assets.face_mark_mesh(local_normal)),
                    MeshMaterial3d(assets.face_mark_material(*paint)),
                    face_mark_transform(local_normal, 0.0),
                ));
                if let Some((_, icon_layer)) = icon_render {
                    child.insert((icon_layer.clone(), BlockIconRenderEntity));
                }
            }
            let stamps = GoalSettings::ATTACHMENT_FACES.map(|normal| {
                world
                    .material_stamps()
                    .get(&MaterialFace::new(data.id, normal))
                    .copied()
            });
            spawn_goal_attachment_previews(
                parent,
                assets,
                stamps,
                [None; 4],
                icon_render.map(|(_, layer)| layer),
            );
        }

        if let Some(settings) = goal_settings {
            spawn_goal_attachment_previews(
                parent,
                assets,
                settings.stamps,
                settings.paints,
                icon_render.map(|(_, layer)| layer),
            );
        }

        if show_generator_preview {
            let show_material_preview = match data.kind {
                // 游玩/编辑显示配置材料；模拟激活时由 sync 隐藏 GeneratorConfigMaterialPreview
                BlockKind::Generator => true,
                // 游玩态验收器本体已是目标材料，不再挂小预览
                BlockKind::Goal => !use_goal_ghost,
                _ => false,
            };
            if show_material_preview {
                if data.kind == BlockKind::Generator {
                    let settings = world.generator_settings(pos);
                    spawn_selected_material_preview(
                        parent,
                        assets,
                        settings.material,
                        settings.facing,
                        [None; 4],
                        [None; 4],
                        icon_render,
                        true,
                    );
                } else {
                    let settings = world.goal_settings(pos);
                    spawn_selected_material_preview(
                        parent,
                        assets,
                        settings.material,
                        settings.facing,
                        settings.stamps,
                        settings.paints,
                        icon_render,
                        false,
                    );
                }
            }
        }
    });
    // 预览与已放置的传送带都跳过阴影投射，传送带仍接收周围物体的阴影。
    let conveyor = matches!(data.kind, BlockKind::Conveyor | BlockKind::ReverseConveyor);
    if is_preview || pending_generated_preview || (with_block_entity && conveyor) {
        entity.insert_recursive::<Children>(NotShadowCaster);
    } else if with_block_entity && !assets.scene_casts_shadows(data.kind) {
        entity.insert(NotShadowCaster);
    }
    entity.id()
}

/// 编辑与模拟都登记实体，通电材质及生成器小预览由当前显示阶段决定。
#[test]
fn world_phase_controls_wire_material_and_generator_preview() {
    use bevy::ecs::system::RunSystemOnce;
    let mut meshes = Assets::default();
    let assets = WorldRenderAssets::new(
        &mut meshes,
        &mut default(),
        &mut default(),
        &mut default(),
        &default(),
        &default(),
        &default(),
        &default(),
    );
    let mut ecs = World::new();
    ecs.insert_resource(meshes);
    ecs.insert_resource(assets);
    ecs.run_system_once(
        |mut commands: Commands,
         mut meshes: ResMut<Assets<Mesh>>,
         assets: Res<WorldRenderAssets>| {
            let mut world = WorldBlocks::default();
            let mut index = BlockEntityIndex::default();
            let powered = std::collections::HashSet::from([IVec3::X]);
            let sim = WorldRenderPhase::Simulating {
                timing: AnimationTiming::simulation(0.5),
                powered_wires: &powered,
            };
            let wire = BlockData::new(BlockKind::Wire, Facing::North);
            assert_eq!(
                sim.options(&assets, &mut index, IVec3::X, wire).material,
                assets.active_wire_material
            );
            assert_ne!(
                sim.options(&assets, &mut index, IVec3::ZERO, wire).material,
                assets.active_wire_material
            );
            for (phase, pos) in [(WorldRenderPhase::Editing, IVec3::ZERO), (sim, IVec3::X)] {
                world.insert(pos, BlockData::new(BlockKind::Generator, Facing::North));
                let data = world.system_blocks()[&pos];
                let entity = spawn_block_model(
                    &mut commands,
                    &mut meshes,
                    &assets,
                    &world,
                    pos,
                    data,
                    phase.options(&assets, &mut index, pos, data),
                );
                assert_eq!(index.get_system(pos), Some(entity));
            }
        },
    )
    .unwrap();
    let preview = ecs
        .query_filtered::<&ChildOf, With<GeneratorConfigMaterialPreview>>()
        .single(&ecs)
        .unwrap()
        .parent();
    assert_eq!(ecs.get::<BlockEntity>(preview).unwrap().pos, IVec3::ZERO);
}
