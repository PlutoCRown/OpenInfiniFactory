//! 方块、资源包与工厂模型共用的材质构造和外观装配。

use super::{BlockVisual, ConnectedTexture, MaterialHandle};
use crate::game::connected_texture::ConnectedTexturePack;
use crate::game::scene_blocks::{
    self, FactoryGltfPart, load_factory_glb, variant_atlas::read_variant_textures,
};
use crate::game::world::rendering::{
    baked_block_icon_relpath, light_panel_icon_path, world_texture::WorldTextureConfig,
};
use std::collections::HashMap;
use std::path::Path;

use bevy::prelude::*;

#[cfg(not(target_os = "android"))]
use crate::game::blocks::PersistentLayer;
use crate::game::blocks::{BlockKind, BlockPresent};
#[cfg(not(target_os = "android"))]
use crate::game::world::rendering::depth_bias;

/// 纯色与纹理共用方块外观，透明系统壳按平台选择深度策略。
pub(super) fn block_material(kind: BlockKind, texture: Option<Handle<Image>>) -> StandardMaterial {
    let mut material = match texture {
        Some(texture) => painted_cube(texture, None),
        None => StandardMaterial {
            perceptual_roughness: 0.88,
            reflectance: 0.18,
            ..default()
        },
    };
    material.base_color = kind.material();
    if material.base_color_texture.is_none() && kind.is_transparent() {
        material.unlit = kind.is_generated_marker();
        #[cfg(target_os = "android")]
        {
            // 部分 Android GPU 对带深度偏置的透明壳不稳定。
            material.base_color = kind.material().with_alpha(1.0);
        }
        #[cfg(not(target_os = "android"))]
        {
            material.alpha_mode = AlphaMode::Blend;
        }
    }
    #[cfg(not(target_os = "android"))]
    if kind.is_system_block() && kind.persistent_layer() == Some(PersistentLayer::Puzzle) {
        material.depth_bias = depth_bias::SYSTEM_SHELL;
    }
    material
}

/// 放置预览统一使用 46% 不透明度，贴图自身的透明度继续生效。
fn translucent_preview(mut material: StandardMaterial) -> StandardMaterial {
    material.base_color = material.base_color.with_alpha(0.46);
    material.alpha_mode = AlphaMode::Blend;
    material
}

/// 资源包立方体和未知方块共用白底纹理及默认的非金属表面。
pub(super) fn painted_cube(
    texture: Handle<Image>,
    normal: Option<Handle<Image>>,
) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(texture),
        normal_map_texture: normal,
        perceptual_roughness: 0.94,
        reflectance: 0.10,
        ..default()
    }
}

/// 为工厂零件、材料和印花生成保留原透明模式的预览材质。
pub(super) fn preview_model_material(material: StandardMaterial) -> StandardMaterial {
    let c = material.base_color.to_srgba();
    // 源材质已是透明/镂空时必须保留 alpha_mode，否则贴图透明区会按 RGB（常为黑）实心画出
    let alpha = if matches!(material.alpha_mode, AlphaMode::Blend) {
        c.alpha * 0.46
    } else {
        1.0
    };
    StandardMaterial {
        base_color: Color::srgba(
            c.red * 0.55 + 0.28,
            c.green * 0.55 + 0.30,
            c.blue * 0.55 + 0.34,
            alpha,
        ),
        emissive: material.emissive * 0.25,
        metallic: material.metallic * 0.35,
        perceptual_roughness: material.perceptual_roughness.max(0.75),
        ..material
    }
}

/// 漆面和熄灭的灯板共用不受光照影响的双面底材。
pub(super) fn flat_surface(base_color: Color, texture: Option<Handle<Image>>) -> StandardMaterial {
    StandardMaterial {
        base_color,
        base_color_texture: texture,
        unlit: true,
        cull_mode: None,
        ..default()
    }
}

/// 共享不透明自发光表面配置，按光强和双面设置区分用途。
pub(super) fn emissive_surface([r, g, b]: [f32; 3], two_sided: bool) -> StandardMaterial {
    StandardMaterial {
        emissive: LinearRgba::new(r, g, b, 1.0),
        perceptual_roughness: 1.0,
        cull_mode: (!two_sided).then_some(bevy::render::render_resource::Face::Back),
        ..default()
    }
}

/// 三类方块资源包共有的模型、贴图及可选表面配置。
#[derive(Default)]
pub(super) struct Pack<'a> {
    pub model: Option<&'a Path>,
    pub texture: Option<&'a Path>,
    pub normal: Option<&'a Path>,
    pub world: Option<&'a WorldTextureConfig>,
    pub projection: Option<scene_blocks::WorldProjection>,
    pub shared: Option<&'a scene_blocks::SceneMaterial>,
    pub connected: Option<&'a ConnectedTexturePack>,
    pub shadowless: bool,
}

impl BlockVisual {
    /// 立方体预览采用最终图集与法线，忽略源材质的金属度和系统壳深度偏置。
    pub(super) fn cube(
        mut self,
        materials: &mut Assets<StandardMaterial>,
        base: StandardMaterial,
        color: Color,
    ) -> Self {
        let surface = self
            .scene
            .as_ref()
            .and_then(|handle| materials.get(handle))
            .unwrap_or(&base);
        let preview = translucent_preview(StandardMaterial {
            base_color: color,
            base_color_texture: surface.base_color_texture.clone(),
            normal_map_texture: surface.normal_map_texture.clone(),
            perceptual_roughness: 0.94,
            reflectance: 0.08,
            ..default()
        });
        self.base = materials.add(base);
        self.preview = materials.add(preview);
        self
    }

    /// 入表时一次确定碎片材质和遮挡规则，玻璃、异形和无投影场景块不遮挡邻格。
    pub(super) fn finish(&mut self, kind: BlockKind, materials: &mut Assets<StandardMaterial>) {
        if kind.is_material() {
            let source = materials
                .get(&self.base)
                .expect("registered block material");
            let texture = source.base_color_texture.clone();
            let color = if texture.is_some() {
                Color::WHITE
            } else {
                source.base_color
            };
            // 碎片沿用方块贴图和哑光表面，接收场景光照并保留透明裁切。
            self.debris = Some(materials.add(StandardMaterial {
                base_color: color,
                base_color_texture: texture,
                alpha_mode: AlphaMode::Mask(0.2),
                perceptual_roughness: 0.94,
                reflectance: 0.10,
                cull_mode: None,
                double_sided: true,
                ..default()
            }));
        }
        self.occludes = kind.is_scene()
            && !self.shadowless
            && (self.connected.is_some()
                || (kind.has_collision() && (self.uvs.is_some() || self.mesh.is_none())))
            && self.scene.as_ref().is_some_and(|handle| {
                materials
                    .get(handle)
                    .is_none_or(|m| m.alpha_mode == AlphaMode::Opaque)
            });
    }
}

impl Pack<'_> {
    /// 模型优先，读取失败时先尝试贴图，最后使用目录中的纯色。
    pub(super) fn load(
        self,
        kind: BlockKind,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
        surfaces: &mut HashMap<std::path::PathBuf, (MaterialHandle, MaterialHandle)>,
    ) -> BlockVisual {
        if let Some(shared) = self.shared {
            // 缓存只活在本次加载中，切换关卡后同名材质可安全重新解析。
            let (base, preview) = surfaces.entry(shared.texture.clone()).or_insert_with(|| {
                let texture = scene_blocks::load_block_texture_png(&shared.texture, images);
                if texture.is_none() {
                    error!("cannot load shared texture {}", shared.texture.display());
                }
                let surface = StandardMaterial {
                    base_color_texture: texture,
                    perceptual_roughness: shared.roughness,
                    reflectance: shared.reflectance,
                    ..default()
                };
                (
                    materials.add(surface.clone()),
                    materials.add(translucent_preview(surface)),
                )
            });
            let mesh = self
                .model
                .and_then(|path| {
                    scene_blocks::load_scene_geometry(path)
                        .inspect_err(|err| error!("scene geometry: {err}"))
                        .ok()
                })
                .map(|mesh| meshes.add(mesh));
            // 无模型的标准立方体沿用区块剔面和顶点遮蔽，世界投影会覆盖默认 UV。
            let uvs = mesh.is_none().then(|| {
                Box::new(std::array::from_fn(|i| {
                    [[0., 1.], [1., 1.], [1., 0.], [0., 0.]][i % 4]
                }))
            });
            return BlockVisual {
                scene: Some(base.clone()),
                base: base.clone(),
                preview: preview.clone(),
                mesh,
                uvs,
                projection: shared.projection,
                shadowless: self.shadowless,
                ..default()
            };
        }
        if let Some(path) = self.model {
            if let Some(pack) = self.connected {
                warn!(
                    "connected textures require a standard cube: {}",
                    pack.atlas.display()
                );
            }
            match scene_blocks::load_scene_glb(path, meshes, materials, images) {
                Ok(model) => {
                    let source = materials
                        .get(&model.material)
                        .expect("loaded GLB material")
                        .clone();
                    let preview = if kind.is_scene() {
                        translucent_preview(source)
                    } else {
                        preview_model_material(source)
                    };
                    return BlockVisual {
                        scene: Some(model.material.clone()),
                        base: model.material,
                        preview: materials.add(preview),
                        mesh: Some(model.mesh),
                        projection: self.projection,
                        // 印花薄板也可能有 24 个顶点，但不能套用整格 AO。
                        uvs: model
                            .face_uvs
                            .filter(|_| !matches!(kind, BlockKind::Stamp(_)))
                            .map(Box::new),
                        shadowless: self.shadowless,
                        ..default()
                    };
                }
                Err(err) => error!(
                    "configured pack glb load failed ({}): {err}",
                    kind.name_key()
                ),
            }
        }
        let mut load = |path: &Path, normal: bool| {
            let image = if normal {
                scene_blocks::load_block_normal_png(path, images)
            } else {
                scene_blocks::load_block_texture_png(path, images)
            };
            if image.is_none() {
                error!("configured pack PNG load failed: {}", path.display());
            }
            image
        };
        let mut base = if let Some(texture) = self.texture.and_then(|p| load(p, false)) {
            let normal = self.normal.and_then(|p| load(p, true));
            let mut cube = painted_cube(texture, normal);
            if kind.is_transparent() {
                cube.alpha_mode = AlphaMode::Blend;
            }
            cube
        } else {
            StandardMaterial {
                base_color: kind.material(),
                perceptual_roughness: 0.96,
                reflectance: 0.08,
                ..default()
            }
        };
        let mut visual = BlockVisual {
            shadowless: self.shadowless,
            ..default()
        };
        if let (Some(config), Some(path)) = (self.world, self.texture) {
            if let Some(roughness) = config.roughness {
                base.perceptual_roughness = roughness;
                base.reflectance = 0.5;
            }
            if let Some(reflectance) = config.reflectance {
                base.reflectance = reflectance;
            }
            let mut layout = config.layout();
            if !config.variants.is_empty() {
                let dir = path.parent().expect("block texture belongs to a pack");
                match read_variant_textures(dir, &config.variants, layout.grid, self.normal) {
                    Ok((color, normal)) => {
                        visual.scene = Some(materials.add(StandardMaterial {
                            base_color_texture: Some(images.add(color)),
                            normal_map_texture: normal.map(|image| images.add(image)),
                            ..base.clone()
                        }));
                        if kind.is_material() {
                            visual.mesh = Some(meshes.add(layout.preview_mesh()));
                        }
                    }
                    Err(err) => {
                        warn!("{}: {err}; using base world texture", path.display());
                        layout.use_base_texture();
                    }
                }
            }
            visual.world = Some(layout);
        }
        if let Some(pack) = self.connected.filter(|_| self.model.is_none()) {
            match scene_blocks::read_connected_texture_atlas(&pack.atlas) {
                Ok(image) => {
                    let texture =
                        ConnectedTexture::new(meshes, image.width(), pack.top, pack.bottom);
                    visual.mesh = Some(texture.mesh.clone());
                    visual.connected = Some(texture);
                    visual.scene = Some(materials.add(StandardMaterial {
                        base_color_texture: Some(images.add(image)),
                        perceptual_roughness: 0.58,
                        metallic: 0.24,
                        ..default()
                    }));
                }
                Err(err) => warn!("{err}"),
            }
        }
        let mut visual = visual.cube(materials, base, kind.material());
        visual.scene.get_or_insert_with(|| visual.base.clone());
        visual
    }
}

/// 工厂 GLB 单个可渲染零件（含编辑预览材质）
#[derive(Clone)]
pub struct FactoryPartHandles {
    pub mesh: Handle<Mesh>,
    pub material: MaterialHandle,
    pub preview_material: MaterialHandle,
    /// 来自 glTF 节点名，如 Part_Belt / Head
    pub group: Option<String>,
}

/// 工厂块从 assets/factory_blocks 加载的外观
#[derive(Clone)]
pub enum FactoryVisual {
    /// 静态整块零件
    Static {
        parts: Vec<FactoryPartHandles>,
        /// 相对方块朝向的额外旋转（DownWelder 俯仰、反向传送带翻底等）
        local_rotation: Quat,
    },
    /// 钻头：Body 静、Head 模拟时绕前进轴转
    Drill {
        body: Vec<FactoryPartHandles>,
        head: Vec<FactoryPartHandles>,
    },
    /// 活塞 / 拦截器：Body 静、Stage 半行程、Head 全行程
    Pusher {
        body: Vec<FactoryPartHandles>,
        stage: Vec<FactoryPartHandles>,
        head: Vec<FactoryPartHandles>,
    },
    /// 电线：core 恒定显示；faces/power 按连通面显隐（索引对齐 FACE_NORMALS）
    Wire {
        core: Vec<FactoryPartHandles>,
        faces: [Vec<FactoryPartHandles>; 6],
        power: [Vec<FactoryPartHandles>; 6],
    },
}

/// 灯面板与方块模型沿用烘焙资源的目录，模型缺失时保留几何回退。
pub(super) fn load_light_panel_mesh(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> Handle<Mesh> {
    let path = light_panel_icon_path().with_file_name("model.glb");
    load_factory_glb(&path, meshes, materials, images)
        .inspect_err(|err| warn!("factory glb load failed (light_panel): {err}"))
        .ok()
        .and_then(|mut parts| parts.pop())
        .map_or_else(|| meshes.add(Cuboid::new(1.0, 0.1, 1.0)), |part| part.mesh)
}

/// 与烘焙工具共用资源目录表，旋转变体沿用同目录的模型。
pub(super) fn factory_visual(
    kind: BlockKind,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    visuals: &HashMap<BlockKind, BlockVisual>,
) -> Option<FactoryVisual> {
    use BlockKind as B;
    use std::f32::consts::{FRAC_PI_2, PI};
    let icon = baked_block_icon_relpath(kind).filter(|path| path.starts_with("factory_blocks/"))?;
    // 传送带会独立改写 UV 偏移，仅复用不修改源材质的方向变体。
    let source = match kind {
        B::DownWelder => Some(B::Welder),
        B::DownDetector => Some(B::Detector),
        _ => None,
    };
    let shared = source.and_then(|base| visuals.get(&base)?.factory.as_deref());
    let parts = if let Some(FactoryVisual::Static { parts, .. }) = shared {
        parts.clone()
    } else {
        let path = Path::new(&crate::shared::platform::asset_path())
            .join(icon)
            .with_file_name("model.glb");
        let raw = load_factory_glb(&path, meshes, materials, images)
            .inspect_err(|err| warn!("factory glb load failed ({}): {err}", kind.name_key()))
            .ok()?;
        factory_parts_with_preview(raw, materials)
    };
    Some(match kind {
        B::Drill | B::Pusher | B::Blocker => {
            let [mut body, mut stage, mut head] = std::array::from_fn(|_| Vec::new());
            for part in parts {
                match part.group.as_deref() {
                    Some("Head") => head.push(part),
                    Some("Stage") if kind != B::Drill => stage.push(part),
                    _ => body.push(part),
                }
            }
            if head.is_empty() || body.is_empty() {
                warn!("factory glb missing body or head ({})", kind.name_key());
                return None;
            }
            if kind == B::Drill {
                FactoryVisual::Drill { body, head }
            } else {
                FactoryVisual::Pusher { body, stage, head }
            }
        }
        B::Wire => return split_wire_faces(parts, materials),
        _ => {
            let local_rotation = match kind {
                B::ReverseConveyor => Quat::from_rotation_x(PI),
                B::DownWelder | B::DownDetector => Quat::from_rotation_x(-FRAC_PI_2),
                _ => Quat::IDENTITY,
            };
            FactoryVisual::Static {
                parts,
                local_rotation,
            }
        }
    })
}

/// 给工厂零件补半透明预览材质
fn factory_parts_with_preview(
    raw: Vec<FactoryGltfPart>,
    materials: &mut Assets<StandardMaterial>,
) -> Vec<FactoryPartHandles> {
    let mut previews = HashMap::new();
    raw.into_iter()
        .map(|part| {
            let preview_material = previews
                .entry(part.material.id())
                .or_insert_with(|| {
                    let source = materials.get(&part.material).expect("factory GLB material");
                    materials.add(preview_model_material(source.clone()))
                })
                .clone();
            FactoryPartHandles {
                mesh: part.mesh,
                material: part.material,
                preview_material,
                group: part.group,
            }
        })
        .collect()
}

/// 按 Core / PosX…NegZ / PosX_Power… 拆电线核与六向臂
fn split_wire_faces(
    raw: Vec<FactoryPartHandles>,
    materials: &mut Assets<StandardMaterial>,
) -> Option<FactoryVisual> {
    let mut core = Vec::new();
    let mut faces: [Vec<FactoryPartHandles>; 6] = Default::default();
    let mut power: [Vec<FactoryPartHandles>; 6] = Default::default();
    let mut lit_material = None;
    for handles in raw {
        let group = handles.group.as_deref().unwrap_or_default();
        if group == "Core" {
            core.push(handles);
            continue;
        }
        let powered_face = group.strip_suffix("_Power");
        let rest = powered_face.unwrap_or(group);
        let face_name = rest.strip_suffix("_Port").unwrap_or(rest);
        let Some(index) = ["PosX", "NegX", "PosY", "NegY", "PosZ", "NegZ"]
            .iter()
            .position(|&name| name == face_name)
        else {
            continue;
        };
        if powered_face.is_some() {
            // 六向通电条共用同一份自发光材质。
            let lit = lit_material
                .get_or_insert_with(|| materials.add(emissive_surface([8.0; 3], false)));
            power[index].push(FactoryPartHandles {
                material: lit.clone(),
                preview_material: lit.clone(),
                ..handles
            });
        } else {
            faces[index].push(handles);
        }
    }
    if faces.iter().chain(&power).all(Vec::is_empty) {
        warn!("factory wire glb missing Pos/Neg face groups");
        return None;
    }
    Some(FactoryVisual::Wire { core, faces, power })
}
