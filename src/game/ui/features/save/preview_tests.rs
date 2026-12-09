use bevy::audio::AudioPlugin;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::{
    RenderPlugin,
    pipelined_rendering::PipelinedRenderingPlugin,
    render_resource::{PollType, TextureFormat},
    renderer::RenderDevice,
    view::screenshot::{Screenshot, ScreenshotCaptured},
};
use bevy::winit::WinitPlugin;

use crate::game::state::{GameMode, SolutionState};
use crate::game::ui::components::{ButtonKind, ButtonSkin, UiIconAssets, update_button_styles};
use crate::game::ui::core::host::UiRootEntity;
use crate::game::ui::core::{StartMenuPage, UiMountState, UiNavigation};
use crate::game::ui::features::start_menu_mounts::sync_start_menu_mounts;
use crate::game::ui::systems::{UiFont, apply_ui_font};
use crate::shared::i18n::{I18n, Language};
use crate::shared::save::{SaveEntry, SaveSlot, SaveState};

use super::{
    SaveListAction, SaveListRenderState, update_save_list_cover, update_save_list_rows,
    update_save_list_styles,
};

/// 保存真实 GPU 回读的界面图像。
#[derive(Resource, Default)]
struct UiCapture(Option<Image>);

/// 绘制真实菜单挂载、存档状态和鼠标反馈，并按环境变量导出 PNG。
#[test]
#[ignore = "需要原生 GPU；OIF_UI_PREVIEW_DIR 指定截图输出目录"]
fn menu_and_save_list_gpu_preview() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .disable::<AudioPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(crate::game::ui::components::UiSurfacePlugin)
    .init_state::<GameMode>()
    .init_resource::<UiNavigation>()
    .init_resource::<UiMountState>()
    .init_resource::<crate::game::session::SessionBusy>()
    .init_resource::<SolutionState>()
    .init_resource::<SaveState>()
    .init_resource::<SaveListRenderState>()
    .init_resource::<UiCapture>()
    .insert_resource(I18n::new(Language::ChineseSimplified))
    .add_systems(
        Update,
        (
            sync_start_menu_mounts,
            update_save_list_rows,
            update_save_list_styles,
            update_save_list_cover,
            apply_ui_font,
            update_button_styles,
        )
            .chain(),
    );
    let assets = app.world().resource::<AssetServer>();
    let font = assets.load("fonts/MiSansVF.ttf");
    let mut icons = UiIconAssets {
        rules: Handle::default(),
        close: assets.load("ui/icons/close.png"),
        edit: assets.load("ui/icons/edit.png"),
        delete: assets.load("ui/icons/delete.png"),
        crosshair: Handle::default(),
    };
    icons.rules = crate::game::ui::components::create_ui_rules(
        &mut app.world_mut().resource_mut::<Assets<Image>>(),
    );
    app.insert_resource(UiFont(font)).insert_resource(icons);
    app.finish();
    app.cleanup();
    let (width, height) = std::env::var("OIF_UI_PREVIEW_SIZE")
        .ok()
        .and_then(|size| {
            size.split_once('x')
                .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        })
        .unwrap_or((1440, 960));
    let scale = std::env::var("OIF_UI_PREVIEW_SCALE")
        .ok()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(1.0);
    app.insert_resource(UiScale(scale));
    let target = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            width,
            height,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    app.world_mut().spawn((
        Camera2d,
        bevy::ui::IsDefaultUiCamera,
        RenderTarget::Image(target.clone().into()),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.17, 0.15, 0.13)),
            ..default()
        },
    ));
    app.world_mut().spawn((
        Window {
            resolution: (width, height).into(),
            ..default()
        },
        bevy::window::PrimaryWindow,
    ));
    let root = app
        .world_mut()
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        })
        .id();
    app.insert_resource(UiRootEntity(root));
    // 使用固定的谜题和方案，让无玩家存档的环境也能验证实际的选中态。
    let puzzle = "preview-puzzle";
    let solution = "solution-1";
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    app.world_mut().resource_mut::<SaveState>().entries = [
        (SaveSlot::puzzle(puzzle), "装配车间", false),
        (SaveSlot::solution(puzzle, solution), "方案 1", true),
        (SaveSlot::solution(puzzle, "solution-2"), "方案 2", false),
    ]
    .into_iter()
    .map(|(slot, name, completed)| SaveEntry {
        name: name.into(),
        completed,
        kind: slot.kind(),
        slot,
        created_at: None,
        updated_at: None,
        last_play_time: Some(now - 7200),
        favorite: false,
    })
    .collect();
    for page in ["main", "saves", "selected", "hovered", "pressed"] {
        if page != "main" {
            app.world_mut()
                .resource_mut::<UiNavigation>()
                .show_start_menu(StartMenuPage::SaveList);
        }
        if page == "selected" {
            let mut state = app.world_mut().resource_mut::<SaveState>();
            state.select_puzzle(Some(puzzle.into()));
            state.select_solution(Some(solution.into()));
        }
        let mut rendered_ms = 0.0;
        let mut cpu_ms = 0.0;
        for frame in 0..45 {
            let started = std::time::Instant::now();
            app.update();
            let updated = std::time::Instant::now();
            app.world()
                .resource::<RenderDevice>()
                .poll(PollType::Wait {
                    submission_index: None,
                    timeout: None,
                })
                .unwrap();
            if frame >= 30 {
                rendered_ms += started.elapsed().as_secs_f64() * 1000.0;
                cpu_ms += updated.duration_since(started).as_secs_f64() * 1000.0;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        eprintln!(
            "UI GPU-complete frame {page}: {:.2} ms (CPU submit {:.2} ms) at {width}x{height}, UI scale {scale}",
            rendered_ms / 15.0,
            cpu_ms / 15.0
        );
        if page == "hovered" || page == "pressed" {
            let button = app
                .world_mut()
                .query::<(Entity, &SaveListAction)>()
                .iter(app.world())
                .find(|(_, action)| matches!(action, SaveListAction::NewPuzzle))
                .map(|(entity, _)| entity)
                .unwrap();
            use bevy::picking::pointer::{Location, PointerAction, PointerId, PointerInput};
            let position = app
                .world()
                .get::<UiGlobalTransform>(button)
                .unwrap()
                .translation;
            app.world_mut().write_message(PointerInput::new(
                PointerId::Mouse,
                Location {
                    target: RenderTarget::Image(target.clone().into())
                        .normalize(None)
                        .unwrap(),
                    position,
                },
                if page == "pressed" {
                    PointerAction::Press(bevy::picking::pointer::PointerButton::Primary)
                } else {
                    PointerAction::Move { delta: Vec2::ZERO }
                },
            ));
            for _ in 0..4 {
                app.update();
            }
            assert!(
                app.world()
                    .get::<bevy::picking::hover::Hovered>(button)
                    .unwrap()
                    .get()
            );
        }
        if page == "pressed" {
            let pressed = app
                .world_mut()
                .query_filtered::<Entity, With<bevy::ui::Pressed>>()
                .iter(app.world())
                .count();
            assert!(pressed > 0, "real pointer press must reach a button");
        }
        if page == "selected" {
            assert_save_layout(app.world_mut());
            for selected in [
                SaveListAction::SelectPuzzle(puzzle.into()),
                SaveListAction::SelectSolution(solution.into()),
            ] {
                let (_, skin) = app
                    .world_mut()
                    .query::<(&SaveListAction, &ButtonSkin)>()
                    .iter(app.world())
                    .find(|(action, _)| **action == selected)
                    .unwrap();
                assert!(skin.selected, "{selected:?}");
                if matches!(selected, SaveListAction::SelectSolution(_)) {
                    assert!(skin.kind == ButtonKind::CompletedSolution);
                }
            }
        }
        app.world_mut().resource_mut::<UiCapture>().0 = None;
        app.world_mut()
            .spawn(Screenshot::image(target.clone()))
            .observe(
                |event: On<ScreenshotCaptured>, mut capture: ResMut<UiCapture>| {
                    capture.0 = Some(event.image.clone());
                },
            );
        for _ in 0..25 {
            app.update();
            app.world()
                .resource::<RenderDevice>()
                .poll(PollType::Wait {
                    submission_index: None,
                    timeout: None,
                })
                .unwrap();
            if app.world().resource::<UiCapture>().0.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let image = app
            .world()
            .resource::<UiCapture>()
            .0
            .clone()
            .expect("menu screenshot timed out")
            .try_into_dynamic()
            .unwrap()
            .to_rgba8();
        assert!(
            image
                .pixels()
                .filter(|pixel| pixel[0] > 100 && pixel[1] > 100 && pixel[2] > 100)
                .count()
                > 1000
        );
        if let Ok(directory) = std::env::var("OIF_UI_PREVIEW_DIR") {
            std::fs::create_dir_all(&directory).unwrap();
            image
                .save(std::path::Path::new(&directory).join(format!("{page}.png")))
                .unwrap();
        }
    }
}

/// 用实际布局检查弹性按钮、标题栏操作对齐以及横排方案卡片。
fn assert_save_layout(world: &mut World) {
    use crate::game::ui::components::ui_logical_bounds;
    use crate::game::ui::types::{SaveListPreviewTitle, SaveListSolutionRows};
    let buttons: Vec<_> = world
        .query::<(
            &SaveListAction,
            &ComputedNode,
            &UiGlobalTransform,
            &ChildOf,
            &ButtonSkin,
        )>()
        .iter(world)
        .map(|(action, node, transform, parent, skin)| {
            (
                action.clone(),
                ui_logical_bounds(node, transform),
                parent.parent(),
                *skin,
            )
        })
        .collect();
    let find = |action: SaveListAction| buttons.iter().find(|button| button.0 == action).unwrap();
    let start = find(SaveListAction::StartGame);
    let back = buttons
        .iter()
        .find(|button| button.0 == SaveListAction::Back && button.2 == start.2)
        .unwrap();
    let footer_node = world.get::<ComputedNode>(start.2).unwrap();
    let footer = ui_logical_bounds(
        footer_node,
        world.get::<UiGlobalTransform>(start.2).unwrap(),
    );
    // 行宽与按钮边界分别按物理像素取整。
    let tolerance = Vec2::splat(footer_node.inverse_scale_factor());
    for button in [start, back] {
        assert!(
            button.1.min.cmpge(footer.min - tolerance).all()
                && button.1.max.cmple(footer.max + tolerance).all(),
            "{:?}: {:?} outside footer {:?}",
            button.0,
            button.1,
            footer
        );
    }
    assert!(start.1.intersect(back.1).is_empty());
    if footer.width() >= start.1.width() + back.1.width() + 12.0 {
        assert!((start.1.center().y - back.1.center().y).abs() < 1.0);
    }
    let puzzle = find(SaveListAction::NewPuzzle);
    let free = find(SaveListAction::NewFree);
    let parent = ui_logical_bounds(
        world.get::<ComputedNode>(puzzle.2).unwrap(),
        world.get::<UiGlobalTransform>(puzzle.2).unwrap(),
    );
    assert!(
        (puzzle.1.width() - free.1.width()).abs() <= tolerance.x,
        "{:?} {:?}",
        puzzle.1,
        free.1
    );
    // 两侧边距各经一次物理像素取整，非整数 UI 缩放下可相差两个物理像素。
    let left_margin = puzzle.1.min.x - parent.min.x;
    let right_margin = parent.max.x - free.1.max.x;
    let pixel = world
        .get::<ComputedNode>(puzzle.2)
        .unwrap()
        .inverse_scale_factor();
    assert!(
        (left_margin - right_margin).abs() <= 2.0 * pixel + 0.001,
        "{left_margin} vs {right_margin}"
    );
    let edit = find(SaveListAction::EditSelectedPuzzle);
    {
        let icon = find(SaveListAction::RenameSelectedPuzzle);
        assert!((icon.1.height() - edit.1.height()).abs() < 1.0);
        assert!((icon.1.center().y - edit.1.center().y).abs() < 1.0);
        assert!(icon.1.max.x <= edit.1.min.x);
    }
    let title_parent = world
        .query_filtered::<&ChildOf, With<SaveListPreviewTitle>>()
        .single(world)
        .unwrap()
        .parent();
    assert_eq!(
        world.get::<ChildOf>(title_parent),
        world.get::<ChildOf>(edit.2)
    );
    let bounds = |entity| {
        ui_logical_bounds(
            world.get::<ComputedNode>(entity).unwrap(),
            world.get::<UiGlobalTransform>(entity).unwrap(),
        )
    };
    assert!(bounds(title_parent).intersect(bounds(edit.2)).is_empty());
    let delete = find(SaveListAction::DeleteSelectedPuzzle);
    assert_eq!(delete.2, start.2);
    assert!(delete.1.max.x < start.1.min.x);
    let tools = world
        .query::<(&super::types::SolutionTool, &ButtonSkin)>()
        .iter(world)
        .filter(|(tool, skin)| {
            tool.1 == SaveListAction::DeleteSelectedSolution && skin.kind == ButtonKind::Destructive
        })
        .count();
    assert_eq!(tools, 2);
    let host = world
        .query_filtered::<Entity, With<SaveListSolutionRows>>()
        .single(world)
        .unwrap();
    let mut cards: Vec<_> = buttons.iter().filter(|button| button.2 == host).collect();
    cards.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    let row = ui_logical_bounds(
        world.get::<ComputedNode>(host).unwrap(),
        world.get::<UiGlobalTransform>(host).unwrap(),
    );
    assert!(cards.len() >= 2, "需要同时显示现有方案和新建方案卡片");
    for card in &cards {
        assert!(card.1.width() > 0.0 && card.1.height() > 0.0);
        assert!(card.1.width() >= row.width() * 0.9);
        assert!((card.1.center().x - row.center().x).abs() <= 2.0 * pixel);
    }
    for pair in cards.windows(2) {
        assert!((pair[0].1.center().x - pair[1].1.center().x).abs() < 1.0);
        assert!(pair[1].1.min.y > pair[0].1.max.y);
    }
}
