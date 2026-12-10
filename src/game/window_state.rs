//! 桌面窗口状态：创建前恢复，调整后延迟保存，退出时保证最后一次修改落盘。

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::{
    Monitor, MonitorSelection, PrimaryMonitor, PrimaryWindow, WindowMode, WindowPosition,
};
use bevy::winit::WINIT_WINDOWS;

use crate::shared::config::{ConfigWindowMode, GameConfig, WindowState, load_config, save_config};
use crate::shared::persistent_storage::flush_persist_queue;

/// 窗口停止调整后再保存，避免拖动和缩放时频繁写盘。
const SAVE_DELAY_SECONDS: f64 = 0.35;

/// 桌面窗口恢复与持久化插件，在原生窗口创建前安装。
pub(super) struct WindowStatePlugin;

/// 合并连续窗口变更，并等待启动时的最大化请求完成。
#[derive(Resource, Default)]
struct WindowStatePersistence {
    changed_at: Option<f64>,
    awaiting_maximize: bool,
}

impl Plugin for WindowStatePlugin {
    /// 从配置恢复初始窗口，并注册屏幕校正、状态采样和延迟保存。
    fn build(&self, app: &mut App) {
        let world = app.world_mut();
        let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
        let awaiting_maximize = windows
            .single_mut(world)
            .is_ok_and(|mut window| restore_window(&mut window, &load_config()));
        app.insert_resource(WindowStatePersistence {
            awaiting_maximize,
            ..default()
        })
        .add_systems(Startup, keep_restored_window_visible)
        .add_systems(First, remember_window_state)
        .add_systems(
            Last,
            persist_window_state
                .in_set(bevy::app::OnAppExitSystems)
                .before(flush_persist_queue),
        );
    }
}

/// 恢复普通窗口几何与窗口模式，最大化请求交给窗口后端处理。
fn restore_window(window: &mut Window, config: &GameConfig) -> bool {
    window.mode = match config.window_mode {
        ConfigWindowMode::Windowed => WindowMode::Windowed,
        ConfigWindowMode::Borderless => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
    };
    let Some(state) = config.window_state else {
        return false;
    };
    window.resolution.set(state.width, state.height);
    if let Some(position) = state.position {
        window.position = WindowPosition::At(position.into());
    }
    if window.mode != WindowMode::Windowed {
        return false;
    }
    window.set_maximized(state.maximized);
    state.maximized
}

/// 显示器布局变化后，把窗口尺寸和位置校正到现有屏幕范围内。
fn keep_restored_window_visible(
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    monitors: Query<(&Monitor, Has<PrimaryMonitor>)>,
) {
    if window.mode != WindowMode::Windowed {
        return;
    }
    // 优先选包含原位置的屏幕，其次选主屏，否则取枚举到的首屏。
    let Some((monitor, _)) = monitors.iter().min_by_key(|(monitor, primary)| {
        if let WindowPosition::At(position) = window.position {
            let offset = position.as_i64vec2() - monitor.physical_position.as_i64vec2();
            if offset.cmpge(bevy::math::I64Vec2::ZERO).all()
                && offset.cmplt(monitor.physical_size().as_i64vec2()).all()
            {
                return 0;
            }
        }
        if *primary { 1 } else { 2 }
    }) else {
        return;
    };
    // 保留逻辑像素边距，为标题栏和系统边框留出空间。
    let scale = monitor.scale_factor as f32;
    let available = (monitor.physical_size().as_vec2() / scale - Vec2::splat(40.0)).max(Vec2::ONE);
    let size = window.size().min(available);
    window.resolution.set(size.x, size.y);
    if let WindowPosition::At(position) = window.position {
        let min = monitor.physical_position.as_vec2() + Vec2::splat(20.0 * scale);
        let max = (monitor.physical_position.as_vec2() + monitor.physical_size().as_vec2()
            - (size + Vec2::splat(20.0)) * scale)
            .max(min);
        window.position = WindowPosition::At(position.as_vec2().clamp(min, max).as_ivec2());
    }
}

/// 从原生后端读取最大化、最小化及窗口外框位置，避免窗口状态过渡污染配置。
fn remember_window_state(
    time: Res<Time<Real>>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    _main_thread: NonSendMarker,
    mut config: ResMut<GameConfig>,
    mut persistence: ResMut<WindowStatePersistence>,
) {
    let (entity, window) = window.into_inner();
    let now = time.elapsed_secs_f64();
    let next = WINIT_WINDOWS.with_borrow(|windows| {
        let native = windows.get_window(entity)?;
        let maximized = native.is_maximized();
        if persistence.awaiting_maximize {
            if !maximized && now < 2.0 {
                return None;
            }
            persistence.awaiting_maximize = false;
        }
        // 模式切换时后端和 Bevy 可能相差一帧，全屏期间保留窗口几何。
        if window.mode != WindowMode::Windowed
            || native.fullscreen().is_some()
            || native.is_minimized().unwrap_or(false)
        {
            return None;
        }
        let size = native.inner_size().to_logical::<f32>(native.scale_factor());
        // 使用 Bevy 的分辨率换算规则，避免高 DPI 下配置在相邻尺寸之间反复变化。
        let mut resolution = window.resolution.clone();
        resolution.set(size.width, size.height);
        let size = resolution.size();
        if size.min_element() < 1.0 {
            return None;
        }
        let mut state = config.window_state.unwrap_or(WindowState {
            width: 1280.0,
            height: 720.0,
            position: None,
            maximized: false,
        });
        state.maximized = maximized;
        if !maximized {
            state.width = size.x;
            state.height = size.y;
            state.position = match native.outer_position() {
                Ok(p) => Some([p.x, p.y]),
                Err(_) => match window.position {
                    WindowPosition::At(p) => Some(p.to_array()),
                    _ => state.position,
                },
            };
        }
        Some(state)
    });
    if next.is_some() && config.window_state != next {
        config.window_state = next;
        persistence.changed_at = Some(now);
    }
}

/// 合并拖动缩放期间的写入，退出时立即提交尚未保存的窗口配置。
fn persist_window_state(
    time: Res<Time<Real>>,
    config: Res<GameConfig>,
    mut persistence: ResMut<WindowStatePersistence>,
    mut exit: MessageReader<AppExit>,
) {
    let exiting = exit.read().next().is_some();
    if let Some(changed_at) = persistence.changed_at
        && (exiting || time.elapsed_secs_f64() - changed_at >= SAVE_DELAY_SECONDS)
    {
        save_config(&config);
        persistence.changed_at = None;
    }
}
