//! 右下角模拟状态、回合和当前可用的快捷键。

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::state::SimulationState;
use crate::game::ui::components::{CONTROL_TEXT, STATUS_TEXT, UiIcon, text, weighted_text};
use crate::game::ui::types::SimulationTurnText;
use crate::shared::config::{ActionKeyName, GameConfig};
use crate::shared::i18n::I18n;

/// 卡片只展示信息，所有节点都让指针事件穿透。
#[derive(Component)]
pub struct SimulationPanel;

/// 仅在播放状态、按键或语言变化时替换内容，回合变化只更新数字。
pub fn update_simulation_panel(
    mut commands: Commands,
    simulation: Res<SimulationState>,
    config: Res<GameConfig>,
    locale: Res<I18n>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<(Entity, Ref<SimulationPanel>, &mut Node)>,
    mut turns: Query<&mut Text, With<SimulationTurnText>>,
    mut last: Local<Option<(&'static str, u64)>>,
) {
    use ActionKeyName::*;
    let Ok((entity, panel, mut node)) = panels.single_mut() else {
        return;
    };
    let active = simulation.is_active();
    // 窄窗口或较大的 UI 缩放下，让待播放卡片避开九格快捷栏。
    let narrow = windows.single().is_ok_and(|w| w.width() < 1120.0 * scale.0);
    let bottom = px(if narrow && !active { 104 } else { 16 });
    if node.bottom != bottom {
        node.bottom = bottom;
    }
    let (state, color, icon, hints): (_, _, _, &[(ActionKeyName, &str)]) = if !active {
        (
            "simulation_state.ready",
            STATUS_TEXT,
            Some(UiIcon::PauseResume),
            &[(Simulate, "simulation_controls.start")],
        )
    } else if !simulation.running {
        (
            "simulation_state.paused",
            Color::srgb_u8(173, 94, 18),
            None,
            &[
                (SimulationStep, "simulation_controls.step"),
                (Simulate, "simulation_controls.resume"),
                (SimulationRollback, "simulation_controls.rollback"),
            ],
        )
    } else if simulation.speed > 1.0 {
        (
            "simulation_state.fast",
            Color::srgb_u8(38, 96, 167),
            Some(UiIcon::TouchFast),
            &[
                (SimulationStep, "simulation_controls.pause"),
                (SimulationFast, "simulation_controls.release"),
                (SimulationRollback, "simulation_controls.rollback"),
            ],
        )
    } else {
        (
            "simulation_state.playing",
            Color::srgb_u8(22, 116, 87),
            Some(UiIcon::PauseResume),
            &[
                (SimulationStep, "simulation_controls.pause"),
                (SimulationFast, "simulation_controls.fast"),
                (SimulationRollback, "simulation_controls.rollback"),
            ],
        )
    };
    let turn = simulation.turn;
    let previous = last.replace((state, turn));
    if !panel.is_added()
        && !config.is_changed()
        && !locale.is_changed()
        && let Some((old_state, old_turn)) = previous
        && old_state == state
    {
        if old_turn != turn
            && let Ok(mut label) = turns.single_mut()
        {
            label.0 = turn.to_string();
        }
        return;
    }

    commands
        .entity(entity)
        .despawn_related::<Children>()
        .with_children(|panel| {
            panel
                .spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: px(9),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    spawn_indicator(row, color, icon);
                    row.spawn((
                        weighted_text(locale.t(state), 13., color, FontWeight::BOLD),
                        TextLayout::no_wrap(),
                        Pickable::IGNORE,
                    ));
                    row.spawn((
                        Node {
                            flex_grow: 1.,
                            min_width: px(8),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    row.spawn((
                        text(locale.t("simulation_controls.turn"), 10., STATUS_TEXT),
                        Pickable::IGNORE,
                    ));
                    row.spawn((
                        weighted_text(turn.to_string(), 15., CONTROL_TEXT, FontWeight::BOLD),
                        SimulationTurnText,
                        Pickable::IGNORE,
                    ));
                });
            panel
                .spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: px(15),
                        row_gap: px(5),
                        flex_wrap: FlexWrap::Wrap,
                        padding: UiRect::top(px(8)),
                        border: UiRect::top(px(1)),
                        ..default()
                    },
                    BorderColor::all(Color::srgb_u8(205, 214, 210)),
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    for &(action, key) in hints {
                        spawn_hint(row, config.input(action).name(), locale.t(key));
                    }
                });
        });
}

/// 状态图形沿用触控播放和快进图标，暂停用两条竖线。
fn spawn_indicator(row: &mut ChildSpawnerCommands, color: Color, icon: Option<UiIcon>) {
    row.spawn((
        Node {
            width: px(27),
            height: px(27),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            column_gap: px(4),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(color),
        Pickable::IGNORE,
    ))
    .with_children(|badge| {
        if let Some(icon) = icon {
            badge.spawn((
                Node {
                    width: px(19),
                    height: px(19),
                    ..default()
                },
                icon,
                Pickable::IGNORE,
            ));
        } else {
            for _ in 0..2 {
                badge.spawn((
                    Node {
                        width: px(4),
                        height: px(13),
                        ..default()
                    },
                    BackgroundColor(Color::WHITE),
                    Pickable::IGNORE,
                ));
            }
        }
    });
}

/// 独立的键帽和动作说明成对排列，允许长按键名称撑开键帽。
fn spawn_hint(row: &mut ChildSpawnerCommands, key: &str, label: &str) {
    row.spawn((
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|hint| {
        hint.spawn((
            Node {
                min_width: px(24),
                height: px(24),
                padding: UiRect::horizontal(px(5)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(px(4)),
                border: UiRect::bottom(px(2)),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(225, 232, 229)),
            BorderColor::all(Color::srgb_u8(159, 176, 171)),
            Pickable::IGNORE,
        ))
        .with_child((
            weighted_text(key, 10., CONTROL_TEXT, FontWeight::BOLD),
            TextLayout::no_wrap(),
            Pickable::IGNORE,
        ));
        hint.spawn((
            text(label, 10., STATUS_TEXT),
            TextLayout::no_wrap(),
            Pickable::IGNORE,
        ));
    });
}
