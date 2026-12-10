//! 场景块在共用清单之外解析投影、碰撞和自定义碰撞网格。

use super::glb::load_collision_triangles;
use super::{SceneBlockPresentation, SceneBlockRegistry};
use crate::game::blocks::{SceneBlockCatalog, SceneBlockDef, install_scene_catalog, rgb};
use crate::game::material_blocks::pack::{
    BlockMeta, PackManifest, load_pack_entries, optional_file, register,
};
use serde::Deserialize;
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
    let (catalog, registry) = load_pack_entries(puzzle, "scene_blocks", load_scene)?;
    Ok(ScenePackSet(catalog, registry))
}

/// 加载全局场景方块。
pub fn load_global_scene_blocks(registry: &mut SceneBlockRegistry) -> Result<(), String> {
    prepare_scene_packs(None)?.install(registry);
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
) -> Result<Option<SceneBlockPresentation>, String> {
    let mut block = meta.fields.block;
    let files = block.files(dir)?;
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
        world_texture: block.world_texture,
        connected_texture: files.connected_texture,
        collision_tris,
        icon_path: optional_file(dir, "icon.png"),
    }))
}
