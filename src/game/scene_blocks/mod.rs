//! 场景方块资源包：扫描 meta.json / model.glb 或 texture.png，安装模拟 catalog，并提供表现侧注册表

mod glb;
mod load;
mod mipmaps;
/// 加载世界纹理的加权花色图集。
pub(crate) mod variant_atlas;

#[cfg(all(feature = "native-tools", not(target_arch = "wasm32")))]
pub mod bake_icons;

pub(crate) use glb::load_scene_geometry;
pub use glb::{
    FactoryGltfPart, SceneGltfHandles, load_collision_triangles, load_factory_glb, load_scene_glb,
};
pub use load::load_global_scene_blocks;
pub(crate) use load::prepare_scene_packs;

use bevy::{
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};
use std::path::{Path, PathBuf};

use crate::game::blocks::{BlockKind, SceneBlockId};

/// 模型贴图的两个世界投影轴，每个分量表示沿对应世界轴一格的纹理增量。
#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub(crate) struct WorldProjection(pub [Vec3; 2]);

impl WorldProjection {
    /// 所有面共用一个投影，石纹在转角、斜面和相邻区块上连续。
    pub(crate) fn uv(self, point: Vec3) -> [f32; 2] {
        self.0.map(|axis| axis.dot(point))
    }
}

/// 共用一张底图和一组表面参数，模型只提供形状。
#[derive(Clone, Debug)]
pub(crate) struct SceneMaterial {
    pub texture: PathBuf,
    pub projection: Option<WorldProjection>,
    pub roughness: f32,
    pub reflectance: f32,
}

/// 单个场景方块的表现数据（优先 model.glb，否则 texture.png 贴单位立方体）
#[derive(Clone, Debug)]
pub struct SceneBlockPresentation {
    pub id: SceneBlockId,
    pub string_id: String,
    /// 场景块是否写入阴影贴图。
    pub casts_shadow: bool,
    /// 有则走 glb 网格/材质；与 texture_path 至少一个存在
    pub model_path: Option<PathBuf>,
    /// 无 model 时用 PNG 贴默认立方体
    pub texture_path: Option<PathBuf>,
    /// 来自场景材质目录的共享表面。
    pub(crate) material: Option<SceneMaterial>,
    /// 模型的世界坐标投影，省略时沿用模型自身的 UV。
    pub(crate) world_projection: Option<WorldProjection>,
    /// 世界纹理的格数及可选表面参数。
    pub(crate) world_texture:
        Option<crate::game::world::rendering::world_texture::WorldTextureConfig>,
    /// 可选连接纹理图集，放在当前资源包内。
    pub(crate) connected_texture: Option<crate::game::connected_texture::ConnectedTexturePack>,
    /// collision.glb 三角形（局部系，中心原点）；无则玩家按整格 AABB
    pub collision_tris: Option<Vec<[Vec3; 3]>>,
    /// 预烘焙 UI 图标（同目录 icon.png）；缺省则热键栏无图
    pub icon_path: Option<PathBuf>,
}

/// 与模拟场景目录编号对齐的外观表。
pub type SceneBlockRegistry =
    crate::game::material_blocks::pack::PackRegistry<SceneBlockId, SceneBlockPresentation>;

impl SceneBlockRegistry {
    /// 按注册顺序收集场景类型。
    pub fn ordered_kinds(&self) -> Vec<BlockKind> {
        self.ordered().map(|p| BlockKind::Scene(p.id)).collect()
    }

    /// 场景块自定义碰撞网格使用局部坐标，缺省时由调用方按整格碰撞。
    pub fn collision_tris(&self, kind: BlockKind) -> Option<&[[Vec3; 3]]> {
        let BlockKind::Scene(id) = kind else {
            return None;
        };
        self.get(id)?.collision_tris.as_deref()
    }
}

/// 图标采用单级线性采样。
pub fn load_icon_png(path: &Path, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    let mut image = read_png(path, true)?;
    image.sampler = ImageSampler::linear();
    Some(images.add(image))
}

/// 底色使用 sRGB，法线保留线性数据，二者共用世界材质过滤规则。
fn block_png(path: &Path, images: &mut Assets<Image>, srgb: bool) -> Option<Handle<Image>> {
    let mut image = read_png(path, srgb)?;
    mipmaps::build_mip_chain(&mut image);
    image.sampler = ImageSampler::Descriptor(block_sampler(if srgb {
        "block_texture"
    } else {
        "block_normal"
    }));
    Some(images.add(image))
}

/// 载入方块颜色贴图。
pub fn load_block_texture_png(path: &Path, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    block_png(path, images, true)
}

/// 载入方块法线贴图。
pub fn load_block_normal_png(path: &Path, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    block_png(path, images, false)
}

/// 读取连接图集并把缩小级别限制在格子的像素扩边内。
pub(crate) fn read_connected_texture_atlas(path: &Path) -> Result<Image, String> {
    use crate::game::world::rendering::connected_texture::{ATLAS_COLUMNS, ATLAS_PADDING};

    let mut image = read_png(path, true)
        .ok_or_else(|| format!("{}: unreadable connected texture atlas", path.display()))?;
    let (width, height) = (image.width(), image.height());
    if width != height
        || !width.is_multiple_of(ATLAS_COLUMNS)
        || width / ATLAS_COLUMNS <= 2 * ATLAS_PADDING
        || width > 4096
    {
        return Err(format!(
            "{}: connected texture atlas needs 8 × 8 equal padded tiles",
            path.display()
        ));
    }
    let last_level = (width / ATLAS_COLUMNS)
        .trailing_zeros()
        .min(ATLAS_PADDING.trailing_zeros());
    mipmaps::build_mip_chain_to(&mut image, last_level);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        lod_max_clamp: last_level as f32,
        ..block_sampler("connected_texture")
    });
    Ok(image)
}

/// 世界贴图放大用最近点，缩小时在 mip 之间平滑过渡。
fn block_sampler(label: &str) -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        label: Some(label.into()),
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::default()
    }
}

/// 通过资源读取层统一解码不同平台上的 PNG。
fn read_png(path: &Path, is_srgb: bool) -> Option<Image> {
    use bevy::asset::RenderAssetUsages;

    let bytes = crate::shared::asset_io::read_bytes(path).ok()?;
    Image::from_buffer(
        &bytes,
        bevy::image::ImageType::Format(bevy::image::ImageFormat::Png),
        bevy::image::CompressedImageFormats::NONE,
        is_srgb,
        bevy::image::ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .ok()
}
