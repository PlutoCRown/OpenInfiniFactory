//! 场景方块 meta.json 解析

use serde::Deserialize;

use crate::game::connected_texture::ConnectedTextureConfig;

/// 资源包元数据（对应 schemas/scene_block.meta.schema.json）
#[derive(Debug, Deserialize)]
pub struct SceneBlockMetaFile {
    #[serde(rename = "$schema")]
    pub _schema: Option<String>,
    pub id: String,
    pub(crate) world_texture:
        Option<crate::game::world::rendering::world_texture::WorldTextureConfig>,
    pub(crate) connected_texture: Option<ConnectedTextureConfig>,
    /// 该场景方块是否向其他物体投下阴影。
    #[serde(default = "default_true")]
    pub casts_shadow: bool,
    #[serde(default = "default_true")]
    pub collision: bool,
    #[serde(default = "default_connectable")]
    pub connectable: [bool; 6],
    /// 有朝向时可 R 旋转，并存档 facing
    #[serde(default)]
    pub directional: bool,
}

/// 普通场景块默认参与投影与碰撞。
fn default_true() -> bool {
    true
}

fn default_connectable() -> [bool; 6] {
    [true; 6]
}
