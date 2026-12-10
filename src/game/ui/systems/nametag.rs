//! 将准星命中方块的告示或验收进度投影到游玩 HUD。

use std::fmt::Write;

use bevy::prelude::*;
use bevy::text::LineBreak;
use bevy::window::PrimaryWindow;

use crate::game::player::controller::FlyCamera;
use crate::game::simulation::structure_state::StructureState;
use crate::game::state::SimulationState;
use crate::game::systems::gameplay::AimFocus;
use crate::game::ui::UiNavigation;
use crate::game::ui::components::{form::show_if, text, window_to_ui};
use crate::game::world::grid::{WorldBlocks, grid_to_world};
use crate::shared::levels::{REQUIRED_PRODUCTS, is_builtin};
use crate::shared::save::{SaveKind, SaveState};

/// 悬浮名牌根节点（定位到准星命中格的屏幕投影）
#[derive(Component)]
pub(crate) struct AimNametagRoot;

/// 名牌文本
#[derive(Component)]
pub(crate) struct AimNametagText;

/// 在游玩 HUD 下生成名牌（默认隐藏）
pub fn spawn_aim_nametag(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            max_width: Val::Percent(50.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            display: Display::None,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        // 告示文字居中，验收进度的下沿对齐格顶。
        UiTransform::from_translation(Val2::percent(-50.0, -50.0)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
        AimNametagRoot,
        GlobalZIndex(2),
        Pickable::IGNORE,
    ))
    .with_children(|tag| {
        tag.spawn((
            text("", 16.0, Color::WHITE),
            Node {
                width: Val::Percent(100.0),
                ..default()
            },
            TextLayout::new(Justify::Center, LineBreak::WordOrCharacter),
            AimNametagText,
            Pickable::IGNORE,
        ));
    });
}

/// 在本帧模拟结算后，将名牌定位到命中格，目标或投影消失时立即隐藏。
pub fn sync_aim_nametag(
    ui_navigation: Res<UiNavigation>,
    aim: Res<AimFocus>,
    world: Res<WorldBlocks>,
    structures: Res<StructureState>,
    simulation: Res<SimulationState>,
    saves: Res<SaveState>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
    mut root: Query<(&mut Node, &mut UiTransform), With<AimNametagRoot>>,
    mut text: Query<&mut Text, With<AimNametagText>>,
    mut number: Local<String>,
) {
    let Ok((mut style, mut transform)) = root.single_mut() else {
        return;
    };
    let projected = aim
        .hit
        .filter(|_| ui_navigation.active_play())
        .and_then(|hit| {
            let pos = hit.pos;
            let mut anchor = grid_to_world(pos);
            // 材料进入验收格时仍读取系统层，按该格所属结构的实时计数显示。
            let (label, align_y) = if simulation.is_active()
                && world
                    .system_blocks()
                    .get(&pos)
                    .is_some_and(|block| block.kind.accepts_material())
            {
                let acceptor = structures
                    .acceptor_structures()
                    .iter()
                    .find(|a| a.positions.contains(&pos))?;
                number.clear();
                let _ = write!(number, "{}", acceptor.count);
                if saves.current.as_ref().is_some_and(|slot| {
                    slot.kind() == SaveKind::Solution && is_builtin(&slot.puzzle)
                }) {
                    let _ = write!(number, "/{REQUIRED_PRODUCTS}");
                }
                anchor.y += 0.5;
                (number.as_str(), -100.0)
            } else {
                (aim.sign_label.as_deref()?, -50.0)
            };
            let (camera, camera_transform) = camera.single().ok()?;
            let viewport = camera.logical_viewport_size()?;
            if viewport.min_element() <= 0.0 {
                return None;
            }
            let screen = camera.world_to_viewport(camera_transform, anchor).ok()?;
            let ui_size = window_to_ui(windows.single().ok()?.size(), &scale);
            Some((label, align_y, screen / viewport * ui_size, ui_size.x))
        });
    let Some((label, align_y, point, width)) = projected else {
        show_if(&mut style, false);
        return;
    };
    if let Ok(mut text) = text.single_mut()
        && text.0 != label
    {
        label.clone_into(&mut text.0);
    }
    transform.set_if_neq(UiTransform::from_translation(Val2::percent(-50.0, align_y)));
    let max_width = Val::Px((width * 0.5).max(80.0));
    let left = Val::Px(point.x);
    let top = Val::Px(point.y);
    if (style.display, style.left, style.top, style.max_width)
        != (Display::Flex, left, top, max_width)
    {
        style.display = Display::Flex;
        style.left = left;
        style.top = top;
        style.max_width = max_width;
    }
}
