use crate::game::systems::perf::PerfStats;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use std::fmt::Write;

use crate::game::player::controller::{FlyCamera, player_collision_box};
use crate::game::simulation::stats::SimulationStepStats;
use crate::game::state::{BuilderMode, SimulationState};
use crate::game::systems::gameplay::EditBatchTiming;
use crate::game::ui::core::host::PlayingUiRootEntity;
use crate::game::ui::{PendingKeyBind, UiNavigation};
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::BlockEntity;
use crate::shared::config::GameConfig;

/// 记录面板和结构调试开关。
#[derive(Resource, Default)]
pub struct DebugState {
    pub enabled: bool,
    /// P 键：仅高亮鼠标指向的工厂结构活动/固定状态
    pub factory_activity: bool,
}

/// 调试面板使用独立字体。
#[derive(Resource, Clone)]
pub struct DebugFont(pub Handle<Font>);

/// 避免全局字体更新覆盖调试文字。
#[derive(Component)]
pub struct DebugText;

/// 载入调试用内嵌字体。
pub fn load_debug_font(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font = Font::from_bytes(bevy::text::DEFAULT_FONT_DATA.to_vec());
    commands.insert_resource(DebugFont(fonts.add(font)));
}

/// 在当前游玩根节点下创建调试面板。
pub fn setup_debug_ui(
    mut commands: Commands,
    debug_font: Res<DebugFont>,
    ui_navigation_root: Res<PlayingUiRootEntity>,
) {
    // 挂在 PlayingUiRoot 下，由 PlayingUiCamera 渲染；独立根节点在菜单相机关闭后不会显示
    commands.spawn((
        ChildOf(ui_navigation_root.0),
        Text::default(),
        TextFont {
            font: debug_font.0.clone().into(),
            font_size: FontSize::Px(16.0),
            ..default()
        },
        TextColor(Color::srgb(0.95, 1.0, 0.72)),
        TextLayout::no_wrap(),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(18.0),
            top: Val::Px(14.0),
            width: Val::Px(430.0),
            display: Display::None,
            ..default()
        },
        GlobalZIndex(25_000),
        Pickable::IGNORE,
        DebugText,
    ));
}

/// 输入框和键位绑定未占用按键时处理调试快捷键。
pub fn toggle_debug(
    keys: Res<ButtonInput<KeyCode>>,
    config: Res<GameConfig>,
    pending_key_bind: Res<PendingKeyBind>,
    navigation: Res<UiNavigation>,
    mut debug: ResMut<DebugState>,
) {
    if pending_key_bind.0.is_some() || navigation.prompt_open() {
        return;
    }
    if keys.just_pressed(config.key_bindings.debug.key_code()) {
        debug.enabled = !debug.enabled;
    }
    if keys.just_pressed(config.key_bindings.debug_structure.key_code()) {
        debug.factory_activity = !debug.factory_activity;
    }
}

/// 首个有效采样出现时才写小节标题，空的编辑计时不占行。
fn write_timings(
    out: &mut String,
    title: &str,
    samples: impl IntoIterator<Item = (&'static str, f64)>,
) {
    for (i, (label, ms)) in samples.into_iter().enumerate() {
        if i == 0 {
            let _ = write!(out, "\n\n{title} (last)");
        }
        let _ = write!(out, "\n  {label}: {ms:>5.2} ms");
    }
}

/// 按限频策略刷新模拟和调度耗时。
pub fn update_debug_ui(
    debug: Res<DebugState>,
    perf: Res<PerfStats>,
    diagnostics: Res<DiagnosticsStore>,
    world: Res<WorldBlocks>,
    builder_mode: Res<BuilderMode>,
    simulation: Res<SimulationState>,
    sim_stats: Res<SimulationStepStats>,
    edit_timing: Res<EditBatchTiming>,
    player: Query<&Transform, With<FlyCamera>>,
    block_entities: Query<Entity, With<BlockEntity>>,
    panel: Single<(&mut Text, &mut Node), With<DebugText>>,
    mut refresh_at: Local<Option<Instant>>,
    mut buffer: Local<String>,
) {
    let (mut text, mut style) = panel.into_inner();
    let display = if debug.enabled {
        Display::Flex
    } else {
        Display::None
    };
    if style.display != display {
        style.display = display;
    }
    if !debug.enabled {
        return;
    }

    // 调试字每帧改都会逼 UI 重新排版；限到约 10Hz
    let now = Instant::now();
    if refresh_at.is_some_and(|at| now.duration_since(at).as_millis() < 100) {
        return;
    }
    *refresh_at = Some(now);

    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|fps| fps.smoothed())
        .unwrap_or(0.0);

    let player_pos = player
        .single()
        .map(|transform| transform.translation)
        .unwrap_or(Vec3::ZERO);

    let next = &mut *buffer;
    next.clear();
    let _ = writeln!(
        next,
        "Debug\nFPS: {fps:>4.0}\nFrame: {:>5.2} ms\nMain: {:>5.2} ms",
        perf.frame_ms(),
        perf.main_ms()
    );
    perf.write_scope_section(next);
    let render = perf.render_other_ms();
    let gap = perf.render_gap_ms();
    let _ = write!(
        next,
        "\n  Schedule/Untracked: {:>8.2} us\nRender/Engine: {render:>5.2} ms\n  Frame Gap: {gap:>5.2} ms\n  Timing Remainder: {:>5.2} ms",
        perf.main_other_ms() * 1000.0,
        (render - gap).max(0.0)
    );

    if *builder_mode == BuilderMode::Play && simulation.is_active() && sim_stats.has_sample {
        write_timings(
            next,
            "Sim Turn",
            [
                ("Total", sim_stats.total_ms),
                ("Prep", sim_stats.prep_ms),
                ("Deform Prep", sim_stats.deform_prepare_ms),
                ("Gravity", sim_stats.gravity_ms),
                ("Signals", sim_stats.signal_ms),
                ("Markers A", sim_stats.marker_before_move_ms),
                ("Mark Move", sim_stats.movement_mark_ms),
                ("Exec Move", sim_stats.movement_execute_ms),
                ("Markers B", sim_stats.marker_after_move_ms),
                ("Behavior", sim_stats.behavior_ms),
                ("Signals End", sim_stats.signal_refresh_ms),
                ("Rebuild", sim_stats.render_rebuild_ms),
                ("  Anim", sim_stats.render_anim_ms),
                ("  Teleport", sim_stats.render_teleport_ms),
                ("  Collect", sim_stats.render_collect_ms),
                ("  Refresh", sim_stats.render_refresh_ms),
                ("  Scene", sim_stats.render_scene_ms),
                ("  Fill", sim_stats.render_fill_ms),
                ("  FX", sim_stats.render_fx_ms),
            ],
        );
    }
    let edits = [
        ("Place", edit_timing.last_place_ms),
        ("Delete", edit_timing.last_delete_ms),
    ];
    write_timings(
        next,
        "Edit Batch",
        edits
            .into_iter()
            .filter_map(|(label, ms)| Some((label, ms?))),
    );
    let _ = write!(
        next,
        "\nBlocks: {}  Entities: {}\nPlayer: {:.1}, {:.1}, {:.1}\n/: toggle",
        world.blocks().len(),
        block_entities.iter().len(),
        player_pos.x,
        player_pos.y,
        player_pos.z
    );
    if text.0 != *next {
        std::mem::swap(&mut text.0, next);
    }
}

/// 调试时绘制玩家碰撞范围。
pub fn draw_player_collider(
    debug: Res<DebugState>,
    player: Single<&Transform, With<FlyCamera>>,
    mut gizmos: Gizmos,
) {
    if !debug.enabled {
        return;
    }

    let (min, max) = player_collision_box(player.translation);
    let center = (min + max) * 0.5;
    let size = max - min;
    gizmos.cube(
        Transform::from_translation(center).with_scale(size),
        Color::srgb(1.0, 0.1, 0.1),
    );
}
