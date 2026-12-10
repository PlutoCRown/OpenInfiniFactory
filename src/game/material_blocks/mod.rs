//! 材料 / 印花 / 滚刷资源包：扫描目录、安装模拟 catalog，并提供表现侧注册表

mod load;
/// 场景、材料、印花和滚刷共用的加载流程。
pub(crate) mod pack;

pub(crate) use load::prepare_material_packs;
pub use load::{MaterialPackRegistries, load_global_material_packs};

use std::path::PathBuf;

use crate::game::blocks::{MaterialBlockId, PaintMaterialId, StampMaterialId};

/// 单个材料方块的表现数据
#[derive(Clone, Debug)]
pub struct MaterialBlockPresentation {
    pub id: MaterialBlockId,
    pub string_id: String,
    pub model_path: Option<PathBuf>,
    pub texture_path: Option<PathBuf>,
    /// 世界纹理的格数及可选表面参数。
    pub(crate) world_texture:
        Option<crate::game::world::rendering::world_texture::WorldTextureConfig>,
    /// 可选连接纹理图集，放在当前资源包内。
    pub(crate) connected_texture: Option<crate::game::connected_texture::ConnectedTexturePack>,
    /// 可选法线贴图（同目录 `normal.png`）
    pub normal_path: Option<PathBuf>,
    pub icon_path: Option<PathBuf>,
}

/// 单个印花材料的表现数据
#[derive(Clone, Debug)]
pub struct StampMaterialPresentation {
    pub id: StampMaterialId,
    pub string_id: String,
    pub model_path: Option<PathBuf>,
    pub texture_path: Option<PathBuf>,
    pub icon_path: Option<PathBuf>,
}

/// 单个滚刷漆材料的表现数据（贴图必填）
#[derive(Clone, Debug)]
pub struct PaintMaterialPresentation {
    pub id: PaintMaterialId,
    pub string_id: String,
    pub texture_path: PathBuf,
}

/// 按模拟编号查找材料块。
pub type MaterialBlockRegistry = pack::PackRegistry<MaterialBlockId, MaterialBlockPresentation>;
/// 按模拟编号查找印花。
pub type StampMaterialRegistry = pack::PackRegistry<StampMaterialId, StampMaterialPresentation>;
/// 按模拟编号查找滚刷漆。
pub type PaintMaterialRegistry = pack::PackRegistry<PaintMaterialId, PaintMaterialPresentation>;
