//! 统一扫描全局和关卡资源，校验清单后建立本次加载的模拟目录与表现表。

use crate::game::connected_texture::{ConnectedTextureConfig, ConnectedTexturePack};
use crate::game::world::rendering::world_texture::WorldTextureConfig;
use crate::shared::{asset_io, platform};
use serde::{Deserialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

/// 共享资源包标识，按类别解析扩展字段，忽略其他类别的配置。
#[derive(Deserialize)]
pub(crate) struct PackManifest<M> {
    #[serde(rename = "$schema")]
    _schema: Option<String>,
    pub id: String,
    #[serde(flatten)]
    pub fields: M,
}

/// 读取单个清单，所有平台经同一资源接口访问。
fn read_manifest<M: DeserializeOwned>(dir: &Path) -> Result<PackManifest<M>, String> {
    let path = dir.join("meta.json");
    if !asset_io::is_file(&path) {
        return Err(format!("missing meta.json in {}", dir.display()));
    }
    let meta: PackManifest<M> = serde_json::from_slice(&asset_io::read_bytes(&path)?)
        .map_err(|e| format!("parse {}: {e}", path.display()))?;
    if meta.id.is_empty() {
        return Err(format!("{}: id must not be empty", path.display()));
    }
    Ok(meta)
}

/// 目录仅给成功注册的资源分配连续编号，表现直接按同一顺序存放。
#[derive(bevy::prelude::Resource, Clone, Debug)]
pub struct PackRegistry<Id, T> {
    entries: Vec<T>,
    id: std::marker::PhantomData<Id>,
}

impl<Id, T> Default for PackRegistry<Id, T> {
    /// 创建与空目录对应的表现表。
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            id: std::marker::PhantomData,
        }
    }
}

impl<Id: Into<u16>, T> PackRegistry<Id, T> {
    /// 用模拟目录的短编号直接查找资源。
    pub fn get(&self, id: Id) -> Option<&T> {
        let slot: u16 = id.into();
        self.entries.get(usize::from(slot))
    }

    /// 按全局资源、关卡资源的注册顺序遍历。
    pub fn ordered(&self) -> impl Iterator<Item = &T> {
        self.entries.iter()
    }
}

/// 先注册全局条目，关卡只能补充新标识；清单出错时丢弃未安装的临时目录。
pub(crate) fn load_pack_entries<M: DeserializeOwned, C: Default, Id, T>(
    puzzle: Option<&Path>,
    category: &str,
    load: impl Fn(&Path, PackManifest<M>, &mut C) -> Result<Option<T>, String>,
) -> Result<(C, PackRegistry<Id, T>), String> {
    let mut catalog = C::default();
    let mut registry = PackRegistry::default();
    visit_packs(puzzle, category, |dir, meta| {
        if let Some(item) = load(dir, meta, &mut catalog)? {
            registry.entries.push(item);
        }
        Ok(())
    })?;
    Ok((catalog, registry))
}

/// 按全局、关卡的顺序扫描清单，也供没有模拟编号的共享材质使用。
pub(crate) fn visit_packs<M: DeserializeOwned>(
    puzzle: Option<&Path>,
    category: &str,
    mut visit: impl FnMut(&Path, PackManifest<M>) -> Result<(), String>,
) -> Result<(), String> {
    let global = PathBuf::from(platform::asset_path());
    for root in std::iter::once(global).chain(puzzle.map(|dir| dir.join("assets"))) {
        for dir in asset_io::list_subdirs(&root.join(category))? {
            visit(&dir, read_manifest(&dir)?)?;
        }
    }
    Ok(())
}

/// 获取包内实际存在的可选资源。
pub(crate) fn optional_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let path = dir.join(name);
    asset_io::is_file(&path).then_some(path)
}

/// 场景和材料方块共用的清单字段。
#[derive(Deserialize)]
pub(crate) struct BlockMeta {
    pub world_texture: Option<WorldTextureConfig>,
    pub connected_texture: Option<ConnectedTextureConfig>,
    #[serde(default = "all_faces")]
    pub connectable: [bool; 6],
    #[serde(default)]
    pub directional: bool,
}

/// 默认允许从六个面连接。
fn all_faces() -> [bool; 6] {
    [true; 6]
}

/// 经校验的模型、底纹和可选连接图集。
pub(crate) struct BlockFiles {
    pub model_path: Option<PathBuf>,
    pub texture_path: Option<PathBuf>,
    pub connected_texture: Option<ConnectedTexturePack>,
}

impl BlockMeta {
    /// 允许首张花色替代底纹，连接图集损坏时保留普通外观。
    pub fn files(&mut self, dir: &Path) -> Result<BlockFiles, String> {
        let model_path = optional_file(dir, "model.glb");
        if let Some(texture) = &self.world_texture {
            texture.validate(dir, model_path.is_some(), self.connected_texture.is_some())?;
        }
        let texture_path = optional_file(dir, "texture.png").or_else(|| {
            optional_file(dir, &self.world_texture.as_ref()?.variants.first()?.texture)
        });
        if model_path.is_none() && texture_path.is_none() {
            return Err(format!(
                "missing model.glb, texture.png or a world texture variant in {}",
                dir.display()
            ));
        }
        let connected_texture = self.connected_texture.take().and_then(|config| {
            config
                .resolve(dir)
                .inspect_err(|error| bevy::log::warn!("{error}"))
                .ok()
        });
        Ok(BlockFiles {
            model_path,
            texture_path,
            connected_texture,
        })
    }
}

/// 按资源类别生成本地化键，跳过重复标识并保留首个包的编号。
macro_rules! register {
    ($catalog:ident, $dir:ident, $key:expr, $prefix:literal, $def:ident { $($field:ident: $value:expr),* $(,)? }) => {{
        use crate::game::blocks::leak_str;
        let key = $key.as_str();
        let prefix = $prefix;
        let names = if prefix == "block" { String::new() } else { format!("{prefix}.") };
        match $catalog.register($def {
            string_id: key.to_owned(),
            name_key: leak_str(&format!("{prefix}.{key}")),
            short_name_key: leak_str(&format!("short.{names}{key}")),
            description_key: leak_str(&format!("desc.{names}{key}")),
            $($field: $value,)*
        }) {
            Ok(id) => id,
            Err(err) => {
                bevy::log::warn!("skip pack {}: {err}", $dir.display());
                return Ok(None);
            }
        }
    }};
}
pub(crate) use register;
