//! 场景方块表现注册表（模型 / 贴图路径、可选碰撞模型）

use std::collections::HashMap;
use std::path::PathBuf;

use bevy::prelude::*;

use crate::game::blocks::{BlockKind, ColorSpec, SceneBlockId, scene_catalog};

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
    /// 世界纹理的格数及可选表面参数。
    pub(crate) world_texture:
        Option<crate::game::world::rendering::world_texture::WorldTextureConfig>,
    /// 可选连接纹理图集，放在当前资源包内。
    pub(crate) connected_texture: Option<crate::game::connected_texture::ConnectedTexturePack>,
    pub collision_model_path: Option<PathBuf>,
    /// collision.glb 三角形（局部系，中心原点）；无则玩家按整格 AABB
    pub collision_tris: Option<Vec<[Vec3; 3]>>,
    /// 预烘焙 UI 图标（同目录 icon.png）；缺省则热键栏无图
    pub icon_path: Option<PathBuf>,
    pub color: ColorSpec,
}

/// 游戏侧场景方块注册表
#[derive(Resource, Clone, Debug, Default)]
pub struct SceneBlockRegistry {
    by_id: HashMap<SceneBlockId, SceneBlockPresentation>,
    /// 按注册顺序，供编辑热键栏
    order: Vec<SceneBlockId>,
}

impl SceneBlockRegistry {
    pub fn clear(&mut self) {
        self.by_id.clear();
        self.order.clear();
    }

    pub fn insert(&mut self, presentation: SceneBlockPresentation) {
        let id = presentation.id;
        if !self.by_id.contains_key(&id) {
            self.order.push(id);
        }
        self.by_id.insert(id, presentation);
    }

    pub fn get(&self, id: SceneBlockId) -> Option<&SceneBlockPresentation> {
        self.by_id.get(&id)
    }

    pub fn get_kind(&self, kind: BlockKind) -> Option<&SceneBlockPresentation> {
        match kind {
            BlockKind::Scene(id) => self.get(id),
            _ => None,
        }
    }

    /// 按注册顺序遍历关卡实际加载的场景块外观。
    pub(crate) fn ordered(&self) -> impl Iterator<Item = &SceneBlockPresentation> {
        self.order.iter().filter_map(|id| self.by_id.get(id))
    }

    pub fn ordered_kinds(&self) -> Vec<BlockKind> {
        self.order.iter().copied().map(BlockKind::Scene).collect()
    }

    pub fn string_id(&self, id: SceneBlockId) -> Option<&str> {
        self.by_id.get(&id).map(|p| p.string_id.as_str())
    }

    /// 场景块自定义碰撞网格（局部三角形）；无则整格立方体
    pub fn collision_tris(&self, kind: BlockKind) -> Option<&[[Vec3; 3]]> {
        self.get_kind(kind)
            .and_then(|p| p.collision_tris.as_deref())
    }

    /// 与模拟 catalog 对齐的展示色
    pub fn color(&self, id: SceneBlockId) -> ColorSpec {
        self.by_id
            .get(&id)
            .map(|p| p.color)
            .or_else(|| scene_catalog().get(id).map(|d| d.color))
            .unwrap_or(ColorSpec {
                r: 0.5,
                g: 0.5,
                b: 0.5,
                a: 1.0,
            })
    }
}
