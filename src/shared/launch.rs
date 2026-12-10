use bevy::prelude::*;
use std::path::{Path, PathBuf};

use crate::shared::i18n::Language;
use crate::shared::persistent_storage;
#[cfg(not(target_arch = "wasm32"))]
use crate::shared::platform::saves_directory;
use crate::shared::save::SaveSlot;

pub const DEFAULT_DEBUG_HTTP_PORT: u16 = 8765;

/// 命令行启动选项（游戏客户端与无头 debug 共用）
#[derive(Resource, Clone, Debug, Default)]
pub struct LaunchOptions {
    pub debug_http_port: Option<u16>,
    pub load_save: Option<String>,
    /// 本次启动使用的存档集合目录；客户端直接打开该目录的存档列表。
    pub saves_dir: Option<PathBuf>,
    /// 性能基准连续更新，避免窗口失焦后的后台 60Hz 限制影响测量。
    pub benchmark_render: bool,
    /// 仅在渲染基准中关闭 TAA，供全屏渲染成本归因。
    pub benchmark_no_taa: bool,
    /// 仅在渲染基准中关闭泛光，供全屏渲染成本归因。
    pub benchmark_no_bloom: bool,
    /// 启动时创建并进入仅含一个测试方块的 Free 存档
    pub create_test_free: Option<String>,
    pub config_path: Option<PathBuf>,
    pub language: Option<Language>,
    /// 强制启用虚拟遥感（桌面调试用）
    pub force_touch: bool,
}

impl LaunchOptions {
    /// 从进程参数读取客户端与无头服务共用的启动选项。
    pub fn from_args() -> Self {
        let mut options = Self::default();
        let mut args = std::env::args().skip(1).peekable();

        while let Some(arg) = args.next() {
            let (flag, inline) = arg
                .split_once('=')
                .map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
            let mut required = |expected: &str| {
                inline
                    .map(str::to_owned)
                    .or_else(|| args.next_if(|v| flag != "--saves-dir" || !v.starts_with('-')))
                    .unwrap_or_else(|| usage_error(format!("{flag} requires {expected}")))
            };
            match (flag, inline) {
                ("--help" | "-h", None) => {
                    print_launch_help();
                    std::process::exit(0);
                }
                ("--debug-http", port) => {
                    options.debug_http_port = Some(port.map_or(DEFAULT_DEBUG_HTTP_PORT, parse_port))
                }
                ("--debug-http-port", None) => {
                    options.debug_http_port = Some(parse_port(&required("a port number")))
                }
                ("--benchmark-render", None) => options.benchmark_render = true,
                ("--benchmark-no-taa", None) => options.benchmark_no_taa = true,
                ("--benchmark-no-bloom", None) => options.benchmark_no_bloom = true,
                ("--load-save", _) => options.load_save = Some(required("a save path")),
                ("--saves-dir", _) => options.saves_dir = Some(required("a directory path").into()),
                ("--config", _) => options.config_path = Some(required("a file path").into()),
                ("--language", _) => {
                    options.language = Some(parse_language(&required("en or zh-CN")))
                }
                ("--touch" | "--virtual-remote", None) => options.force_touch = true,
                ("--create-test-free", Some(name)) if name.trim().is_empty() => {
                    usage_error("--create-test-free requires a save name")
                }
                ("--create-test-free", name) => {
                    options.create_test_free = Some(
                        name.map(str::to_owned)
                            .or_else(|| args.next_if(|v| !v.starts_with('-')))
                            .unwrap_or_else(|| "test_free".into()),
                    );
                }
                _ => {}
            }
        }

        options.benchmark_no_taa &= options.benchmark_render;
        options.benchmark_no_bloom &= options.benchmark_render;
        options
    }

    /// 在配置、窗口和内存存储首次读取之前安装路径覆盖。
    pub fn apply_storage_paths(&self) -> Result<(), String> {
        if let Some(path) = &self.saves_dir {
            #[cfg(not(target_arch = "wasm32"))]
            crate::shared::platform::set_saves_directory(path)?;
            #[cfg(target_arch = "wasm32")]
            {
                let _ = path;
                return Err("--saves-dir requires a native filesystem; Web uses IndexedDB".into());
            }
        }
        if let Some(path) = &self.config_path {
            persistent_storage::set_config_path_override(path.clone());
        }
        Ok(())
    }
}

/// 把 `--load-save` 参数解析成存档槽位（相对路径或绝对路径均可）
pub fn resolve_launch_save_slot(raw: &str) -> Option<SaveSlot> {
    let trimmed = raw.trim().trim_matches('"');
    let path = Path::new(trimmed);
    let relative = if path.is_absolute() {
        #[cfg(target_arch = "wasm32")]
        {
            // Web 无本地 saves 目录，不接受绝对路径
            return None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let saves = saves_directory();
            let saves = saves.canonicalize().unwrap_or_else(|_| saves.to_path_buf());
            let canonical = path.canonicalize().ok();
            canonical
                .as_deref()
                .and_then(|p| p.strip_prefix(&saves).ok())
                .or_else(|| path.strip_prefix(&saves).ok())?
                .to_string_lossy()
                .replace('\\', "/")
        }
    } else {
        let path = trimmed.trim_start_matches("./");
        path.strip_prefix("saves/")
            .unwrap_or(path)
            .replace('\\', "/")
    };
    let relative = relative.trim_end_matches('/');
    if relative
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return None;
    }
    let slot = SaveSlot::from_storage_path(relative)?;
    persistent_storage::save_exists(&slot.storage_path()).then_some(slot)
}

/// 统一报告无效参数及用法。
fn usage_error(message: impl std::fmt::Display) -> ! {
    eprintln!("error: {message}");
    print_launch_help();
    std::process::exit(2);
}

/// 校验调试服务端口，无效参数在启动前退出。
fn parse_port(value: &str) -> u16 {
    value
        .parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .unwrap_or_else(|| usage_error(format!("invalid debug HTTP port `{value}`")))
}

/// 解析启动时的语言覆盖。
fn parse_language(value: &str) -> Language {
    match value.trim().to_ascii_lowercase().as_str() {
        "en" | "english" => Language::English,
        "zh" | "zh-cn" | "zh_cn" | "chinese" | "cn" => Language::ChineseSimplified,
        _ => usage_error(format!("invalid language `{value}` (use en or zh-CN)")),
    }
}

/// 输出客户端与无头服务共用的启动帮助。
fn print_launch_help() {
    eprintln!(
        "\
OpenInfiniFactory

Usage:
  open_infinifactory [OPTIONS]

Options:
  --debug-http              Start local debug HTTP on 127.0.0.1:{DEFAULT_DEBUG_HTTP_PORT} (in-game)
  --debug-http=PORT         Start local debug HTTP on 127.0.0.1:PORT
  --debug-http-port PORT    Same as --debug-http=PORT
  --benchmark-render       Disable background update throttling for rendering benchmarks
  --benchmark-no-taa       Disable TAA only with --benchmark-render (cost attribution)
  --benchmark-no-bloom     Disable bloom only with --benchmark-render (cost attribution)
  --saves-dir=PATH          Use this save collection; open its save list in the game client
                            Default: platform saves directory; config.ron follows this directory
                            Examples: assets/showcases, e2e/saves
  --config=PATH             Override config.ron independently of the save collection
  --language=en|zh-CN       Override UI language for this launch
  --touch, --virtual-remote Force virtual on-screen controls (desktop debug)
  --load-save=PATH          Load a save inside the selected collection and enter its world
                            Examples: Important_Test
                                      Important_Test/solutions/Solution1
                                      free_sandbox
  --create-test-free[=NAME] Create and enter a one-block Free test save
                            Default name: test_free (a suffix is added if needed)
  -h, --help                Show this help

Headless debug server (no window):
  cargo run --bin oif-debug-http [-- --debug-http=PORT] [--load-save=NAME]
"
    );
}
