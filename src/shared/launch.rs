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
        Self::from_arg_iter(std::env::args().skip(1))
    }

    /// 从指定参数序列解析选项，供命令行和不启动游戏的测试共用。
    fn from_arg_iter(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut args = args.into_iter().peekable();

        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--help" | "-h" => {
                    print_launch_help();
                    std::process::exit(0);
                }
                "--debug-http" => {
                    options.debug_http_port = Some(DEFAULT_DEBUG_HTTP_PORT);
                }
                "--benchmark-render" => {
                    options.benchmark_render = true;
                }
                "--benchmark-no-taa" => {
                    options.benchmark_no_taa = true;
                }
                "--benchmark-no-bloom" => {
                    options.benchmark_no_bloom = true;
                }
                "--debug-http-port" => {
                    let Some(value) = args.next() else {
                        eprintln!("error: --debug-http-port requires a port number");
                        print_launch_help();
                        std::process::exit(2);
                    };
                    options.debug_http_port = Some(parse_port(&value));
                }
                value if value.starts_with("--debug-http=") => {
                    let port = value.trim_start_matches("--debug-http=");
                    options.debug_http_port = Some(parse_port(port));
                }
                "--load-save" => {
                    let Some(value) = args.next() else {
                        eprintln!("error: --load-save requires a save path");
                        print_launch_help();
                        std::process::exit(2);
                    };
                    options.load_save = Some(value);
                }
                value if value.starts_with("--load-save=") => {
                    options.load_save = Some(value.trim_start_matches("--load-save=").into());
                }
                "--saves-dir" => {
                    let Some(value) = args.next_if(|value| !value.starts_with('-')) else {
                        eprintln!("error: --saves-dir requires a directory path");
                        print_launch_help();
                        std::process::exit(2);
                    };
                    options.saves_dir = Some(PathBuf::from(value));
                }
                value if value.starts_with("--saves-dir=") => {
                    options.saves_dir =
                        Some(PathBuf::from(value.trim_start_matches("--saves-dir=")));
                }
                "--create-test-free" => {
                    let name = args
                        .next_if(|value| !value.starts_with('-'))
                        .unwrap_or_else(|| "test_free".to_string());
                    options.create_test_free = Some(name);
                }
                value if value.starts_with("--create-test-free=") => {
                    let name = value.trim_start_matches("--create-test-free=");
                    if name.trim().is_empty() {
                        eprintln!("error: --create-test-free requires a save name");
                        print_launch_help();
                        std::process::exit(2);
                    }
                    options.create_test_free = Some(name.into());
                }
                "--config" => {
                    let Some(value) = args.next() else {
                        eprintln!("error: --config requires a file path");
                        print_launch_help();
                        std::process::exit(2);
                    };
                    options.config_path = Some(PathBuf::from(value));
                }
                value if value.starts_with("--config=") => {
                    options.config_path =
                        Some(PathBuf::from(value.trim_start_matches("--config=")));
                }
                "--language" => {
                    let Some(value) = args.next() else {
                        eprintln!("error: --language requires en or zh-CN");
                        print_launch_help();
                        std::process::exit(2);
                    };
                    options.language = Some(parse_language(&value));
                }
                value if value.starts_with("--language=") => {
                    options.language =
                        Some(parse_language(value.trim_start_matches("--language=")));
                }
                "--touch" | "--virtual-remote" => {
                    options.force_touch = true;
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

    /// 是否需要启动嵌入式调试 HTTP。
    pub fn debug_http_enabled(&self) -> bool {
        self.debug_http_port.is_some()
    }
}

/// 把 `--load-save` 参数解析成存档槽位（相对路径或绝对路径均可）
pub fn resolve_launch_save_slot(raw: &str) -> Option<SaveSlot> {
    let normalized = normalize_save_arg(raw)?;
    let slot = SaveSlot::from_storage_path(&normalized)?;
    persistent_storage::save_exists(&slot.storage_path()).then_some(slot)
}

/// 将文件系统路径归一化为所选存档根目录内的逻辑槽位。
fn normalize_save_arg(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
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
            path.canonicalize()
                .ok()
                .and_then(|canon| {
                    canon
                        .strip_prefix(&saves)
                        .ok()
                        .map(|rest| rest.to_path_buf())
                })
                .or_else(|| {
                    path.strip_prefix(&saves)
                        .ok()
                        .map(|rest| rest.to_path_buf())
                })?
                .to_string_lossy()
                .into_owned()
        }
    } else {
        trimmed
            .trim_start_matches("./")
            .strip_prefix("saves/")
            .unwrap_or(trimmed.trim_start_matches("./"))
            .to_string()
    };
    let relative = relative.replace('\\', "/");
    let relative = relative.trim_end_matches('/');
    if relative
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return None;
    }
    Some(relative.to_string())
}

/// 校验调试服务端口，无效参数在启动前退出。
fn parse_port(value: &str) -> u16 {
    match value.parse::<u16>() {
        Ok(port) if port > 0 => port,
        _ => {
            eprintln!("error: invalid debug HTTP port `{value}`");
            print_launch_help();
            std::process::exit(2);
        }
    }
}

/// 解析启动时的语言覆盖。
fn parse_language(value: &str) -> Language {
    match value.trim().to_ascii_lowercase().as_str() {
        "en" | "english" => Language::English,
        "zh" | "zh-cn" | "zh_cn" | "chinese" | "cn" => Language::ChineseSimplified,
        _ => {
            eprintln!("error: invalid language `{value}` (use en or zh-CN)");
            print_launch_help();
            std::process::exit(2);
        }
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

/// 启动参数和逻辑槽位校验，不访问窗口或 GPU。
#[cfg(test)]
mod tests {
    use super::*;

    /// 渲染归因参数只随基准模式生效，且独立组合、不依赖参数顺序。
    #[test]
    fn benchmark_effect_overrides_require_render_benchmark() {
        let defaults = LaunchOptions::default();
        assert!(!defaults.benchmark_no_taa);
        assert!(!defaults.benchmark_no_bloom);
        for (args, taa, bloom) in [
            (vec![], false, false),
            (vec!["--benchmark-render"], false, false),
            (vec!["--benchmark-no-taa"], false, false),
            (vec!["--benchmark-no-bloom"], false, false),
            (
                vec!["--benchmark-no-taa", "--benchmark-no-bloom"],
                false,
                false,
            ),
            (
                vec!["--benchmark-render", "--benchmark-no-taa"],
                true,
                false,
            ),
            (
                vec!["--benchmark-no-bloom", "--benchmark-render"],
                false,
                true,
            ),
            (
                vec![
                    "--benchmark-no-taa",
                    "--benchmark-render",
                    "--benchmark-no-bloom",
                ],
                true,
                true,
            ),
            (
                vec![
                    "--benchmark-no-bloom",
                    "--benchmark-no-taa",
                    "--benchmark-render",
                ],
                true,
                true,
            ),
        ] {
            let options = LaunchOptions::from_arg_iter(args.into_iter().map(String::from));
            assert_eq!(options.benchmark_no_taa, taa);
            assert_eq!(options.benchmark_no_bloom, bloom);
        }
    }

    /// 普通启动默认节能，只有显式性能参数才启用连续渲染且不吞掉其它选项。
    #[test]
    fn benchmark_render_is_opt_in_and_composes_with_launch_overrides() {
        assert!(!LaunchOptions::default().benchmark_render);
        assert!(!LaunchOptions::from_arg_iter(Vec::new()).benchmark_render);
        let ordinary = LaunchOptions::from_arg_iter(
            [
                "--debug-http",
                "--saves-dir=e2e/saves",
                "--load-save=falling",
            ]
            .into_iter()
            .map(String::from),
        );
        assert!(!ordinary.benchmark_render);

        for args in [
            vec![
                "--benchmark-render",
                "--debug-http=9876",
                "--saves-dir=e2e/saves",
                "--load-save=falling",
                "--config=benchmark.ron",
                "--language=en",
            ],
            vec![
                "--debug-http-port",
                "9876",
                "--saves-dir",
                "e2e/saves",
                "--load-save",
                "falling",
                "--config",
                "benchmark.ron",
                "--language",
                "en",
                "--benchmark-render",
            ],
        ] {
            let options = LaunchOptions::from_arg_iter(args.into_iter().map(String::from));
            assert!(options.benchmark_render);
            assert_eq!(options.debug_http_port, Some(9876));
            assert_eq!(options.saves_dir, Some(PathBuf::from("e2e/saves")));
            assert_eq!(options.load_save.as_deref(), Some("falling"));
            assert_eq!(options.config_path, Some(PathBuf::from("benchmark.ron")));
            assert_eq!(options.language, Some(Language::English));
        }
    }

    /// 性能开关不被可选测试存档名吸收，参数重复也不会改变其它启动意图。
    #[test]
    fn benchmark_render_stays_independent_of_optional_test_save_names() {
        for args in [
            vec!["--create-test-free", "--benchmark-render", "--debug-http"],
            vec![
                "--benchmark-render",
                "--create-test-free",
                "--debug-http",
                "--benchmark-render",
            ],
        ] {
            let options = LaunchOptions::from_arg_iter(args.into_iter().map(String::from));
            assert!(options.benchmark_render);
            assert_eq!(options.create_test_free.as_deref(), Some("test_free"));
            assert_eq!(options.debug_http_port, Some(DEFAULT_DEBUG_HTTP_PORT));
            assert!(options.load_save.is_none());
            assert!(options.saves_dir.is_none());
        }
        let named = LaunchOptions::from_arg_iter(
            [
                "--create-test-free",
                "benchmark_probe",
                "--benchmark-render",
            ]
            .into_iter()
            .map(String::from),
        );
        assert!(named.benchmark_render);
        assert_eq!(named.create_test_free.as_deref(), Some("benchmark_probe"));
    }

    /// 两种目录参数写法都可与配置覆盖、直接加载及调试服务组合。
    #[test]
    fn save_collection_arguments_compose_with_direct_loading() {
        for args in [
            vec![
                "--saves-dir=e2e/saves",
                "--load-save=falling",
                "--config=/tmp/test.ron",
            ],
            vec![
                "--saves-dir",
                "e2e/saves",
                "--load-save",
                "falling",
                "--config",
                "/tmp/test.ron",
            ],
        ] {
            let options = LaunchOptions::from_arg_iter(args.into_iter().map(String::from));
            assert_eq!(options.saves_dir, Some(PathBuf::from("e2e/saves")));
            assert_eq!(options.load_save.as_deref(), Some("falling"));
            assert_eq!(options.config_path, Some(PathBuf::from("/tmp/test.ron")));
        }
        assert!(LaunchOptions::from_arg_iter(Vec::new()).saves_dir.is_none());
    }

    /// 拒绝逃出集合和空槽位，允许尾斜杠与标准解法层级。
    #[test]
    fn save_paths_stay_inside_the_collection() {
        for path in ["", "../other", "world/../other", "world//solutions/a"] {
            assert!(normalize_save_arg(path).is_none(), "{path}");
        }
        assert_eq!(normalize_save_arg("./world/"), Some("world".into()));
        assert_eq!(
            normalize_save_arg("world/solutions/a"),
            Some("world/solutions/a".into())
        );
    }
}
