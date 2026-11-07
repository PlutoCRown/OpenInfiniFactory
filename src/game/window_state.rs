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
    dirty: bool,
    changed_at: f64,
    awaiting_maximize: bool,
}

impl Plugin for WindowStatePlugin {
    /// 从配置恢复初始窗口，并注册屏幕校正、状态采样和延迟保存。
    fn build(&self, app: &mut App) {
        let mut awaiting_maximize = false;
        let world = app.world_mut();
        let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
        if let Ok(mut window) = windows.single_mut(world) {
            let config = load_config();
            restore_window(&mut window, &config);
            awaiting_maximize = config.window_mode == ConfigWindowMode::Windowed
                && config.window_state.is_some_and(|state| state.maximized);
        }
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
fn restore_window(window: &mut Window, config: &GameConfig) {
    if let Some(state) = config.window_state {
        window.resolution.set(state.width, state.height);
        if let Some([x, y]) = state.position {
            window.position = WindowPosition::At(IVec2::new(x, y));
        }
        if config.window_mode == ConfigWindowMode::Windowed {
            window.set_maximized(state.maximized);
        }
    }
    window.mode = match config.window_mode {
        ConfigWindowMode::Windowed => WindowMode::Windowed,
        ConfigWindowMode::Borderless => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
    };
}

/// 显示器布局变化后，把窗口尺寸和位置校正到现有屏幕范围内。
fn keep_restored_window_visible(
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    monitors: Query<(&Monitor, Has<PrimaryMonitor>)>,
) {
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    if window.mode != WindowMode::Windowed {
        return;
    }
    let position = match window.position {
        WindowPosition::At(position) => Some(position),
        _ => None,
    };
    let monitor = monitors
        .iter()
        .find(|(monitor, _)| {
            position.is_some_and(|position| {
                let offset = position.as_i64vec2() - monitor.physical_position.as_i64vec2();
                offset.x >= 0
                    && offset.y >= 0
                    && offset.x < i64::from(monitor.physical_width)
                    && offset.y < i64::from(monitor.physical_height)
            })
        })
        .or_else(|| monitors.iter().find(|(_, primary)| *primary))
        .or_else(|| monitors.iter().next());
    let Some((monitor, _)) = monitor else {
        return;
    };
    fit_window_to_monitor(&mut window, monitor);
}

/// 按显示器缩放限制逻辑尺寸，并保留可见的窗口位置及标题栏空间。
fn fit_window_to_monitor(window: &mut Window, monitor: &Monitor) {
    let scale = monitor.scale_factor as f32;
    let available = (monitor.physical_size().as_vec2() / scale - Vec2::splat(40.0)).max(Vec2::ONE);
    let size = Vec2::new(window.width(), window.height()).min(available);
    window.resolution.set(size.x, size.y);
    if let WindowPosition::At(position) = window.position {
        let min = monitor.physical_position.as_vec2() + Vec2::splat(20.0 * scale);
        let max = (monitor.physical_position.as_vec2() + monitor.physical_size().as_vec2()
            - (size + Vec2::splat(20.0)) * scale)
            .max(min);
        window.position = WindowPosition::At(position.as_vec2().clamp(min, max).as_ivec2());
    }
}

/// 记录普通窗口几何；全屏、最小化或最大化时保留原来的普通窗口尺寸。
fn capture_window_state(
    window: &Window,
    previous: Option<WindowState>,
    maximized: bool,
    minimized: bool,
) -> Option<WindowState> {
    if window.mode != WindowMode::Windowed
        || minimized
        || window.width() < 1.0
        || window.height() < 1.0
    {
        return previous;
    }
    let mut state = previous.unwrap_or(WindowState {
        width: 1280.0,
        height: 720.0,
        position: None,
        maximized: false,
    });
    state.maximized = maximized;
    if !maximized {
        state.width = window.width();
        state.height = window.height();
        if let WindowPosition::At(position) = window.position {
            state.position = Some(position.to_array());
        }
    }
    Some(state)
}

/// 从原生后端读取最大化、最小化及窗口外框位置，避免窗口状态过渡污染配置。
fn remember_window_state(
    time: Res<Time<Real>>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    _main_thread: NonSendMarker,
    mut config: ResMut<GameConfig>,
    mut persistence: ResMut<WindowStatePersistence>,
) {
    let Ok((entity, window)) = windows.single() else {
        return;
    };
    let sample = WINIT_WINDOWS.with_borrow(|windows| {
        let native = windows.get_window(entity)?;
        Some((
            native.is_maximized(),
            native.is_minimized().unwrap_or(false),
            native.fullscreen().is_some(),
            native.inner_size().to_logical::<f32>(native.scale_factor()),
            native.outer_position().ok(),
        ))
    });
    let Some((maximized, minimized, fullscreen, size, position)) = sample else {
        return;
    };
    if persistence.awaiting_maximize {
        if !maximized && time.elapsed_secs_f64() < 2.0 {
            return;
        }
        persistence.awaiting_maximize = false;
    }
    // 模式切换时 Bevy 与原生窗口可能相差一帧，两侧都确认已回到普通窗口。
    if fullscreen {
        return;
    }
    let mut observed = window.clone();
    observed.resolution.set(size.width, size.height);
    if let Some(position) = position {
        observed.position = WindowPosition::At(IVec2::new(position.x, position.y));
    }
    let next = capture_window_state(&observed, config.window_state, maximized, minimized);
    if config.window_state != next {
        config.window_state = next;
        persistence.dirty = true;
        persistence.changed_at = time.elapsed_secs_f64();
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
    if persistence.dirty
        && (exiting || time.elapsed_secs_f64() - persistence.changed_at >= SAVE_DELAY_SECONDS)
    {
        save_config(&config);
        persistence.dirty = false;
    }
}

/// 验证窗口恢复、状态切换和显示器变化的行为。
#[cfg(test)]
mod tests {
    use bevy::ecs::schedule::ScheduleLabel;

    use super::*;

    /// 窗口状态保存必须在退出消息生成后、存储刷盘前执行，调度图不能形成循环。
    #[test]
    fn persistence_schedules_initialize_without_native_window() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::window::WindowPlugin {
                primary_window: None,
                ..default()
            },
            WindowStatePlugin,
            crate::shared::persistent_storage::StoragePlugin,
        ))
        .init_resource::<GameConfig>();
        for label in [First.intern(), Last.intern()] {
            app.world_mut().schedule_scope(label, |world, schedule| {
                schedule.initialize(world).unwrap();
            });
        }
    }

    /// 普通窗口移动和缩放后，配置序列化再读取仍能恢复相同几何。
    #[test]
    fn geometry_survives_config_round_trip() {
        let window = Window {
            resolution: (960, 640).into(),
            position: WindowPosition::At(IVec2::new(-1500, 120)),
            ..default()
        };
        let config = GameConfig {
            window_state: capture_window_state(&window, None, false, false),
            ..default()
        };
        let serialized = ron::to_string(&config).unwrap();
        let loaded = ron::from_str::<GameConfig>(&serialized)
            .unwrap()
            .normalized();
        let mut restored = Window::default();
        restore_window(&mut restored, &loaded);
        assert_eq!(restored.width(), 960.0);
        assert_eq!(restored.height(), 640.0);
        assert_eq!(restored.position, window.position);
    }

    /// 最大化只更新状态，最小化和全屏不覆盖普通窗口几何。
    #[test]
    fn window_modes_preserve_normal_geometry() {
        let saved = WindowState {
            width: 960.0,
            height: 640.0,
            position: Some([120, 80]),
            maximized: false,
        };
        let mut window = Window {
            resolution: (1920, 1080).into(),
            position: WindowPosition::At(IVec2::ZERO),
            ..default()
        };
        let maximized = capture_window_state(&window, Some(saved), true, false).unwrap();
        assert_eq!(
            maximized,
            WindowState {
                maximized: true,
                ..saved
            }
        );
        assert_eq!(
            capture_window_state(&window, Some(saved), false, true),
            Some(saved)
        );
        window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Primary);
        assert_eq!(
            capture_window_state(&window, Some(saved), false, false),
            Some(saved)
        );
        let config = GameConfig {
            window_state: Some(maximized),
            ..default()
        };
        restore_window(&mut window, &config);
        assert_eq!(window.width(), saved.width);
        assert_eq!(window.height(), saved.height);
        assert_eq!(window.internal.take_maximize_request(), Some(true));
    }

    /// 不可用的窗口尺寸会被丢弃，避免启动时创建零尺寸或非有限尺寸窗口。
    #[test]
    fn invalid_saved_sizes_are_discarded() {
        for width in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let config = GameConfig {
                window_state: Some(WindowState {
                    width,
                    height: 720.0,
                    position: None,
                    maximized: false,
                }),
                ..default()
            }
            .normalized();
            assert!(config.window_state.is_none());
        }
    }

    /// 拔掉原显示器后，超大窗口及屏幕外位置会按新显示器的 DPI 校正。
    #[test]
    fn geometry_fits_changed_monitor_layout_and_scale() {
        let monitor = Monitor {
            name: None,
            physical_width: 1920,
            physical_height: 1080,
            physical_position: IVec2::new(-1920, 0),
            refresh_rate_millihertz: None,
            scale_factor: 2.0,
            video_modes: Vec::new(),
        };
        let mut window = Window {
            resolution: (2560, 1440).into(),
            position: WindowPosition::At(IVec2::new(4000, 2000)),
            ..default()
        };
        fit_window_to_monitor(&mut window, &monitor);
        assert_eq!(window.width(), 920.0);
        assert_eq!(window.height(), 500.0);
        assert_eq!(window.position, WindowPosition::At(IVec2::new(-1880, 40)));
    }
}
