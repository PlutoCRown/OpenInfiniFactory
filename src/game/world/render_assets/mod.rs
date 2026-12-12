//! 世界渲染资源：网格、材质与工厂/场景外观

mod materials;
mod roller;

use std::collections::HashMap;

use bevy::prelude::*;

use super::procedural_textures;
use super::rendering::{
    BlockRefraction, GoalGhostMaterial, PortalMaterial, ShadowProxyMaterial,
    connected_texture::ConnectedTexture, world_texture::WorldTexture,
};

use crate::game::blocks::{
    BLOCK_SIZE, BlockKind, BlockPresent, BlockShape, ColorSpecExt, PaintMaterialId, all_blocks,
    fallback_material_id, fallback_scene_id, paint_catalog, stamp_def, stamp_id_by_string,
};

pub use materials::{FactoryPartHandles, FactoryVisual};
use materials::{Pack, emissive_surface, flat_surface};

/// 通用表面与自定义着色器使用不同的材质句柄类型。
type MaterialHandle = Handle<StandardMaterial>;

/// 漆面和滚筒图案按同一套漆料编号建立索引。
type PaintMaterials = HashMap<PaintMaterialId, MaterialHandle>;

/// 同一方块的模型、预览、纹理与遮挡规则共用一个注册项。
#[derive(Clone, Default)]
struct BlockVisual {
    base: MaterialHandle,
    preview: MaterialHandle,
    debris: Option<MaterialHandle>,
    shadowless: bool,
    occludes: bool,
    scene: Option<MaterialHandle>,
    mesh: Option<Handle<Mesh>>,
    uvs: Option<Box<[[f32; 2]; 24]>>,
    world: Option<WorldTexture>,
    projection: Option<crate::game::scene_blocks::WorldProjection>,
    connected: Option<ConnectedTexture>,
    factory: Option<Box<FactoryVisual>>,
    sign: Option<MaterialHandle>,
}

/// 世界渲染用的网格与材质句柄集合
#[derive(Resource, Clone)]
pub struct WorldRenderAssets {
    pub(crate) block: Handle<Mesh>,
    node: Handle<Mesh>,
    pub(crate) face_mark: Handle<Mesh>,
    /// 灯面板 mesh（factory_blocks/light_panel/model.glb，板心已烘焙）
    pub(crate) light_panel: Handle<Mesh>,
    pub(crate) weld_spark: Handle<Mesh>,
    /// 共用的碎片方片与贴图采样范围。
    pub(crate) debris_quads: [Handle<Mesh>; 16],
    /// 电弧沿长度分成端头、线身、端头，共用两道接缝。
    pub(crate) weld_strip: Handle<Mesh>,
    /// 焊接火花和告示正面图标共用的单位方片。
    pub(crate) weld_quad: Handle<Mesh>,
    pub(crate) laser_beam: Handle<Mesh>,
    wire_connectors: [Handle<Mesh>; 3],
    part_sign_board: Handle<Mesh>,
    part_sign_pole: Handle<Mesh>,
    visuals: HashMap<BlockKind, BlockVisual>,
    has_connected_materials: bool,
    /// 当前是否用游玩态验收器外观（由 BuilderMode 驱动）
    pub(crate) goal_play_visual: Option<bool>,
    /// 安装折射通道的场景共用一份材质。
    pub(crate) block_refraction: Option<Handle<BlockRefraction>>,
    /// 验收目标及附件按原材质共用水波预览。
    goal_ghosts: HashMap<AssetId<StandardMaterial>, Handle<GoalGhostMaterial>>,
    /// 传送门流动材质（模板；实体 spawn 后会 uniquify）
    portal_material: Handle<PortalMaterial>,
    face_mark_materials: PaintMaterials,
    /// 圆柱滚筒按所选图案换用的共享织物材质。
    pub(crate) roller_pattern_materials: PaintMaterials,
    /// 灯面板未通电材质
    pub(crate) light_panel_material: MaterialHandle,
    /// 灯面板通电发光材质
    pub(crate) light_panel_lit_material: MaterialHandle,
    /// 告示牌木材材质
    sign_wood_material: MaterialHandle,
    /// 告示牌木材预览材质
    sign_wood_preview_material: MaterialHandle,
    pub(crate) wire_connector_material: MaterialHandle,
    pub(crate) active_wire_material: MaterialHandle,
    /// 抬升器顶盘：模拟期微弱白自发光（通电关闭时切回 GLB 原材质）
    pub(crate) lifter_disk_lit_material: MaterialHandle,
    /// 焊接成功时扩散的暖色粒子材质。
    pub(crate) weld_burst_material: MaterialHandle,
    pub(crate) laser_beam_material: MaterialHandle,
    /// 阴影代理廉价材质（仅深度）
    pub(crate) shadow_proxy_material: Handle<ShadowProxyMaterial>,
    /// 钻头阴影代理圆锥（8 边，沿局部 +Y；spawn 时转到 -Z）
    pub(crate) shadow_proxy_drill_cone: Handle<Mesh>,
    pub(crate) active_factory_debug_material: MaterialHandle,
    pub(crate) inactive_factory_debug_material: MaterialHandle,
}

impl WorldRenderAssets {
    /// 从各注册表创建场景、工厂和预览所需的共享资产。
    pub(crate) fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        shadow_proxy_materials: &mut Assets<ShadowProxyMaterial>,
        images: &mut Assets<Image>,
        scene_registry: &crate::game::scene_blocks::SceneBlockRegistry,
        material_registry: &crate::game::material_blocks::MaterialBlockRegistry,
        stamp_registry: &crate::game::material_blocks::StampMaterialRegistry,
        paint_registry: &crate::game::material_blocks::PaintMaterialRegistry,
    ) -> Self {
        // 未识别的场景与材料共享同一张洋红黑棋盘及预览外观。
        let missing = materials::painted_cube(
            images.add(procedural_textures::missing_texture_image()),
            None,
        );
        let mut fallback = BlockVisual::default().cube(materials, missing, Color::WHITE);
        fallback.scene = Some(fallback.base.clone());
        let missing_scene = BlockKind::Scene(fallback_scene_id());
        let missing_material = BlockKind::Material(fallback_material_id());

        let kinds = all_blocks();
        let mut visuals = HashMap::with_capacity(kinds.len() + 2);
        let mut has_connected_materials = false;
        let mut surfaces = HashMap::new();
        for kind in kinds.into_iter().chain([missing_scene, missing_material]) {
            let pack = match kind {
                BlockKind::Scene(id) => scene_registry.get(id).map(|p| Pack {
                    model: p.model_path.as_deref(),
                    texture: p.texture_path.as_deref(),
                    world: p.world_texture.as_ref(),
                    connected: p.connected_texture.as_ref(),
                    projection: p.world_projection,
                    shared: p.material.as_ref(),
                    shadowless: !p.casts_shadow,
                    ..default()
                }),
                BlockKind::Material(id) => material_registry.get(id).map(|p| Pack {
                    model: p.model_path.as_deref(),
                    texture: p.texture_path.as_deref(),
                    normal: p.normal_path.as_deref(),
                    world: p.world_texture.as_ref(),
                    connected: p.connected_texture.as_ref(),
                    ..default()
                }),
                BlockKind::Stamp(id) => stamp_registry.get(id).map(|p| Pack {
                    model: p.model_path.as_deref(),
                    texture: p.texture_path.as_deref(),
                    ..default()
                }),
                _ => None,
            };
            let mut visual = if kind == missing_scene || kind == missing_material {
                fallback.clone()
            } else if let Some(pack) = pack {
                pack.load(kind, meshes, materials, images, &mut surfaces)
            } else {
                let texture = kind.block_texture().map(|image| images.add(image));
                let base = materials::block_material(kind, texture);
                BlockVisual::default().cube(materials, base, kind.material())
            };
            visual.factory =
                materials::factory_visual(kind, meshes, materials, images, &visuals).map(Box::new);
            visual.finish(kind, materials);
            has_connected_materials |= kind.is_material() && visual.connected.is_some();
            visuals.insert(kind, visual);
        }
        let face_mark_materials = paint_catalog()
            .iter()
            .map(|(id, def)| {
                let texture = paint_registry.get(id).and_then(|p| {
                    crate::game::scene_blocks::load_icon_png(&p.texture_path, images)
                });
                let (base_color, emissive) = if texture.is_some() {
                    (Color::WHITE, LinearRgba::new(0.08, 0.08, 0.08, 1.0))
                } else {
                    let base = stamp_id_by_string(&def.string_id)
                        .map_or(Color::srgb(0.95, 0.12, 0.10), |stamp| {
                            stamp_def(stamp).color.color()
                        });
                    (base, base.to_linear() * 0.35)
                };
                (
                    id,
                    materials.add(StandardMaterial {
                        emissive,
                        depth_bias: crate::game::world::rendering::depth_bias::PAINT,
                        ..flat_surface(base_color, texture)
                    }),
                )
            })
            .collect();
        let wood = procedural_textures::from_fn(procedural_textures::birch_wood_pixel);
        let sign_wood_source = StandardMaterial {
            base_color_texture: Some(images.add(wood)),
            perceptual_roughness: 0.90,
            reflectance: 0.12,
            ..default()
        };
        let sign_wood_material = materials.add(sign_wood_source.clone());
        let sign_wood_preview_material =
            materials.add(materials::preview_model_material(sign_wood_source));

        let roller_pattern_materials = roller::load_pattern_materials(
            visuals
                .get_mut(&BlockKind::Roller)
                .and_then(|v| v.factory.as_deref_mut()),
            &face_mark_materials,
            materials,
            meshes,
        );
        let light_panel = materials::load_light_panel_mesh(meshes, materials, images);

        // 调试覆盖层和激光都使用无光照的透明混合，仅颜色与自发光不同。
        let [
            active_factory_debug_material,
            inactive_factory_debug_material,
            laser_beam_material,
        ] = [
            (Color::srgba(0.12, 0.90, 0.22, 0.38), LinearRgba::BLACK),
            (Color::srgba(0.95, 0.12, 0.08, 0.38), LinearRgba::BLACK),
            (
                Color::srgba(1., 0.12, 0.26, 0.92),
                LinearRgba::new(0.275, 0.01, 0.05, 1.),
            ),
        ]
        .map(|(base_color, emissive)| {
            materials.add(StandardMaterial {
                base_color,
                emissive,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            })
        });
        let [wire_connector_material, active_wire_material] = [
            ([1.0, 0.88, 0.30], [0.10, 0.06, 0.01]),
            ([1.0, 0.08, 0.04], [0.17, 0.01, 0.005]),
        ]
        .map(|([r, g, b], [er, eg, eb])| {
            materials.add(StandardMaterial {
                base_color: Color::srgb(r, g, b),
                emissive: Color::srgb(er, eg, eb).into(),
                ..default()
            })
        });
        Self {
            block: {
                let mut mesh = Mesh::from(Cuboid::new(BLOCK_SIZE, BLOCK_SIZE, BLOCK_SIZE));
                // 无 GLB、靠 texture/normal.png 的立方体需要切线
                mesh.generate_tangents()
                    .expect("unit cube should generate tangents");
                meshes.add(mesh)
            },
            node: meshes.add(Cuboid::from_size(Vec3::splat(BLOCK_SIZE * 0.38))),
            // 漆：零厚度面片（+Y 法线），spawn 时按附着法线旋转
            face_mark: meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(0.49))),
            light_panel,
            debris_quads: crate::game::world::rendering::debris_quads(meshes),
            weld_spark: meshes.add(Cuboid::new(0.24, 0.24, 0.24)),
            weld_strip: meshes.add(Plane3d::default().mesh().subdivisions_x(2)),
            weld_quad: meshes.add(Rectangle::new(1.0, 1.0)),
            laser_beam: meshes.add(Cuboid::new(0.045, 0.045, 0.55)),
            wire_connectors: std::array::from_fn(|axis| {
                let mut size = Vec3::splat(0.304);
                size[axis] = 0.652;
                meshes.add(Cuboid::from_size(size))
            }),
            // 告示竖板：宽 1、高 0.6、薄在 Z（局部 +Z 贴宿主）
            part_sign_board: meshes.add(Cuboid::new(1.0, 0.6, 0.05)),
            part_sign_pole: meshes.add(Cuboid::new(0.1, 0.5, 0.1)),
            visuals,
            has_connected_materials,
            goal_play_visual: None,
            block_refraction: None,
            goal_ghosts: default(),
            portal_material: Handle::default(),
            face_mark_materials,
            roller_pattern_materials,
            // 未通电：黑；通电：白 + 轻度自发光（须 lit，Bloom 阈值约 5）；bias 用默认 0
            light_panel_material: materials.add(flat_surface(Color::BLACK, None)),
            light_panel_lit_material: materials.add(emissive_surface([6.0; 3], true)),
            sign_wood_material,
            sign_wood_preview_material,
            wire_connector_material,
            active_wire_material,
            // 抬升顶盘：弱白自发光（须 lit，强度低于电线通电条）
            lifter_disk_lit_material: materials.add(StandardMaterial {
                perceptual_roughness: 0.5,
                metallic: 0.08,
                ..emissive_surface([2.2; 3], false)
            }),
            weld_burst_material: materials.add(emissive_surface([11.0, 7.0, 0.3], true)),
            laser_beam_material,
            shadow_proxy_material: shadow_proxy_materials.add(ShadowProxyMaterial::default()),
            shadow_proxy_drill_cone: meshes.add(
                Cone {
                    radius: BLOCK_SIZE * 0.38,
                    height: BLOCK_SIZE,
                }
                .mesh()
                .resolution(8)
                .build(),
            ),
            active_factory_debug_material,
            inactive_factory_debug_material,
        }
    }

    /// 返回传送门独立材质所用的模板。
    pub(crate) fn portal_material_handle(&self) -> Handle<PortalMaterial> {
        self.portal_material.clone()
    }

    /// 返回传送门的单位立方体。
    pub(crate) fn portal_cube_mesh(&self) -> Handle<Mesh> {
        self.block.clone()
    }

    /// 告示正面 icon 网格（单位正方形）
    pub(crate) fn sign_icon_mesh(&self) -> Handle<Mesh> {
        self.weld_quad.clone()
    }

    /// 获取电线灯板的网格。
    pub(crate) fn light_panel_mesh(&self) -> Handle<Mesh> {
        self.light_panel.clone()
    }

    /// 返回告示牌的白桦木材质。
    pub(crate) fn sign_wood_material(&self) -> MaterialHandle {
        self.sign_wood_material.clone()
    }

    /// 返回告示牌预览材质。
    pub(crate) fn sign_wood_preview_material(&self) -> MaterialHandle {
        self.sign_wood_preview_material.clone()
    }

    /// 按原材质选择验收器本体、印花或漆面的扫光材质。
    pub(crate) fn goal_ghost_material(
        &self,
        source: &MaterialHandle,
    ) -> Option<Handle<GoalGhostMaterial>> {
        self.goal_ghosts.get(&source.id()).cloned()
    }

    /// 读取资源包场景材质，优先使用图集。
    pub(crate) fn scene_material(&self, kind: BlockKind) -> Option<MaterialHandle> {
        self.visuals.get(&kind)?.scene.clone()
    }

    /// 读取资源包的模型网格。
    pub(crate) fn scene_mesh(&self, kind: BlockKind) -> Option<Handle<Mesh>> {
        self.visuals.get(&kind)?.mesh.clone()
    }

    /// 读取场景立方体逐面的纹理坐标。
    pub(crate) fn scene_face_uvs(&self, kind: BlockKind) -> Option<&[[f32; 2]; 24]> {
        self.visuals.get(&kind)?.uvs.as_deref()
    }

    /// 读取场景模型的世界纹理投影。
    pub(crate) fn world_projection(
        &self,
        kind: BlockKind,
    ) -> Option<crate::game::scene_blocks::WorldProjection> {
        self.visuals[&kind].projection
    }

    /// 取得当前资源包使用的世界纹理周期。
    pub(crate) fn world_texture(&self, kind: BlockKind) -> Option<&WorldTexture> {
        self.visuals.get(&kind)?.world.as_ref()
    }

    /// 获取方块使用的连接图集。
    pub(crate) fn connected_texture(&self, kind: BlockKind) -> Option<&ConnectedTexture> {
        self.visuals.get(&kind)?.connected.as_ref()
    }

    /// 工厂 GLB 外观；无则走程序化零件
    pub(crate) fn factory_visual(&self, kind: BlockKind) -> Option<&FactoryVisual> {
        self.visuals.get(&kind)?.factory.as_deref()
    }

    /// 告示牌正面 icon 材质（未烘焙则无）
    pub(crate) fn sign_display_material(&self, kind: BlockKind) -> Option<MaterialHandle> {
        self.visuals.get(&kind)?.sign.clone()
    }

    /// 根据方块形状选择基础网格。
    pub(crate) fn block_mesh(&self, kind: BlockKind) -> Handle<Mesh> {
        match kind.shape() {
            BlockShape::Cube => self.block.clone(),
            BlockShape::Node => self.node.clone(),
        }
    }

    /// 获取方块的基础材质，不包含场景纹理图集。
    pub(crate) fn block_material(&self, kind: BlockKind) -> MaterialHandle {
        self.visuals[&kind].base.clone()
    }

    /// 碎片优先取双面裁切材质，其他种类沿用基础外观。
    pub(crate) fn break_debris_material(&self, kind: BlockKind) -> MaterialHandle {
        let visual = &self.visuals[&kind];
        visual.debris.as_ref().unwrap_or(&visual.base).clone()
    }

    /// 读取编辑和放置预览的半透明材质。
    pub(crate) fn block_preview_material(&self, kind: BlockKind) -> MaterialHandle {
        self.visuals[&kind].preview.clone()
    }

    /// 标记已与当前建造模式对齐，初始化前不主动刷新。
    pub(crate) fn set_goal_play_visual(&mut self, play: bool) {
        self.goal_play_visual = Some(play);
    }

    /// 填入游玩态验收器幽灵材质
    pub(crate) fn install_goal_ghost_materials(
        &mut self,
        standard_materials: &Assets<StandardMaterial>,
        ghost_materials: &mut Assets<GoalGhostMaterial>,
        images: &mut Assets<Image>,
    ) {
        use crate::game::world::rendering::goal_ghost::{
            goal_ghost_from_standard, white_pixel_image,
        };
        let white = images.add(white_pixel_image());
        let surfaces = self.visuals.iter().filter_map(|(&kind, visual)| {
            matches!(
                kind,
                BlockKind::Goal | BlockKind::Material(_) | BlockKind::Stamp(_)
            )
            .then_some(visual.scene.as_ref().unwrap_or(&visual.base))
        });
        for handle in surfaces.chain(self.face_mark_materials.values()) {
            if let Some(surface) = standard_materials.get(handle) {
                self.goal_ghosts.entry(handle.id()).or_insert_with(|| {
                    ghost_materials.add(goal_ghost_from_standard(surface, &white))
                });
            }
        }
    }

    /// 安装传送门流动材质
    pub(crate) fn install_portal_material(
        &mut self,
        portal_materials: &mut Assets<PortalMaterial>,
    ) {
        use crate::game::world::rendering::portal_material::default_portal_material;
        self.portal_material = portal_materials.add(default_portal_material());
    }

    /// 优先使用资源包模型，缺省时回退为基础网格。
    pub(crate) fn goal_ghost_mesh(&self, kind: BlockKind) -> Handle<Mesh> {
        self.scene_mesh(kind)
            .unwrap_or_else(|| self.block_mesh(kind))
    }

    /// 没有连接材料包时跳过动态纹理更新。
    pub(crate) fn has_connected_materials(&self) -> bool {
        self.has_connected_materials
    }

    /// 按资源包的投影设置分组场景网格。
    pub(crate) fn scene_casts_shadows(&self, kind: BlockKind) -> bool {
        self.visuals.get(&kind).is_none_or(|v| !v.shadowless)
    }

    /// 合并场景 mesh 时邻格是否按实心遮挡此面（玻璃/异形块为 false）
    pub(crate) fn scene_occludes_faces(&self, kind: BlockKind) -> bool {
        self.visuals.get(&kind).is_some_and(|v| v.occludes)
    }

    /// 按连接轴选择电线臂网格。
    pub(crate) fn wire_connector_mesh(&self, offset: IVec3) -> Handle<Mesh> {
        self.wire_connectors[offset.abs().max_position()].clone()
    }

    /// 获取按附着法线旋转的漆面网格。
    pub(crate) fn face_mark_mesh(&self, _normal: IVec3) -> Handle<Mesh> {
        self.face_mark.clone()
    }

    /// 按漆料查找附着面材质。
    pub(crate) fn face_mark_material(&self, paint: PaintMaterialId) -> MaterialHandle {
        self.face_mark_materials
            .get(&paint)
            .expect("every paint material has a face mark material")
            .clone()
    }

    /// 写入告示展示 icon 材质（由 setup_block_icons 填充）
    pub(crate) fn insert_sign_display_material(
        &mut self,
        kind: BlockKind,
        material: MaterialHandle,
    ) {
        if let Some(visual) = self.visuals.get_mut(&kind) {
            visual.sign = Some(material);
        }
    }

    /// 按告示牌部件选择网格。
    pub(crate) fn sign_mesh(&self, mesh: crate::game::blocks::SignMesh) -> Handle<Mesh> {
        match mesh {
            crate::game::blocks::SignMesh::Board => self.part_sign_board.clone(),
            crate::game::blocks::SignMesh::Pole => self.part_sign_pole.clone(),
        }
    }
}
