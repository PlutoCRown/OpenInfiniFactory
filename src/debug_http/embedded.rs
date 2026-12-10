use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::ecs::system::SystemParam;
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::PrimaryWindow;
use std::collections::HashSet;
use std::sync::{Mutex, mpsc};

use super::protocol::DebugHttpRequest;
use super::router::Target;
use super::snapshot::{
    builder_label, cursor_target_json, entry_label, perf_stats_json, player_entry_json, position,
    save_status_json, simulation_status_json,
};
use crate::game::player::controller::{FlyCamera, apply_player_save, capture_player_save};
use crate::game::session::{self, PlayingWorldParams};
use crate::game::showcase::StartMenuShowcaseDebugSnapshot;
use crate::game::simulation::stats::SimulationStepStats;
use crate::game::state::{
    BuilderMode, GameMode, PlacementState, SimulationState, SolutionState, WorldEntryMode,
};
use crate::game::systems::perf::PerfStats;
use crate::game::ui::UiNavigation;
use crate::game::world::animation::AnimatedBlock;
use crate::game::world::rendering::{BlockEntity, WindowOutput};
use crate::shared::launch::LaunchOptions;
use crate::shared::save::{SaveKind, SaveSlot, SaveState};
use crate::sim_bridge::{SimulationPresentationState, reset_simulation_presentation};
use oif_sim::SimulationDebugLog;
use serde_json::{Value, json};

/// 已绑定的本地调试端口和等待主线程处理的请求。
#[derive(Resource)]
pub struct DebugHttpBridge {
    receiver: Mutex<mpsc::Receiver<DebugHttpRequest>>,
    pub port: u16,
}

/// 会话状态（合并参数，避免 poll 系统超限）
#[derive(SystemParam)]
pub struct DebugHttpSessionSnapshot<'w, 's> {
    mode: Res<'w, State<GameMode>>,
    builder_mode: Res<'w, BuilderMode>,
    ui_navigation: Res<'w, UiNavigation>,
    save_state: Res<'w, SaveState>,
    solution_state: Res<'w, SolutionState>,
    animated: Query<'w, 's, Entity, With<AnimatedBlock>>,
}

/// 供 HTTP /perf 读取的帧统计（合并参数，避免 poll 系统超限）
#[derive(SystemParam)]
pub struct DebugHttpPerfSnapshot<'w, 's> {
    output: Option<Res<'w, WindowOutput>>,
    gameplay_image: Option<Res<'w, crate::game::cameras::GameplayViewImage>>,
    perf: Res<'w, PerfStats>,
    shadow_map: Res<'w, bevy::light::DirectionalLightShadowMap>,
    diagnostics: Res<'w, DiagnosticsStore>,
    sim_stats: Res<'w, SimulationStepStats>,
    block_entities: Query<'w, 's, Entity, With<BlockEntity>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    frame_receipts: Query<
        'w,
        's,
        &'static crate::game::world::rendering::SceneFrameReady,
        With<crate::game::cameras::GameplayCamera>,
    >,
    post_processing: Query<
        'w,
        's,
        (
            &'static Camera,
            Has<ScreenSpaceAmbientOcclusion>,
            Has<bevy::pbr::ScreenSpaceReflections>,
            Has<Bloom>,
            Has<TemporalAntiAliasing>,
            Has<DepthPrepass>,
            Has<MotionVectorPrepass>,
            Has<NormalPrepass>,
        ),
        With<crate::game::cameras::GameplayCamera>,
    >,
}

/// 嵌入式调试服务只在启动参数指定或玩家主动开启时监听。
pub struct DebugToolsPlugin;

impl Plugin for DebugToolsPlugin {
    /// 命令行和设置页都只在收到请求时启动监听。
    fn build(&self, app: &mut App) {
        app.init_resource::<SimulationDebugLog>();
        if let Some(port) = app
            .world()
            .get_resource::<LaunchOptions>()
            .and_then(|o| o.debug_http_port)
        {
            app.add_systems(Startup, move |mut commands: Commands| {
                commands.queue(start_debug_http_server(port));
            });
        }
        app.add_systems(
            Update,
            poll_debug_http.before(crate::game::systems::simulation_controls::simulation_controls),
        );
    }
}

/// 在主线程串行处理启动请求，绑定失败时允许玩家重试。
pub(crate) fn start_debug_http_server(port: u16) -> impl FnOnce(&mut World) {
    move |world| {
        if world.contains_resource::<DebugHttpBridge>() {
            return;
        }
        let Some(receiver) = super::standalone::listen(port) else {
            return;
        };
        let mut log = world.resource_mut::<SimulationDebugLog>();
        log.set_enabled(true);
        log.log(
            0,
            format!("debug HTTP listening on http://127.0.0.1:{port}"),
        );
        world.insert_resource(DebugHttpBridge {
            receiver: Mutex::new(receiver),
            port,
        });
    }
}

/// 一次借用游戏资源，查询只读访问世界，编辑才触发 ECS 变更检测。
#[derive(SystemParam)]
pub(super) struct Client<'w, 's> {
    pub(super) commands: Commands<'w, 's>,
    session: DebugHttpSessionSnapshot<'w, 's>,
    showcase: StartMenuShowcaseDebugSnapshot<'w, 's>,
    placement: Res<'w, PlacementState>,
    perf_snapshot: DebugHttpPerfSnapshot<'w, 's>,
    pub(super) simulation: ResMut<'w, SimulationState>,
    pub(super) sim_log: ResMut<'w, SimulationDebugLog>,
    presentation: ResMut<'w, SimulationPresentationState>,
    pub(super) playing: PlayingWorldParams<'w, 's>,
    player: Query<'w, 's, (&'static mut Transform, &'static mut FlyCamera), With<FlyCamera>>,
}

/// 在游戏主线程处理所有待响应命令。
fn poll_debug_http(
    bridge: Option<Res<DebugHttpBridge>>,
    debug: Res<crate::game::systems::debug::DebugState>,
    mut client: Client,
) {
    client
        .sim_log
        .set_enabled(debug.enabled || bridge.is_some());
    let Some(bridge) = bridge else { return };
    while let Ok(request) = bridge.receiver.lock().unwrap().try_recv() {
        let body = Target::Embedded(&mut client).route(request.command);
        let _ = request.respond_to.send(body);
    }
}

impl Client<'_, '_> {
    /// 只有进入世界后才能查询或编辑网格。
    pub(super) fn in_world(&self) -> bool {
        *self.session.mode.get() == GameMode::Playing
    }

    /// 获取游戏准星当前指向的格子。
    pub(super) fn cursor(&self) -> Value {
        cursor_target_json(&self.placement, &self.playing.world)
    }

    /// 确认资源和首帧回执都已就绪。
    fn render_ready(&self) -> bool {
        self.playing.render_assets.is_some()
            && self
                .perf_snapshot
                .frame_receipts
                .single()
                .is_ok_and(|frame| frame.is_ready())
    }

    /// 批量放置后清除移动历史、刷新受影响实体并标记脏状态。
    pub(super) fn edited(&mut self, placed: &[IVec3]) {
        let changed: HashSet<_> = placed.iter().copied().collect();
        self.playing.movement_history.clear();
        self.playing.pusher_state.clear();
        self.playing.refresh_edit_changes(&changed);
        self.commands
            .queue(|world: &mut World| world.resource_mut::<SolutionState>().dirty = true);
        if self.simulation.is_active() {
            reset_simulation_presentation(&mut self.presentation);
        }
    }

    /// 游戏端仅在模拟开始时清除上一轮的表现状态。
    pub(super) fn started(&mut self) {
        reset_simulation_presentation(&mut self.presentation);
    }

    /// 游戏端遵循 UI 和渲染时序，无头端不受此限制。
    pub(super) fn check_simulation(&self) -> Result<(), &'static str> {
        let ui = &self.session.ui_navigation;
        if *self.session.builder_mode != BuilderMode::Play {
            Err("switch to Play mode first")
        } else if !ui.active_play() {
            Err("gameplay UI is blocking simulation controls")
        } else if !self.render_ready() {
            Err("world render assets are not ready")
        } else {
            Ok(())
        }
    }

    /// 返回带动画和建造模式的模拟视图。
    pub(super) fn simulation_view(&self) -> Value {
        simulation_status_json(
            &self.simulation,
            *self.session.builder_mode,
            !self.session.animated.is_empty(),
        )
    }

    /// 玩家查询与性能采样取同一个相机的位置。
    fn player_position(&self) -> Option<Vec3> {
        self.player
            .single()
            .ok()
            .map(|(transform, _)| transform.translation)
    }

    /// 主菜单和无玩家场景均不返回玩家条目。
    pub(super) fn player_entry(&self) -> Option<Value> {
        if !self.in_world() {
            return None;
        }
        Some(player_entry_json(self.player_position()?, self.cursor()))
    }

    /// 只向嵌入式状态追加启动场景和实时准星。
    pub(super) fn status(&self) -> Value {
        let session = &self.session;
        let in_world = self.in_world();
        json!({
            "ok": true,
            "mode": "embedded",
            "showcase": self.showcase.capture(),
            "in_world": in_world,
            "game_mode": match session.mode.get() {
                GameMode::StartMenu => "start_menu",
                GameMode::Playing => "playing",
            },
            "builder_mode": builder_label(*session.builder_mode),
            "world_entry": entry_label(session.solution_state.entry),
            "paused": session.ui_navigation.is_paused(),
            "inventory_open": session.ui_navigation.is_inventory_open(),
            "active_play": session.ui_navigation.active_play(),
            "ui_blocks_gameplay": !session.ui_navigation.active_play(),
            "render_ready": in_world && self.render_ready(),
            "save": save_status_json(&session.save_state, &session.solution_state),
            "simulation": self.simulation_view(),
            "cursor": in_world.then(|| self.cursor()),
        })
    }

    /// 记录当前帧的实际后处理组件，避免只读取配置值。
    pub(super) fn perf(&self) -> Value {
        let perf = &self.perf_snapshot;
        let fps = perf
            .diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FPS)
            .and_then(|fps| fps.smoothed())
            .unwrap_or(0.0);
        let mut snapshot = perf_stats_json(
            fps,
            &perf.perf,
            &perf.sim_stats,
            *self.session.builder_mode,
            &self.simulation,
            self.playing.world.blocks().len(),
            perf.block_entities.iter().len(),
            self.player_position(),
            perf.windows.single().ok(),
        );
        snapshot["post_processing"] = perf
            .post_processing
            .single()
            .ok()
            .map(|(camera, ssao, ssr, bloom, taa, depth, motion, normal)| {
                json!({
                    "camera_active": camera.is_active,
                    "render_size": camera.physical_viewport_size().map(|size| size.to_array()),
                    "shadow_map_size": perf.shadow_map.size,
                    "ssao": ssao, "ssr": ssr, "bloom": bloom, "taa": taa,
                    "depth_prepass": depth, "motion_prepass": motion, "normal_prepass": normal,
                })
            })
            .unwrap_or_default();
        snapshot
    }

    /// 截图写入临时目录，响应仅表示截取请求已排队。
    pub(super) fn screenshot(&mut self, target: &str) -> Result<Value, &'static str> {
        let target = target.to_ascii_lowercase();
        let screenshot = match target.as_str() {
            "window" => {
                if !self
                    .perf_snapshot
                    .output
                    .as_ref()
                    .is_some_and(|window| window.available())
                {
                    return Err(
                        "window output unavailable; bring the game to the foreground or use target=gameplay",
                    );
                }
                Screenshot::primary_window()
            }
            "gameplay" => Screenshot::image(
                self.perf_snapshot
                    .gameplay_image
                    .as_ref()
                    .ok_or("gameplay view is not available")?
                    .0
                    .clone(),
            ),
            "showcase" => Screenshot::image(
                self.showcase
                    .showcase
                    .as_ref()
                    .ok_or("startup showcase is not available")?
                    .view
                    .clone(),
            ),
            _ => return Err("screenshot target must be `window`, `gameplay` or `showcase`"),
        };
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "open-infinifactory-{target}-{}-{id}.png",
            std::process::id()
        ));
        let response = json!({ "queued": true, "path": path.to_string_lossy(), "target": target });
        self.commands.spawn(screenshot).observe(save_to_disk(path));
        Ok(response)
    }

    /// 按存档类型请求进入游戏，已在世界内时拒绝替换。
    pub(super) fn enter(&mut self, name: &str) -> Result<Value, String> {
        if self.in_world() {
            return Err("already in world; exit first".into());
        }
        let slot = SaveSlot::from_storage_path(name)
            .ok_or_else(|| format!("invalid save path `{name}`"))?;
        let entry = match slot.kind() {
            SaveKind::Puzzle => WorldEntryMode::EditPuzzle,
            SaveKind::Solution => WorldEntryMode::PlaySolution,
            SaveKind::Free => WorldEntryMode::Free,
        };
        session::load_world(&mut self.commands, slot, entry);
        Ok(json!({ "queued": true, "save": name, "entry": entry_label(entry) }))
    }

    /// 目标格中心优先于手动角度，与目标重合时保持当前视角。
    pub(super) fn teleport(
        &mut self,
        pos: Vec3,
        yaw: Option<f32>,
        pitch: Option<f32>,
        look_at: Option<(f32, f32, f32)>,
    ) -> Result<Value, &'static str> {
        let (mut transform, mut camera) = self
            .player
            .single_mut()
            .map_err(|_| "player entity not found")?;
        let mut save = capture_player_save(&camera, &transform);
        [save.x, save.y, save.z] = pos.to_array();
        if let Some(target) = look_at {
            let dir = (Vec3::from(target) + Vec3::splat(0.5) - pos).normalize_or_zero();
            if dir != Vec3::ZERO {
                save.yaw = (-dir.x).atan2(-dir.z);
                save.pitch = dir.y.asin().clamp(-1.54, 1.54);
            }
        } else {
            save.yaw = yaw.unwrap_or(save.yaw);
            save.pitch = pitch.unwrap_or(save.pitch);
        }
        apply_player_save(&mut camera, &mut transform, &save);
        Ok(json!({ "position": position(pos.to_array()), "yaw": save.yaw, "pitch": save.pitch }))
    }
}
