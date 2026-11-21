//! 扫描场景方块资源目录并安装 catalog / 表现注册表

use std::path::{Path, PathBuf};

use super::glb::load_collision_triangles;
use super::meta::SceneBlockMetaFile;
use super::registry::{SceneBlockPresentation, SceneBlockRegistry};
use crate::game::blocks::{
    ColorSpec, SceneBlockCatalog, SceneBlockDef, install_scene_catalog, leak_str, rgb,
};
use crate::shared::{asset_io, platform};

const SCENE_BLOCKS_DIR: &str = "scene_blocks";
const META_FILE: &str = "meta.json";
const MODEL_FILE: &str = "model.glb";
const TEXTURE_FILE: &str = "texture.png";
const COLLISION_FILE: &str = "collision.glb";
const ICON_FILE: &str = "icon.png";

/// 提前验证所有场景资源，切换关卡时再安装目录。
pub(crate) struct ScenePackSet(SceneBlockCatalog, Vec<SceneBlockPresentation>);

impl ScenePackSet {
    /// 注册当前关卡的场景块身份和表现资源。
    pub fn install(self, registry: &mut SceneBlockRegistry) {
        install_scene_catalog(self.0);
        registry.clear();
        for presentation in self.1 {
            registry.insert(presentation);
        }
    }
}

/// 扫描全局和当前关卡的 scene_blocks；全局资源优先使用自己的 ID。
pub(crate) fn prepare_scene_packs(puzzle_dir: Option<&Path>) -> Result<ScenePackSet, String> {
    let global = PathBuf::from(platform::asset_path()).join(SCENE_BLOCKS_DIR);
    let local = puzzle_dir.map(|dir| dir.join("assets").join(SCENE_BLOCKS_DIR));
    let (catalog, presentations) = scan_roots(
        &std::iter::once(global.as_path())
            .chain(local.as_deref())
            .collect::<Vec<_>>(),
    )?;
    Ok(ScenePackSet(catalog, presentations))
}

/// 加载全局 scene_blocks 资源。
pub fn load_global_scene_blocks(registry: &mut SceneBlockRegistry) -> Result<(), String> {
    prepare_scene_packs(None)?.install(registry);
    Ok(())
}

/// 合并资源根目录的方块来源。
fn scan_roots(roots: &[&Path]) -> Result<(SceneBlockCatalog, Vec<SceneBlockPresentation>), String> {
    let mut catalog = SceneBlockCatalog::new();
    let mut presentations = Vec::new();
    for root in roots {
        scan_into(root, &mut catalog, &mut presentations)?;
    }
    Ok((catalog, presentations))
}

fn scan_into(
    root: &Path,
    catalog: &mut SceneBlockCatalog,
    presentations: &mut Vec<SceneBlockPresentation>,
) -> Result<(), String> {
    for dir in asset_io::list_subdirs(root)? {
        load_one_pack(&dir, catalog, presentations)?;
    }
    Ok(())
}

fn optional_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let path = dir.join(name);
    asset_io::is_file(&path).then_some(path)
}

fn load_one_pack(
    dir: &Path,
    catalog: &mut SceneBlockCatalog,
    presentations: &mut Vec<SceneBlockPresentation>,
) -> Result<(), String> {
    let meta_path = dir.join(META_FILE);
    if !asset_io::is_file(&meta_path) {
        return Err(format!("missing {META_FILE} in {}", dir.display()));
    }

    let model_path = optional_file(dir, MODEL_FILE);
    let text = asset_io::read_to_string(&meta_path)
        .map_err(|e| format!("read {}: {e}", meta_path.display()))?;
    let meta: SceneBlockMetaFile =
        serde_json::from_str(&text).map_err(|e| format!("parse {}: {e}", meta_path.display()))?;

    if let Some(texture) = &meta.world_texture {
        texture.validate(dir, model_path.is_some(), meta.connected_texture.is_some())?;
    }
    let texture_path = optional_file(dir, TEXTURE_FILE).or_else(|| {
        let variant = meta.world_texture.as_ref()?.variants.first()?;
        optional_file(dir, &variant.texture)
    });
    if model_path.is_none() && texture_path.is_none() {
        return Err(format!(
            "missing {MODEL_FILE}, {TEXTURE_FILE} or a world texture variant in {}",
            dir.display()
        ));
    }

    if meta.id.is_empty() {
        return Err(format!("{}: id must not be empty", meta_path.display()));
    }

    let name_key = leak_str(&format!("block.{}", meta.id));
    let short_name_key = leak_str(&format!("short.{}", meta.id));
    let description_key = leak_str(&format!("desc.{}", meta.id));
    // 展示色兜底；真正外观以 model.glb / texture.png 为准
    let color = default_scene_color();

    let id = match catalog.register(SceneBlockDef {
        string_id: meta.id.clone(),
        name_key,
        short_name_key,
        description_key,
        collision: meta.collision,
        connectable: meta.connectable,
        directional: meta.directional,
        color,
    }) {
        Ok(id) => id,
        Err(err) => {
            // 重复 id：跳过该包，不拖垮整次加载
            bevy::log::warn!("skip scene pack {}: {err}", dir.display());
            return Ok(());
        }
    };

    let collision_model_path = optional_file(dir, COLLISION_FILE);
    let collision_tris = match &collision_model_path {
        Some(path) => match load_collision_triangles(path) {
            Ok(tris) => Some(tris),
            Err(err) => {
                bevy::log::error!("scene collision load failed: {err}");
                None
            }
        },
        None => None,
    };
    let icon_path = optional_file(dir, ICON_FILE);

    // 图集配置有误时保留普通模型或底纹，记录资源包路径。
    let connected_texture = meta
        .connected_texture
        .and_then(|config| match config.resolve(dir) {
            Ok(pack) => Some(pack),
            Err(error) => {
                bevy::log::warn!("{error}");
                None
            }
        });
    presentations.push(SceneBlockPresentation {
        id,
        string_id: meta.id,
        casts_shadow: meta.casts_shadow,
        model_path,
        texture_path,
        world_texture: meta.world_texture,
        connected_texture,
        collision_model_path,
        collision_tris,
        icon_path,
        color,
    });
    Ok(())
}

fn default_scene_color() -> ColorSpec {
    rgb(0.55, 0.55, 0.55)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{
        blocks::{BlockData, BlockKind, SceneBlockId},
        world::{
            direction::Facing,
            grid::WorldBlocks,
            rendering::{SceneChunkMeshes, WorldRenderAssets, rebuild_all_scene_chunks},
        },
    };
    use bevy::{
        ecs::system::RunSystemOnce,
        light::{NotShadowCaster, NotShadowReceiver},
        prelude::*,
    };

    /// 同一区块加载真实的玻璃和石头，验证其投影独立且都能接收阴影。
    #[test]
    fn glass_and_stone_keep_separate_shadow_roles_in_one_chunk() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/scene_blocks");
        let mut catalog = SceneBlockCatalog::new();
        let mut presentations = Vec::new();
        for name in ["glass", "stone"] {
            load_one_pack(&root.join(name), &mut catalog, &mut presentations).unwrap();
        }
        let mut registry = SceneBlockRegistry::default();
        // 隔离测试使用的资源编号，避免其他测试切换全局目录时碰到兜底材质。
        let [glass_id, stone_id] = [SceneBlockId(u16::MAX - 1), SceneBlockId(u16::MAX - 2)];
        for (mut presentation, id) in presentations.into_iter().zip([glass_id, stone_id]) {
            presentation.id = id;
            registry.insert(presentation);
        }
        let mut meshes = Assets::default();
        let assets = WorldRenderAssets::new(
            &mut meshes,
            &mut Assets::default(),
            &mut Assets::default(),
            &mut Assets::default(),
            &registry,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );
        let mut world = WorldBlocks::default();
        let glass = BlockKind::Scene(glass_id);
        let stone = BlockKind::Scene(stone_id);
        world.insert(IVec3::ZERO, BlockData::new(glass, Facing::North));
        world.insert(IVec3::X, BlockData::new(stone, Facing::North));
        let glass_material = assets.scene_material(glass).unwrap();
        let stone_material = assets.scene_material(stone).unwrap();
        let mut ecs = World::new();
        ecs.insert_resource(meshes);
        ecs.insert_resource(assets);
        ecs.insert_resource(world);
        ecs.run_system_once(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             world: Res<WorldBlocks>,
             assets: Res<WorldRenderAssets>| {
                rebuild_all_scene_chunks(
                    &mut commands,
                    &mut meshes,
                    &world,
                    &assets,
                    &mut SceneChunkMeshes::default(),
                );
            },
        )
        .unwrap();
        let mut surfaces = ecs.query::<(
            &MeshMaterial3d<StandardMaterial>,
            Has<NotShadowCaster>,
            Has<NotShadowReceiver>,
        )>();
        let roles: Vec<_> = surfaces
            .iter(&ecs)
            .map(|(m, c, r)| (m.0.id(), c, r))
            .collect();
        assert_eq!(roles.len(), 2);
        assert!(roles.contains(&(glass_material.id(), true, false)));
        assert!(roles.contains(&(stone_material.id(), false, false)));
    }
}
