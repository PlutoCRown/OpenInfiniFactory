//! 场景块在共用清单之外解析投影、碰撞和自定义碰撞网格。

use super::glb::load_collision_triangles;
use super::{SceneBlockPresentation, SceneBlockRegistry};
use super::{SceneMaterial, WorldProjection};
use crate::game::blocks::{SceneBlockCatalog, SceneBlockDef, install_scene_catalog, rgb};
use crate::game::material_blocks::pack::{
    BlockFiles, BlockMeta, PackManifest, load_pack_entries, optional_file, register, visit_packs,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

/// 关卡切换前已验证的场景目录。
pub(crate) struct ScenePackSet(SceneBlockCatalog, SceneBlockRegistry);

impl ScenePackSet {
    /// 一并替换场景块的身份和表现资源。
    pub fn install(self, registry: &mut SceneBlockRegistry) {
        install_scene_catalog(self.0);
        *registry = self.1;
    }
}

/// 全局包先占用自己的 ID，再补充关卡私有资源。
pub(crate) fn prepare_scene_packs(puzzle: Option<&Path>) -> Result<ScenePackSet, String> {
    let mut materials = HashMap::new();
    visit_packs(
        puzzle,
        "scene_materials",
        |dir, meta: PackManifest<MaterialMeta>| {
            let fields = meta.fields;
            let texture = optional_file(dir, "texture.png")
                .ok_or_else(|| format!("missing texture.png in {}", dir.display()))?;
            let roughness = fields.roughness.unwrap_or(0.5);
            let reflectance = fields.reflectance.unwrap_or(0.5);
            if !(0.0..=1.0).contains(&roughness) || !(0.0..=1.0).contains(&reflectance) {
                return Err(format!(
                    "{}: material factors must be in 0..=1",
                    dir.display()
                ));
            }
            validate_projection(dir, fields.world_projection)?;
            materials.entry(meta.id).or_insert(SceneMaterial {
                texture,
                projection: fields.world_projection,
                roughness,
                reflectance,
            });
            Ok(())
        },
    )?;
    let (catalog, registry) = load_pack_entries(puzzle, "scene_blocks", |dir, meta, catalog| {
        load_scene(dir, meta, catalog, &materials)
    })?;
    Ok(ScenePackSet(catalog, registry))
}

/// 加载全局场景方块。
pub fn load_global_scene_blocks(registry: &mut SceneBlockRegistry) -> Result<(), String> {
    prepare_scene_packs(None)?.install(registry);
    Ok(())
}

/// 场景材质清单决定所有引用方块的纹理方向和非金属表面参数。
#[derive(Deserialize)]
struct MaterialMeta {
    world_projection: Option<WorldProjection>,
    roughness: Option<f32>,
    reflectance: Option<f32>,
}

/// 两条投影轴不能共线，否则纹理会退化成一条线。
fn validate_projection(dir: &Path, projection: Option<WorldProjection>) -> Result<(), String> {
    if let Some(WorldProjection([u, v])) = projection
        && u.cross(v).length_squared() == 0.0
    {
        return Err(format!(
            "{}: world_projection requires independent axes",
            dir.display()
        ));
    }
    Ok(())
}

/// 场景块的物理和投影开关。
#[derive(Deserialize)]
struct SceneMeta {
    #[serde(flatten)]
    block: BlockMeta,
    #[serde(default = "enabled")]
    casts_shadow: bool,
    #[serde(default = "enabled")]
    collision: bool,
    world_projection: Option<WorldProjection>,
    material: Option<String>,
}

/// 普通场景块默认投影并参与碰撞。
fn enabled() -> bool {
    true
}

/// 安装一个场景块，无效碰撞网格退回整格碰撞。
fn load_scene(
    dir: &Path,
    meta: PackManifest<SceneMeta>,
    catalog: &mut SceneBlockCatalog,
    materials: &HashMap<String, SceneMaterial>,
) -> Result<Option<SceneBlockPresentation>, String> {
    let mut block = meta.fields.block;
    let world_projection = meta.fields.world_projection;
    validate_projection(dir, world_projection)?;
    let (files, material) = if let Some(name) = meta.fields.material {
        if world_projection.is_some()
            || block.world_texture.is_some()
            || block.connected_texture.is_some()
        {
            return Err(format!(
                "{}: shared material conflicts with local texture settings",
                dir.display()
            ));
        }
        let material = materials
            .get(&name)
            .ok_or_else(|| format!("{}: unknown scene material {name:?}", dir.display()))?;
        (
            BlockFiles {
                model_path: optional_file(dir, "model.glb"),
                texture_path: None,
                connected_texture: None,
            },
            Some(material.clone()),
        )
    } else {
        let files = block.files(dir)?;
        if world_projection.is_some() && files.model_path.is_none() {
            return Err(format!(
                "{}: world_projection requires a model",
                dir.display()
            ));
        }
        (files, None)
    };
    let id = register!(
        catalog,
        dir,
        meta.id,
        "block",
        SceneBlockDef {
            collision: meta.fields.collision,
            connectable: block.connectable,
            directional: block.directional,
            color: rgb(0.55, 0.55, 0.55),
        }
    );
    let collision_tris = optional_file(dir, "collision.glb").and_then(|path| {
        load_collision_triangles(&path)
            .inspect_err(|err| bevy::log::error!("scene collision load failed: {err}"))
            .ok()
    });
    Ok(Some(SceneBlockPresentation {
        id,
        string_id: meta.id,
        casts_shadow: meta.fields.casts_shadow,
        model_path: files.model_path,
        texture_path: files.texture_path,
        material,
        world_projection,
        world_texture: block.world_texture,
        connected_texture: files.connected_texture,
        collision_tris,
        icon_path: optional_file(dir, "icon.png"),
    }))
}
