use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use oif_sim::world::direction::FACE_NORMALS;

use super::components::{
    BlockEntityLayer, BlockIconRenderEntity, BlockIconRenderRoot, EditPreview, FactoryDebugOverlay,
    GeneratorConfigMaterialPreview, PendingGeneratedPreview,
};
use super::connected_texture::{ConnectedMaterialTiles, goal_mesh};
use super::connectors::{
    face_mark_transform, light_panel_transform, local_connector_offset, weld_connects_to,
    weld_neighbor_connects_to, wire_connects_to,
};
use super::scene_mesh::scene_block_mesh;
use crate::game::blocks::BlockPresent;
use crate::game::blocks::sign::spawn_sign_visual;
use crate::game::blocks::teleport::visual::spawn_teleport_visual;
use crate::game::blocks::{
    BlockData, BlockKind, PaintMaterialId, RenderBehavior, StampMaterialId, spawn_factory_wire_arm,
    spawn_factory_wire_core, spawn_model_parts,
};
use crate::game::simulation::motion::PusherMotion;
use crate::game::simulation::structure_state::StructureState;
use crate::game::world::animation::{AnimatedBlock, AnimationTiming, BlockAnimation, block_pose};
use crate::game::world::direction::Facing;
use crate::game::world::grid::{GoalSettings, MaterialFace, WorldBlocks, grid_to_world};
use crate::game::world::render_assets::{FactoryVisual, WorldRenderAssets};
use crate::game::world::rendering::BlockEntityIndex;

/// 方块生成场景：决定索引、预览与图标等特殊行为
pub enum SpawnMode<'a> {
    /// 游玩/世界中的正式方块
    World {
        index: &'a mut BlockEntityIndex,
        reuse: Option<Entity>,
        show_generator_preview: bool,
    },
    /// 已经切掉的材料只参与动画，不登记到世界占格索引。
    Cut { reuse: Option<Entity> },
    /// 模拟待落地的半透明生成预览
    PendingGen { ready_turn: u64 },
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
    pub pusher_animation: Option<PusherMotion>,
    pub timing: AnimationTiming,
    pub mode: SpawnMode<'a>,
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
        assets.inactive_factory_debug_material.clone()
    } else {
        assets.active_factory_debug_material.clone()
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

/// 小预览与印花共用模型回退和资源包材质选择。
pub(crate) fn preview_mesh(assets: &WorldRenderAssets, kind: BlockKind) -> impl Bundle {
    (
        Mesh3d(assets.goal_ghost_mesh(kind)),
        MeshMaterial3d(
            assets
                .scene_material(kind)
                .unwrap_or_else(|| assets.block_material(kind)),
        ),
    )
}

/// 生成器和验收器在编辑时共用同一套材料缩略模型。
fn spawn_selected_material_preview(
    meshes: &mut Assets<Mesh>,
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    pos: IVec3,
    kind: BlockKind,
) {
    let (material, facing, goal) = match kind {
        BlockKind::Generator => {
            let settings = world.generator_settings(pos);
            (settings.material, settings.facing, None)
        }
        BlockKind::Goal => {
            let settings = world.goal_settings(pos);
            (settings.material, settings.facing, Some(settings))
        }
        _ => return,
    };
    let Some(material) = material else { return };
    let kind = BlockKind::Material(material);
    let mut pose = Transform::from_scale(Vec3::splat(0.76));
    if kind.is_directional() {
        pose.rotation = Quat::from_rotation_y(facing.yaw());
    }
    let mut child = parent.spawn((preview_mesh(assets, kind), pose));
    if let Some(goal) = goal {
        if assets.connected_texture(kind).is_some() {
            child.insert(Mesh3d(goal_mesh(meshes, assets, world, pos, kind, facing)));
        }
        child.with_children(|p| {
            spawn_goal_attachment_previews(
                p,
                assets,
                goal.stamps,
                goal.paints,
                AttachmentView::Solid,
            )
        });
    } else {
        child.insert(GeneratorConfigMaterialPreview);
    }
}

/// 用相同的局部面朝向和材质生成材料漆面。
fn paint_face(assets: &WorldRenderAssets, normal: IVec3, paint: PaintMaterialId) -> impl Bundle {
    (
        Mesh3d(assets.face_mark_mesh(normal)),
        MeshMaterial3d(assets.face_mark_material(paint)),
        face_mark_transform(normal, 0.0),
    )
}

/// 只有游玩态的验收附件跟随本体的透明水波。
pub(crate) enum AttachmentView<'a> {
    Solid,
    Panel(&'a RenderLayers),
    Ghost,
}

/// 在材料、离屏验收预览和验收幽灵的四个侧面挂载附件。
pub(crate) fn spawn_goal_attachment_previews(
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    stamps: [Option<StampMaterialId>; 4],
    paints: [Option<PaintMaterialId>; 4],
    view: AttachmentView<'_>,
) {
    let mut attach = |mesh: Handle<Mesh>, material: Handle<StandardMaterial>, pose: Transform| {
        if matches!(view, AttachmentView::Ghost)
            && let Some(surface) = assets.goal_ghost_material(&material)
        {
            parent.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(surface),
                MeshTag::new(super::goal_ghost::GOAL_IDLE_TAG),
                pose,
            ));
            return;
        }
        let mut child = parent.spawn((Mesh3d(mesh), MeshMaterial3d(material), pose));
        if let AttachmentView::Panel(layer) = view {
            child.insert((layer.clone(), BlockIconRenderEntity));
        }
    };
    for (index, face) in GoalSettings::ATTACHMENT_FACES.into_iter().enumerate() {
        if let Some(paint) = paints[index] {
            attach(
                assets.face_mark_mesh(face),
                assets.face_mark_material(paint),
                face_mark_transform(face, 0.0),
            );
        }
        if let Some(stamp) = stamps[index] {
            let kind = BlockKind::Stamp(stamp);
            let facing = [Facing::North, Facing::East, Facing::South, Facing::West][index];
            let pose = Transform::from_translation(face.as_vec3())
                .with_rotation(Quat::from_rotation_y(facing.yaw()));
            attach(
                assets.goal_ghost_mesh(kind),
                assets
                    .scene_material(kind)
                    .unwrap_or_else(|| assets.block_material(kind)),
                pose,
            );
        }
    }
}

/// 模型挂载与邻域刷新用相同的连接器判定，避免复用时漏掉焊缝或电线。
pub(super) fn connectors(data: BlockData) -> Option<RenderBehavior> {
    let behavior = data.kind.render_behavior(data.facing);
    (behavior.weld_connector.is_some() || behavior.wire_connector.is_some()).then_some(behavior)
}

/// 从相邻面推导连接器，按局部面掩码一次装配电线臂、焊缝和灯板。
fn spawn_connectors(
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    world: &WorldBlocks,
    pos: IVec3,
    data: BlockData,
    material: &Handle<StandardMaterial>,
    preview: bool,
) {
    let Some(behavior) = connectors(data) else {
        return;
    };
    let wire = data.kind == BlockKind::Wire;
    let factory = (wire || data.kind == BlockKind::SuctionCup)
        && matches!(
            assets.factory_visual(BlockKind::Wire),
            Some(FactoryVisual::Wire { .. })
        );
    let powered = wire && material == &assets.active_wire_material;
    let mut arms = 0u8;
    let mut panels = 0u8;
    let offsets = FACE_NORMALS;
    let has_panel = |b: BlockData, normal| {
        b.kind == BlockKind::Wire
            && world
                .wire_face_panels()
                .contains(&MaterialFace::new(b.id, normal))
    };
    for offset in offsets {
        let local = local_connector_offset(data, offset);
        if weld_connects_to(behavior, offset)
            && weld_neighbor_connects_to(world, pos + offset, -offset)
        {
            parent.spawn(super::weld_arc::segment(assets.weld_strip.clone(), local));
        }
        if !wire_connects_to(behavior, offset) {
            continue;
        }
        let panel = has_panel(data, offset);
        if !panel
            && !super::block_data_at(world, pos + offset).is_some_and(|b| {
                !has_panel(b, -offset)
                    && wire_connects_to(b.kind.render_behavior(b.facing), -offset)
            })
        {
            continue;
        }
        let face = offsets
            .iter()
            .position(|&axis| axis == local)
            .expect("局部连接方向应为六向单位向量");
        arms |= 1 << face;
        if panel {
            panels |= 1 << face;
        }
    }
    if factory {
        spawn_factory_wire_core(parent, assets, preview);
    }
    // 孤立电线默认展开六臂，单侧接通时补齐对面，缺少模型时也遵循同一规则。
    if wire && arms == 0 {
        arms = 0b11_1111;
    } else if wire && arms.count_ones() == 1 {
        arms |= 1 << (arms.trailing_zeros() ^ 1);
    }
    // 灯板和短臂取自同一个局部面，模型与回退电线共用灯板挂载。
    for (face, normal) in offsets.into_iter().enumerate() {
        if arms & (1 << face) == 0 {
            continue;
        }
        let panel = panels & (1 << face) != 0;
        if factory {
            spawn_factory_wire_arm(parent, assets, face, preview, powered, panel);
        } else {
            let scale = if panel { 0.8 } else { 1.0 };
            let axis = normal.as_vec3();
            parent.spawn((
                Mesh3d(assets.wire_connector_mesh(normal)),
                MeshMaterial3d(if wire {
                    material.clone()
                } else {
                    assets.wire_connector_material.clone()
                }),
                Transform::from_translation(axis * (0.174 * scale))
                    .with_scale(Vec3::ONE - axis.abs() * (1.0 - scale)),
            ));
        }
        if panel {
            let surface = if powered {
                &assets.light_panel_lit_material
            } else {
                &assets.light_panel_material
            };
            parent.spawn((
                Mesh3d(assets.light_panel_mesh()),
                MeshMaterial3d(surface.clone()),
                light_panel_transform(normal),
            ));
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
    spawn_block_model(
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
            mode: SpawnMode::PendingGen { ready_turn },
        },
    );
}

/// 新建和移动共用根实体姿态与索引绑定，复用时保留已经挂好的网格和子部件。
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
        mut mode,
    } = opts;
    let pending_generated_preview = matches!(mode, SpawnMode::PendingGen { .. });
    let is_preview = matches!(mode, SpawnMode::Preview);
    let icon_layer = match &mode {
        SpawnMode::Icon { layer, .. } => Some(*layer),
        _ => None,
    };
    // 烘焙按已放置的独立方块处理，只有坐标和相机图层不同。
    let placed = matches!(
        mode,
        SpawnMode::World { .. } | SpawnMode::Icon { .. } | SpawnMode::Cut { .. }
    );
    let connected = assets.connected_texture(data.kind);
    let world_texture = assets.world_texture(data.kind);
    let is_material = data.kind.is_material();
    let oriented_material = is_material && (connected.is_some() || world_texture.is_some());
    // 游玩态验收器的外观和朝向都由目标材料决定。
    let goal_settings =
        (data.kind == BlockKind::Goal && assets.goal_play_visual == Some(true) && !is_preview)
            .then(|| world.goal_settings(pos));
    let ghost = goal_settings.and_then(|s| {
        s.material
            .map(|id| BlockData::new(BlockKind::Material(id), s.facing))
    });
    let model_pose = |pos, facing| {
        let mut pose = block_pose(data, pos, facing, oriented_material);
        if let Some(target) = ghost {
            pose.rotation = block_pose(target, pos, target.facing, false).rotation;
        }
        if let SpawnMode::Icon { origin_offset, .. } = &mode {
            pose.translation += *origin_offset;
        }
        pose
    };
    let animated = animation.map(|motion| AnimatedBlock::new(motion, timing, model_pose));
    let transform = animated
        .as_ref()
        .map(AnimatedBlock::transform)
        .unwrap_or_else(|| model_pose(pos, data.facing));

    // 复用只排一条根实体更新命令，不重置可见性和子节点。
    let layer = BlockEntityLayer::from_kind(data.kind);
    if let SpawnMode::Cut { reuse: Some(old) } = &mode
        && let Some(animated) = animated
    {
        commands.entity(*old).try_insert((
            transform,
            animated,
            crate::game::world::animation::CutMaterial,
        ));
        return *old;
    }
    if let SpawnMode::World {
        index,
        reuse: Some(old),
        ..
    } = &mut mode
        && let Some(motion) = animation
        && let Some(animated) = animated
    {
        let block = index.bind(pos, motion.block_id, layer, *old);
        commands
            .entity(*old)
            .try_insert((block, transform, animated));
        return *old;
    }

    let mut entity = commands.spawn((transform, Visibility::default()));
    let show_generator_preview = match mode {
        SpawnMode::World {
            index,
            show_generator_preview,
            ..
        } => {
            entity.insert(index.bind(pos, data.id, layer, entity.id()));
            show_generator_preview
        }
        SpawnMode::Cut { .. } => {
            entity.insert((
                super::BlockEntity {
                    pos,
                    id: data.id,
                    layer,
                },
                crate::game::world::animation::CutMaterial,
            ));
            false
        }
        SpawnMode::PendingGen { ready_turn } => {
            entity.insert(PendingGeneratedPreview {
                pos,
                block: data,
                ready_turn,
            });
            false
        }
        SpawnMode::Preview => {
            entity.insert(EditPreview);
            true
        }
        SpawnMode::Icon { .. } => true,
    };
    if let Some(animated) = animated.filter(|_| !pending_generated_preview) {
        entity.insert(animated);
    }

    let connected_material = connected.filter(|_| placed && is_material);
    let tiles = connected_material.map(|texture| texture.isolated);

    let (sample_pos, sample_facing) =
        animation.map_or((pos, data.facing), |a| (a.from_pos, a.from_facing));
    let sample_facing = if data.kind.is_directional() || is_material {
        sample_facing
    } else {
        Facing::North
    };

    let has_factory_visual = assets.factory_visual(data.kind).is_some();
    // 根实体：验收器幽灵 / 零件壳 / 平台 / 场景或默认立方体
    let children_only = has_factory_visual
        || matches!(
            data.kind,
            BlockKind::Wire
                | BlockKind::Teleport
                | BlockKind::Sign
                | BlockKind::WeldPoint
                | BlockKind::PusherHead
                | BlockKind::DrillHead
        );
    let goal_kind = ghost.map_or(data.kind, |target| target.kind);
    if goal_settings.is_some()
        && let Some(surface) = assets.goal_ghost_material(
            &assets
                .scene_material(goal_kind)
                .unwrap_or_else(|| assets.block_material(goal_kind)),
        )
    {
        entity.insert((
            Mesh3d(goal_mesh(
                meshes,
                assets,
                world,
                pos,
                goal_kind,
                ghost.map_or(Facing::North, |target| target.facing),
            )),
            MeshMaterial3d(surface),
            MeshTag::new(super::goal_ghost::GOAL_IDLE_TAG),
        ));
    } else if !children_only || ghost.is_some() {
        let scene_material = assets.scene_material(data.kind);
        let mesh = if scene_material.is_none() {
            assets.block_mesh(data.kind)
        } else if let Some(texture) = world_texture {
            meshes.add(texture.mesh(sample_pos, sample_facing, world, assets))
        } else if let Some(texture) = connected_material {
            texture.mesh.clone()
        } else if let Some(projection) = assets.world_projection(data.kind)
            && let Some(mesh) = meshes.get(&assets.goal_ghost_mesh(data.kind))
            && let Some(bevy::mesh::VertexAttributeValues::Float32x3(vertices)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        {
            // 预览与图标使用实际格心，排除烘焙时分隔相机的额外平移。
            let center = grid_to_world(sample_pos);
            let uvs: Vec<_> = vertices
                .iter()
                .map(|&p| projection.uv(center + transform.rotation * Vec3::from(p)))
                .collect();
            meshes.add(
                mesh.clone()
                    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs),
            )
        } else if let Some(uvs) = assets.scene_face_uvs(data.kind) {
            meshes.add(scene_block_mesh(pos, world, assets, uvs))
        } else {
            assets.goal_ghost_mesh(data.kind)
        };
        let surface = scene_material
            .filter(|_| !is_preview)
            .unwrap_or_else(|| material.clone());
        entity.insert((Mesh3d(mesh), MeshMaterial3d(surface)));
    }

    // 连纹材料的网格由图集刷新系统管理；放置预览使用独立的静态模板。
    if !children_only
        && connected_material.is_none()
        && (is_preview || is_material || data.kind.is_transparent())
    {
        entity.insert(super::JoiningBlock {
            kind: data.kind,
            preview: is_preview || pending_generated_preview,
        });
    }

    if world_texture.is_some() && placed && is_material {
        entity.insert(super::world_texture::WorldTexturePose(
            sample_pos,
            sample_facing,
        ));
    }
    if let Some(tiles) = tiles {
        entity.insert(ConnectedMaterialTiles(tiles));
    }

    // 零件直接使用方块的局部坐标，去掉每格额外的空根节点。
    entity.with_children(|parent| {
        if has_factory_visual {
            spawn_model_parts(
                parent,
                assets,
                data.kind,
                data.id,
                pusher_animation,
                timing.duration,
                is_preview,
            );
        }
        match data.kind {
            BlockKind::Sign => spawn_sign_visual(parent, assets, world, pos, data, is_preview),
            BlockKind::Teleport => spawn_teleport_visual(parent, assets, pos, is_preview),
            _ => {}
        }
        spawn_connectors(parent, assets, world, pos, data, &material, is_preview);
        if is_material {
            // 按方块身份直接探测六个面，避免每个材料都扫描整张漆面表。
            let face = |normal| MaterialFace::new(data.id, normal);
            let paints = world.material_paints();
            if !paints.is_empty() {
                for normal in FACE_NORMALS {
                    if let Some(&paint) = paints.get(&face(normal)) {
                        parent.spawn(paint_face(
                            assets,
                            local_connector_offset(data, normal),
                            paint,
                        ));
                    }
                }
            }
            let stamps = world.material_stamps();
            if !stamps.is_empty() {
                let sides =
                    GoalSettings::ATTACHMENT_FACES.map(|normal| stamps.get(&face(normal)).copied());
                spawn_goal_attachment_previews(
                    parent,
                    assets,
                    sides,
                    [None; 4],
                    AttachmentView::Solid,
                );
            }
        }
        if let Some(settings) = goal_settings {
            spawn_goal_attachment_previews(
                parent,
                assets,
                settings.stamps,
                settings.paints,
                AttachmentView::Ghost,
            );
        }
        // 生成器和验收器在游玩和模拟时均折射，安卓编辑态仍使用不透明外壳。
        let refracts = match data.kind {
            BlockKind::Teleport => true,
            BlockKind::Generator | BlockKind::Goal => {
                assets.goal_play_visual == Some(true) || !cfg!(target_os = "android")
            }
            _ => false,
        };
        if placed
            && refracts
            && let Some(surface) = &assets.block_refraction
        {
            // 折射轮廓与目标材料一致，避免斜面之外的空白区域扭曲背景。
            let mesh = if goal_settings.is_some() {
                assets.goal_ghost_mesh(goal_kind)
            } else {
                assets.block_mesh(data.kind)
            };
            let mut shell = parent.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(surface.clone()),
                super::JoiningBlock {
                    kind: data.kind,
                    preview: false,
                },
            ));
            if goal_settings.is_some() {
                shell.insert(MeshTag::new(super::goal_ghost::GOAL_IDLE_TAG));
            }
        }
        if show_generator_preview && ghost.is_none() && placed {
            spawn_selected_material_preview(meshes, parent, assets, world, pos, data.kind);
        }
    });
    if let Some(layer) = icon_layer {
        entity
            .insert(BlockIconRenderRoot)
            .insert_recursive::<Children>((layer.clone(), BlockIconRenderEntity));
    }
    // 预览与已放置的传送带都跳过阴影投射，传送带仍接收周围物体的阴影。
    let conveyor = matches!(data.kind, BlockKind::Conveyor | BlockKind::ReverseConveyor);
    if is_preview || pending_generated_preview || (placed && conveyor) {
        entity.insert_recursive::<Children>(NotShadowCaster);
    } else if placed && !assets.scene_casts_shadows(data.kind) {
        entity.insert(NotShadowCaster);
    }
    entity.id()
}
