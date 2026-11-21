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
use crate::game::ui::components::{default_font_size, window_to_ui};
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
            Text::new(""),
            Node {
                width: Val::Percent(100.0),
                ..default()
            },
            TextFont {
                font_size: default_font_size(16.0),
                ..default()
            },
            TextColor(Color::WHITE),
            TextLayout::new(Justify::Center, LineBreak::WordOrCharacter),
            AimNametagText,
            Pickable::IGNORE,
        ));
    });
}

/// 告示使用原文，验收名牌显示命中格所属结构在本轮收到的成品数。
enum AimLabel<'a> {
    Sign(&'a str),
    Accepted { count: u32, level: bool },
}

/// 从系统层识别验收格，材料进入同一格时仍显示该验收器的计数。
fn aimed_label<'a>(
    pos: IVec3,
    aim: &'a AimFocus,
    world: &WorldBlocks,
    structures: &StructureState,
    simulation: &SimulationState,
    saves: &SaveState,
) -> Option<AimLabel<'a>> {
    if simulation.is_active()
        && world
            .system_blocks()
            .get(&pos)
            .is_some_and(|block| block.kind.accepts_material())
    {
        let acceptor = structures
            .acceptor_structures()
            .iter()
            .find(|acceptor| acceptor.positions.contains(&pos))?;
        let level = saves
            .current
            .as_ref()
            .is_some_and(|slot| slot.kind() == SaveKind::Solution && is_builtin(&slot.puzzle));
        return Some(AimLabel::Accepted {
            count: acceptor.count,
            level,
        });
    }
    aim.sign_label.as_deref().map(AimLabel::Sign)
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
    let projected = (|| {
        if !ui_navigation.active_play() {
            return None;
        }
        let pos = aim.hit?.pos;
        let label = aimed_label(pos, &aim, &world, &structures, &simulation, &saves)?;
        let (camera, camera_transform) = camera.single().ok()?;
        let window = windows.single().ok()?;
        let viewport = camera.logical_viewport_size()?;
        if viewport.min_element() <= 0.0 {
            return None;
        }
        let mut anchor = grid_to_world(pos);
        if matches!(label, AimLabel::Accepted { .. }) {
            anchor.y += 0.5;
        }
        let screen = camera.world_to_viewport(camera_transform, anchor).ok()?;
        let ui_size = window_to_ui(Vec2::new(window.width(), window.height()), &scale);
        Some((label, screen / viewport * ui_size, ui_size.x))
    })();
    let Some((label, point, width)) = projected else {
        if style.display != Display::None {
            style.display = Display::None;
        }
        return;
    };
    let (label, align_y) = match label {
        AimLabel::Sign(label) => (label, -50.0),
        AimLabel::Accepted { count, level } => {
            number.clear();
            let _ = write!(number, "{count}");
            if level {
                let _ = write!(number, "/{REQUIRED_PRODUCTS}");
            }
            (number.as_str(), -100.0)
        }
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

/// 用实际 HUD 系统验证不同验收器及不同存档模式的瞄准反馈。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::grid::TargetHit;
    use crate::shared::save::SaveSlot;
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
    use oif_sim::blocks::{BlockData, BlockKind, MaterialBlockId};
    use oif_sim::world::Facing;

    /// 双格验收器共用计数，准星移到另一台或切换模式时应立即更新。
    #[test]
    fn hovered_cell_shows_its_acceptors_live_count() {
        let mut world = WorldBlocks::default();
        let second = IVec3::X * 4;
        for pos in [IVec3::ZERO, IVec3::X, second] {
            world.insert(pos, BlockData::new(BlockKind::Goal, Facing::North));
        }
        world.insert(
            IVec3::X,
            BlockData::new(BlockKind::Material(MaterialBlockId(0)), Facing::North),
        );
        let mut structures = StructureState::default();
        let mut sim = SimulationState::default();
        sim.run(&world, &mut structures, &mut Default::default());
        let first = structures
            .acceptor_structures()
            .iter()
            .position(|s| s.positions.contains(&IVec3::ZERO))
            .unwrap();
        for _ in 0..6 {
            structures.increment_acceptor_count(first);
        }
        let mut saves = SaveState::default();
        saves.current = Some(SaveSlot::solution(
            crate::shared::levels::LEVELS[0].id,
            "answer",
        ));
        let mut app = App::new();
        app.insert_resource(world)
            .insert_resource(structures)
            .insert_resource(sim)
            .insert_resource(saves)
            .init_resource::<UiNavigation>()
            .init_resource::<UiScale>()
            .init_resource::<AimFocus>()
            .add_systems(Update, sync_aim_nametag);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut().spawn((
            FlyCamera::default(),
            GlobalTransform::IDENTITY,
            Camera {
                computed: ComputedCameraValues {
                    clip_from_view: Mat4::from_scale(Vec3::new(0.1, 0.1, 1.0)),
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(800, 600),
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                ..default()
            },
        ));
        app.world_mut()
            .commands()
            .spawn_empty()
            .with_children(spawn_aim_nametag);
        app.world_mut().flush();
        let (root, label) = {
            let world = app.world_mut();
            (
                world
                    .query_filtered::<Entity, With<AimNametagRoot>>()
                    .single(world)
                    .unwrap(),
                world
                    .query_filtered::<Entity, With<AimNametagText>>()
                    .single(world)
                    .unwrap(),
            )
        };
        for (pos, expected) in [(IVec3::ZERO, "6/10"), (IVec3::X, "6/10"), (second, "0/10")] {
            app.world_mut().resource_mut::<AimFocus>().hit = Some(TargetHit {
                pos,
                normal: IVec3::Y,
            });
            app.update();
            assert_eq!(
                app.world().get::<Node>(root).unwrap().display,
                Display::Flex
            );
            assert_eq!(app.world().get::<Text>(label).unwrap().0, expected);
        }
        app.world_mut()
            .resource_mut::<AimFocus>()
            .hit
            .as_mut()
            .unwrap()
            .pos = IVec3::X;
        app.world_mut().resource_mut::<SaveState>().current = Some(SaveSlot::free("sandbox"));
        app.update();
        assert_eq!(app.world().get::<Text>(label).unwrap().0, "6");
        app.world_mut()
            .resource_mut::<StructureState>()
            .increment_acceptor_count(first);
        app.world_mut().resource_mut::<SimulationState>().pause();
        app.update();
        assert_eq!(app.world().get::<Text>(label).unwrap().0, "7");
        app.world_mut().resource_mut::<SimulationState>().reset();
        app.update();
        assert_eq!(
            app.world().get::<Node>(root).unwrap().display,
            Display::None
        );
    }
}
