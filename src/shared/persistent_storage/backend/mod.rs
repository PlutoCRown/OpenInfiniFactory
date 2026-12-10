//! 平台存储后端：桌面/移动文件系统，Web IndexedDB。

#[cfg(not(target_arch = "wasm32"))]
pub mod native_fs;

#[cfg(target_arch = "wasm32")]
pub mod web_idb;
