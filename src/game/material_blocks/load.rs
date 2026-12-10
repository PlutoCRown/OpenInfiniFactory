//! 预加载材料、印花、滚刷资源，全部验证成功后再切换模拟与渲染目录。

use super::pack::{BlockMeta, PackManifest, load_pack_entries, optional_file, register};
use super::{
    MaterialBlockPresentation, MaterialBlockRegistry, PaintMaterialPresentation,
    PaintMaterialRegistry, StampMaterialPresentation, StampMaterialRegistry,
};
use crate::game::blocks::{
    MaterialBlockCatalog, MaterialBlockDef, PaintMaterialCatalog, PaintMaterialDef,
    StampMaterialCatalog, StampMaterialDef, install_material_catalog, install_paint_catalog,
    install_stamp_catalog, rgb, stamp_seed_color,
};
use serde::Deserialize;
use std::path::Path;

/// 三个表现注册表的可变引用集合。
pub struct MaterialPackRegistries<'a> {
    pub materials: &'a mut MaterialBlockRegistry,
    pub stamps: &'a mut StampMaterialRegistry,
    pub paints: &'a mut PaintMaterialRegistry,
}

/// 已验证的材料、印花和漆面资源及其模拟目录。
pub(crate) struct MaterialPackSet {
    materials: (MaterialBlockCatalog, MaterialBlockRegistry),
    stamps: (StampMaterialCatalog, StampMaterialRegistry),
    paints: (PaintMaterialCatalog, PaintMaterialRegistry),
}

impl MaterialPackSet {
    /// 一次安装所有相关目录，避免关卡部分加载。
    pub fn install(self, registries: MaterialPackRegistries<'_>) {
        install_material_catalog(self.materials.0);
        install_stamp_catalog(self.stamps.0);
        install_paint_catalog(self.paints.0);
        *registries.materials = self.materials.1;
        *registries.stamps = self.stamps.1;
        *registries.paints = self.paints.1;
    }
}

/// 按类别收集材料资源。
pub(crate) fn prepare_material_packs(puzzle: Option<&Path>) -> Result<MaterialPackSet, String> {
    Ok(MaterialPackSet {
        materials: load_pack_entries(puzzle, "material_blocks", load_material)?,
        stamps: load_pack_entries(puzzle, "stamp_materials", load_stamp)?,
        paints: load_pack_entries(puzzle, "paint_materials", load_paint)?,
    })
}

/// 加载全局材料、印花和漆面资源。
pub fn load_global_material_packs(registries: MaterialPackRegistries<'_>) -> Result<(), String> {
    prepare_material_packs(None)?.install(registries);
    Ok(())
}

/// 材料和印花共用易碎属性，材料额外解析方块外观。
#[derive(Deserialize)]
struct MaterialMeta<T> {
    #[serde(default)]
    fragile: bool,
    #[serde(flatten)]
    block: T,
}

/// 漆面没有额外配置，印花只解析易碎属性。
#[derive(Deserialize)]
struct Empty {}

/// 材料允许模型或底纹，并额外支持法线图。
fn load_material(
    dir: &Path,
    meta: PackManifest<MaterialMeta<BlockMeta>>,
    catalog: &mut MaterialBlockCatalog,
) -> Result<Option<MaterialBlockPresentation>, String> {
    let mut block = meta.fields.block;
    let files = block.files(dir)?;
    let id = register!(
        catalog,
        dir,
        meta.id,
        "block",
        MaterialBlockDef {
            connectable: block.connectable,
            fragile: meta.fields.fragile,
            directional: block.directional,
            color: rgb(0.7, 0.7, 0.7),
        }
    );
    Ok(Some(MaterialBlockPresentation {
        id,
        string_id: meta.id,
        model_path: files.model_path,
        texture_path: files.texture_path,
        world_texture: block.world_texture,
        connected_texture: files.connected_texture,
        normal_path: optional_file(dir, "normal.png"),
        icon_path: optional_file(dir, "icon.png"),
    }))
}

/// 印花必须提供模型。
fn load_stamp(
    dir: &Path,
    meta: PackManifest<MaterialMeta<Empty>>,
    catalog: &mut StampMaterialCatalog,
) -> Result<Option<StampMaterialPresentation>, String> {
    let model_path = optional_file(dir, "model.glb")
        .ok_or_else(|| format!("missing model.glb in {}", dir.display()))?;
    let id = register!(
        catalog,
        dir,
        meta.id,
        "stamp",
        StampMaterialDef {
            fragile: meta.fields.fragile,
            color: stamp_seed_color(&meta.id)
        }
    );
    Ok(Some(StampMaterialPresentation {
        id,
        string_id: meta.id,
        model_path: Some(model_path),
        texture_path: optional_file(dir, "texture.png"),
        icon_path: optional_file(dir, "icon.png"),
    }))
}

/// 漆面直接以贴图作为图标。
fn load_paint(
    dir: &Path,
    meta: PackManifest<Empty>,
    catalog: &mut PaintMaterialCatalog,
) -> Result<Option<PaintMaterialPresentation>, String> {
    let texture_path = optional_file(dir, "texture.png")
        .ok_or_else(|| format!("missing texture.png in {}", dir.display()))?;
    let id = register!(catalog, dir, meta.id, "paint", PaintMaterialDef {});
    Ok(Some(PaintMaterialPresentation {
        id,
        string_id: meta.id,
        texture_path,
    }))
}
