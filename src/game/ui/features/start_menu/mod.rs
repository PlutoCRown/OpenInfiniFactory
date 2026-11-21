use bevy::prelude::*;

use crate::game::input::GameplayInputState;
use crate::game::state::{GameMode, SolutionState, WorldEntryMode};
use crate::game::ui::PanelCloseDeps;
use crate::game::ui::access::ui;
use crate::game::ui::core::host::UiRootEntity;
use crate::game::ui::core::runtime::UiPanelContext;
use crate::game::ui::core::{StartMenuPage, UiNavigation};
use crate::game::ui::menu_button::{MenuButtonClick, MenuButtonSet, spawn_menu_button};
use crate::shared::save::{SaveCollection, SaveState};

use super::start_menu_mounts::sync_start_menu_mounts;

/// 注册首页菜单、入口跳转和返回操作。
pub struct StartMenuPlugin;

/// 主菜单按钮只绑定业务系统，不持有业务资源集合。
struct StartMenuButton {
    label_key: &'static str,
    on_click: fn(&mut Commands),
}

/// 首页菜单按钮按显示顺序绑定各自的业务系统。
const START_MENU_BUTTONS: &[StartMenuButton] = &[
    StartMenuButton {
        label_key: "button.start_playing",
        on_click: |commands| {
            commands.run_system_cached(open_save_list);
        },
    },
    StartMenuButton {
        label_key: "button.level_mode",
        on_click: |commands| {
            commands.run_system_cached(open_level_list);
        },
    },
    StartMenuButton {
        label_key: "button.settings",
        on_click: |commands| {
            commands.run_system_cached(open_start_menu_settings);
        },
    },
    #[cfg(not(target_arch = "wasm32"))]
    StartMenuButton {
        label_key: "button.quit_game",
        on_click: |commands| {
            commands.queue(|world: &mut World| {
                world.write_message(AppExit::Success);
            });
        },
    },
];

impl Plugin for StartMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                dispatch_start_menu_clicks.in_set(crate::game::schedule::GameSet::Menus),
                start_menu_escape.in_set(crate::game::schedule::GameSet::Menus),
                sync_start_menu_mounts.in_set(crate::game::schedule::GameSet::Menus),
            ),
        );
    }
}

/// 主要操作各占一个内凹分组，红色退出单独组成底栏。
pub fn spawn_start_menu_buttons(panel: &mut ChildSpawnerCommands) {
    use crate::game::ui::components::recessed_surface;
    for (index, button) in START_MENU_BUTTONS
        .iter()
        .enumerate()
        .filter(|(_, button)| button.label_key != "button.quit_game")
    {
        panel
            .spawn(recessed_surface(
                Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(6.0)),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                Color::srgb_u8(32, 30, 32),
            ))
            .with_children(|group| {
                spawn_menu_button(
                    group,
                    MenuButtonSet::StartMenu,
                    index as u8,
                    button.label_key,
                )
            });
    }
    #[cfg(not(target_arch = "wasm32"))]
    panel
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Px(42.0),
            column_gap: Val::Px(12.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|footer| {
            footer
                .spawn(Node {
                    width: Val::Px(140.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|button| {
                    spawn_menu_button(
                        button,
                        MenuButtonSet::StartMenu,
                        (START_MENU_BUTTONS.len() - 1) as u8,
                        "button.quit_game",
                    )
                });
        });
}

/// 将首页按钮点击转交给对应入口系统。
fn dispatch_start_menu_clicks(
    mut clicks: MessageReader<MenuButtonClick>,
    mode: Res<State<GameMode>>,
    mut commands: Commands,
) {
    if *mode.get() != GameMode::StartMenu {
        return;
    }
    for click in clicks.read() {
        if click.set != MenuButtonSet::StartMenu {
            continue;
        }
        let Some(button) = START_MENU_BUTTONS.get(click.index as usize) else {
            continue;
        };
        (button.on_click)(&mut commands);
    }
}

/// 开始游玩业务系统刷新存档并进入存档选择页。
fn open_save_list(
    mut navigation: ResMut<UiNavigation>,
    mut save_state: ResMut<SaveState>,
    mut solution_state: ResMut<SolutionState>,
) {
    save_state.set_collection(SaveCollection::User);
    save_state.select_puzzle(None);
    save_state.select_solution(None);
    solution_state.save_list_entry = WorldEntryMode::PlaySolution;
    navigation.show_start_menu(StartMenuPage::SaveList);
}

/// 关卡入口只展示内置谜题，玩家在各关创建和编辑自己的方案。
pub(crate) fn open_level_list(
    mut navigation: ResMut<UiNavigation>,
    mut save_state: ResMut<SaveState>,
    mut solution_state: ResMut<SolutionState>,
) {
    save_state.set_collection(SaveCollection::Levels);
    solution_state.save_list_entry = WorldEntryMode::PlaySolution;
    navigation.show_start_menu(StartMenuPage::SaveList);
}

/// 设置按钮系统只声明挂载设置面板所需的根实体。
fn open_start_menu_settings(ui_root: Option<Res<UiRootEntity>>, mut commands: Commands) {
    ui.mount_settings(
        &mut commands,
        ui_root.as_deref().map(|root| root.0),
        UiPanelContext::SettingsFromStartMenu,
    );
}

/// 主菜单 Esc：关设置/确认/输入，或从存档列表返回
fn start_menu_escape(
    input: Res<GameplayInputState>,
    mode: Res<State<GameMode>>,
    mut close: PanelCloseDeps,
    mut commands: Commands,
) {
    if *mode.get() != GameMode::StartMenu || !input.pause {
        return;
    }
    // 改键 / 输入中：交给各自逻辑，不在这里抢 Esc
    if close.pending_key_bind.0.is_some()
        || close.text_prompt.is_open()
        || close.inline_edit.is_active()
    {
        return;
    }
    let _ = close.dismiss_start_menu_overlay(&mut commands);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::ui::components::UiIconAssets;
    use crate::game::ui::core::UiMountState;
    use crate::game::ui::features::save::SaveListRenderState;
    use crate::game::ui::menu_button::{MenuButtonMarker, register_menu_button_clicks};
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::{
        backend::HitData,
        pointer::{Location, PointerButton, PointerId},
        prelude::Pointer,
    };

    /// 提供真实菜单挂载所需资源，不启动窗口或渲染，也不写入存档。
    fn menu_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<GameMode>()
            .init_resource::<UiNavigation>()
            .init_resource::<UiMountState>()
            .init_resource::<crate::game::session::SessionBusy>()
            .init_resource::<UiScale>()
            .init_resource::<SaveState>()
            .init_resource::<SolutionState>()
            .init_resource::<SaveListRenderState>()
            .insert_resource(crate::shared::i18n::I18n::new(
                crate::shared::i18n::Language::English,
            ))
            .insert_resource(crate::game::ui::systems::UiFont(Handle::default()))
            .insert_resource(UiIconAssets {
                rules: Handle::default(),
                crosshair: default(),
                close: default(),
                edit: default(),
                delete: default(),
            })
            .add_systems(
                Update,
                (dispatch_start_menu_clicks, sync_start_menu_mounts).chain(),
            );
        register_menu_button_clicks(&mut app);
        let root = app.world_mut().spawn(Node::default()).id();
        app.insert_resource(UiRootEntity(root));
        app
    }

    /// 从真实主菜单按钮点击进入存档列表，检查延迟挂载的完整组件组合。
    #[test]
    fn start_playing_click_mounts_save_list() {
        let mut app = menu_app();
        app.update();
        let button = app
            .world_mut()
            .query::<(Entity, &MenuButtonMarker)>()
            .iter(app.world())
            .find(|(_, marker)| marker.set == MenuButtonSet::StartMenu && marker.index == 0)
            .map(|(entity, _)| entity)
            .unwrap();
        app.world_mut().trigger(PointerClick {
            entity: button,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 1280,
                        height: 720,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            count: 1,
            duration: std::time::Duration::from_millis(100),
        });
        app.update();
        assert_eq!(
            app.world().resource::<UiNavigation>().start_menu(),
            StartMenuPage::SaveList
        );
        let mounts = app.world().resource::<UiMountState>();
        assert!(mounts.main_menu.is_none());
        assert!(
            mounts
                .save_list
                .is_some_and(|entity| app.world().get_entity(entity).is_ok())
        );
        assert!(
            app.world_mut()
                .query::<&crate::game::ui::types::SaveListPanel>()
                .iter(app.world())
                .next()
                .is_some()
        );
    }
    /// 真实生成存档卡片、各模式游玩 UI 和全部方块面板，覆盖共用按钮的延迟调用点。
    #[test]
    fn lazy_gameplay_and_block_views_mount_without_duplicate_components() {
        let mut app = menu_app();
        let locale = &app.world().resource::<crate::shared::i18n::I18n>().clone();
        let _scope = crate::game::ui::access::enter_ui_world(app.world());
        let mut panel_count = 0;
        {
            let mut commands = app.world_mut().commands();
            commands.spawn(Node::default()).with_children(|root| {
                crate::game::ui::screens::spawn_save_puzzle_row(root, "test_puzzle".into());
                crate::game::ui::screens::spawn_save_solution_card(
                    root,
                    Some(("test_solution".into(), false)),
                );
                crate::game::ui::screens::spawn_save_solution_card(root, None);
                for hooks in inventory::iter::<crate::game::blocks::panels::BlockPanelHooks> {
                    (hooks.spawn_panel)(root);
                    (hooks.spawn_overlays)(root);
                    panel_count += 1;
                }
            });
            for entry in [
                WorldEntryMode::EditPuzzle,
                WorldEntryMode::PlaySolution,
                WorldEntryMode::Free,
            ] {
                for enabled in [false, true] {
                    crate::game::ui::layout::setup_playing_ui(
                        locale,
                        &mut commands,
                        Handle::default(),
                        crate::shared::touch_profile::TouchProfile { enabled },
                        if entry == WorldEntryMode::EditPuzzle {
                            crate::game::state::BuilderMode::Edit
                        } else {
                            crate::game::state::BuilderMode::Play
                        },
                        entry,
                        crate::game::session::SessionBusy::default(),
                    );
                }
            }
        }
        app.world_mut().flush();
        assert!(panel_count >= 2, "block panel registry was empty");
        assert_eq!(
            app.world_mut()
                .query::<&crate::game::ui::types::PlayingUiRoot>()
                .iter(app.world())
                .count(),
            6
        );
    }
}
