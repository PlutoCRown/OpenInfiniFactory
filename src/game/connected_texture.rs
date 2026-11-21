//! 场景块与材料块共用的连接纹理资源声明。

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

/// 声明图集及打包时使用的可选独立顶底贴图。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConnectedTextureConfig {
    atlas: String,
    top: Option<String>,
    bottom: Option<String>,
}

/// 记录渲染加载时需要的图集路径和顶底面配置。
#[derive(Clone, Debug)]
pub(crate) struct ConnectedTexturePack {
    pub atlas: PathBuf,
    pub top: bool,
    pub bottom: bool,
}

impl ConnectedTextureConfig {
    /// 将资源限制在方块所在目录内，并保留普通贴图作为备用外观。
    pub fn resolve(self, directory: &Path) -> Result<ConnectedTexturePack, String> {
        for file in std::iter::once(&self.atlas)
            .chain(self.top.iter())
            .chain(self.bottom.iter())
        {
            let path = Path::new(file);
            if !matches!(path.components().next(), Some(Component::Normal(_)))
                || path.components().count() != 1
                || path.extension().and_then(|ext| ext.to_str()) != Some("png")
                || file.contains(['\\', ':'])
            {
                return Err(format!(
                    "{}: invalid connected texture filename {file:?}",
                    directory.display()
                ));
            }
        }
        Ok(ConnectedTexturePack {
            atlas: directory.join(self.atlas),
            top: self.top.is_some(),
            bottom: self.bottom.is_some(),
        })
    }
}
