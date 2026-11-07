use crate::game::systems::perf::PerfStats;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

use crate::game::player::controller::{FlyCamera, player_collision_box};
use crate::game::simulation::stats::SimulationStepStats;
use crate::game::state::{BuilderMode, GameMode, SimulationState};
use crate::game::systems::gameplay::EditBatchTiming;
use crate::game::ui::core::UiNavigation;
use crate::game::ui::core::host::PlayingUiRootEntity;
use crate::game::ui::{PendingKeyBind, TextPromptState};
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::BlockEntity;
use crate::shared::config::{ActionKeyName, GameConfig};

const DEBUG_PANEL_WIDTH: f32 = 430.0;
const DEBUG_FONT_SIZE: f32 = 16.0;

#[derive(Resource, Default)]
pub struct DebugState {
    pub enabled: bool,
    /// P 键：仅高亮鼠标指向的工厂结构活动/固定状态
    pub factory_activity: bool,
}

#[derive(Resource, Clone)]
pub struct DebugFont(pub Handle<Font>);

#[derive(Component)]
pub struct DebugPanel;

#[derive(Component)]
pub struct DebugText;

pub fn load_debug_font(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font = Font::from_bytes(bevy::text::DEFAULT_FONT_DATA.to_vec());
    commands.insert_resource(DebugFont(fonts.add(font)));
}

pub fn setup_debug_ui(
    mut commands: Commands,
    debug_font: Res<DebugFont>,
    ui_navigation_root: Res<PlayingUiRootEntity>,
) {
    // 挂在 PlayingUiRoot 下，由 PlayingUiCamera 渲染；独立根节点在菜单相机关闭后不会显示
    commands.entity(ui_navigation_root.0).with_children(|root| {
        root.spawn((
            Text::new(""),
            TextFont {
                font: debug_font.0.clone().into(),
                font_size: FontSize::Px(DEBUG_FONT_SIZE),
                ..default()
            },
            TextColor(Color::srgb(0.95, 1.0, 0.72)),
            TextLayout::no_wrap(),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(18.0),
                top: Val::Px(14.0),
                width: Val::Px(DEBUG_PANEL_WIDTH),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(25_000),
            Pickable::IGNORE,
            DebugPanel,
            DebugText,
        ));
    });
}

pub fn toggle_debug(
    keys: Res<ButtonInput<KeyCode>>,
    config: Res<GameConfig>,
    pending_key_bind: Res<PendingKeyBind>,
    text_prompt: Res<TextPromptState>,
    mode: Res<State<GameMode>>,
    ui_navigation: Res<UiNavigation>,
    mut debug: ResMut<DebugState>,
) {
    if pending_key_bind.0.is_some()
        || text_prompt.is_open()
        || !in_playing(*mode.get(), &ui_navigation)
    {
        return;
    }

    if keys.just_pressed(config.key(ActionKeyName::Debug).key_code()) {
        debug.enabled = !debug.enabled;
    }
}

pub fn toggle_factory_activity_debug(
    keys: Res<ButtonInput<KeyCode>>,
    config: Res<GameConfig>,
    pending_key_bind: Res<PendingKeyBind>,
    text_prompt: Res<TextPromptState>,
    mode: Res<State<GameMode>>,
    ui_navigation: Res<UiNavigation>,
    mut debug: ResMut<DebugState>,
) {
    if pending_key_bind.0.is_some()
        || text_prompt.is_open()
        || !in_playing(*mode.get(), &ui_navigation)
    {
        return;
    }

    if keys.just_pressed(config.key(ActionKeyName::DebugStructure).key_code()) {
        debug.factory_activity = !debug.factory_activity;
    }
}

fn in_playing(_mode: GameMode, _ui_navigation: &UiNavigation) -> bool {
    true
}

pub fn update_debug_ui(
    debug: Res<DebugState>,
    perf: ResMut<PerfStats>,
    diagnostics: Res<DiagnosticsStore>,
    world: Res<WorldBlocks>,
    builder_mode: Res<BuilderMode>,
    simulation: Res<SimulationState>,
    sim_stats: Res<SimulationStepStats>,
    edit_timing: Res<EditBatchTiming>,
    player: Query<&Transform, With<FlyCamera>>,
    block_entities: Query<Entity, With<BlockEntity>>,
    mut panel: Query<(&mut Text, &mut Node), With<DebugPanel>>,
    mut refresh_at: Local<Option<std::time::Instant>>,
) {
    let Ok((mut text, mut style)) = panel.single_mut() else {
        return;
    };

    let next_display = if debug.enabled {
        Display::Flex
    } else {
        Display::None
    };
    if style.display != next_display {
        style.display = next_display;
    }

    if !debug.enabled {
        return;
    }

    // 调试字每帧改都会逼 UI 重新排版；限到约 10Hz
    let now = std::time::Instant::now();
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

    let sim_turn_text = if *builder_mode == BuilderMode::Play
        && simulation.is_active()
        && sim_stats.has_sample
    {
        format!(
            "\n\nSim Turn (last)\n  Total: {:>5.2} ms\n  Prep: {:>5.2} ms\n  Deform Prep: {:>5.2} ms\n  Gravity: {:>5.2} ms\n  Signals: {:>5.2} ms\n  Markers A: {:>5.2} ms\n  Mark Move: {:>5.2} ms\n  Exec Move: {:>5.2} ms\n  Markers B: {:>5.2} ms\n  Behavior: {:>5.2} ms\n  Signals End: {:>5.2} ms\n  Rebuild: {:>5.2} ms\n    Anim: {:>5.2} ms\n    Teleport: {:>5.2} ms\n    Collect: {:>5.2} ms\n    Refresh: {:>5.2} ms\n    Scene: {:>5.2} ms\n    Fill: {:>5.2} ms\n    FX: {:>5.2} ms",
            sim_stats.total_ms,
            sim_stats.prep_ms,
            sim_stats.deform_prepare_ms,
            sim_stats.gravity_ms,
            sim_stats.signal_ms,
            sim_stats.marker_before_move_ms,
            sim_stats.movement_mark_ms,
            sim_stats.movement_execute_ms,
            sim_stats.marker_after_move_ms,
            sim_stats.behavior_ms,
            sim_stats.signal_refresh_ms,
            sim_stats.render_rebuild_ms,
            sim_stats.render_anim_ms,
            sim_stats.render_teleport_ms,
            sim_stats.render_collect_ms,
            sim_stats.render_refresh_ms,
            sim_stats.render_scene_ms,
            sim_stats.render_fill_ms,
            sim_stats.render_fx_ms,
        )
    } else {
        String::new()
    };

    let edit_batch_text = match (edit_timing.last_place_ms, edit_timing.last_delete_ms) {
        (None, None) => String::new(),
        (place, delete) => {
            let mut lines = String::from("\n\nEdit Batch (last)");
            if let Some(ms) = place {
                lines.push_str(&format!("\n  Place: {ms:>5.2} ms"));
            }
            if let Some(ms) = delete {
                lines.push_str(&format!("\n  Delete: {ms:>5.2} ms"));
            }
            lines
        }
    };

    let render_remainder_ms = (perf.render_other_ms() - perf.render_gap_ms()).max(0.0);

    let next = format!(
        "Debug\nFPS: {:>4.0}\nFrame: {:>5.2} ms\nMain: {:>5.2} ms\n{}\n  Schedule/Untracked: {:>8.2} us\nRender/Engine: {:>5.2} ms\n  Frame Gap: {:>5.2} ms\n  Timing Remainder: {:>5.2} ms{}{}\nBlocks: {}  Entities: {}\nPlayer: {:.1}, {:.1}, {:.1}\n/: toggle",
        fps,
        perf.frame_ms(),
        perf.main_ms(),
        perf.format_scope_section(),
        perf.main_other_ms() * 1000.0,
        perf.render_other_ms(),
        perf.render_gap_ms(),
        render_remainder_ms,
        sim_turn_text,
        edit_batch_text,
        world.blocks().len(),
        block_entities.iter().count(),
        player_pos.x,
        player_pos.y,
        player_pos.z
    );
    if text.0 != next {
        text.0 = next;
    }
}

pub fn draw_player_collider(
    debug: Res<DebugState>,
    player: Query<&Transform, With<FlyCamera>>,
    mut gizmos: Gizmos,
) {
    if !debug.enabled {
        return;
    }

    let Ok(transform) = player.single() else {
        return;
    };

    let (min, max) = player_collision_box(transform.translation);
    let center = (min + max) * 0.5;
    let size = max - min;
    gizmos.cube(
        Transform::from_translation(center).with_scale(size),
        Color::srgb(1.0, 0.1, 0.1),
    );
}
