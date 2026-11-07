use open_infinifactory::debug_http::standalone::{HeadlessDebugState, run_headless_server};
use open_infinifactory::debug_http::world_ops::{load_headless_catalogs, load_save_into_session};
use open_infinifactory::shared::launch::{
    DEFAULT_DEBUG_HTTP_PORT, LaunchOptions, resolve_launch_save_slot,
};
use open_infinifactory::shared::save::create_test_free_from_single_block;
use std::sync::{Arc, Mutex};

/// 安装存储路径后创建无头会话，避免提前读取默认存档集合。
fn main() {
    let launch = LaunchOptions::from_args();
    if let Err(error) = launch.apply_storage_paths() {
        eprintln!("error: {error}");
        std::process::exit(2);
    }
    if let Err(error) = load_headless_catalogs() {
        eprintln!("failed to load simulation asset catalogs: {error}");
        std::process::exit(1);
    }
    let port = launch.debug_http_port.unwrap_or(DEFAULT_DEBUG_HTTP_PORT);

    let mut state = HeadlessDebugState::new();
    state.with_core(|core| {
        core.log.set_enabled(true);
    });
    let launch_save = if let Some(name) = &launch.create_test_free {
        let Some(slot) = create_test_free_from_single_block(name) else {
            eprintln!("failed to create test Free save `{name}`");
            std::process::exit(1);
        };
        Some(slot.storage_path())
    } else {
        launch.load_save.as_deref().map(|raw| {
            resolve_launch_save_slot(raw)
                .unwrap_or_else(|| {
                    eprintln!("failed to resolve save `{raw}` inside the selected collection");
                    std::process::exit(1);
                })
                .storage_path()
        })
    };
    if let Some(save) = launch_save {
        match state.with_core(|core| load_save_into_session(core, &save)) {
            Ok(load_ms) => {
                state.current_save = Some(save.clone());
                state.last_load_ms = Some(load_ms);
                state
                    .session
                    .log
                    .log(0, format!("loaded save `{save}` in {load_ms:.1}ms"));
            }
            Err(error) => {
                eprintln!("failed to load save `{save}`: {error}");
                std::process::exit(1);
            }
        }
    }

    let state = Arc::new(Mutex::new(state));
    run_headless_server(state, port);
}
