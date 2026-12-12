//! 主菜单和暂停菜单共用按钮、可见性判断与动作分发。
mod confirm;

use super::save::types::SaveListRenderState;
use super::save::{
    open_export_as_puzzle_prompt, open_save_as_new_puzzle_prompt, open_save_puzzle_confirm,
};
use super::session_busy::spawn_session_busy_overlay;
use crate::game::input::GameplayInputState;
use crate::game::session::{self, SessionBusy, puzzle_save_needs_confirm};
use crate::game::state::{BuilderMode, GameMode, SolutionState, UiPanelId, WorldEntryMode};
use crate::game::ui::components::{
    ButtonKind, ButtonSkin, CONTROL_TEXT, DisabledButton, UiGlyph, UiIcon, default_font_size,
    disabled_with_reason,
    form::{register_form_actions, show_if},
    full_width_button,
};
use crate::game::ui::core::host::{PlayingUiRootEntity, UiRootEntity, sync_view};
use crate::game::ui::core::{StartMenuPage, UiMountState, UiNavigation};
use crate::game::ui::screens::{spawn_main_menu, spawn_pause_panel, spawn_save_list};
use crate::game::ui::types::HoverTooltip;
use crate::game::ui::{LocalizedText, PanelCloseDeps};
use crate::shared::i18n::I18n;
use crate::shared::persistent_storage::WriteStatus;
use crate::shared::save::{SaveCollection, SaveKind, SaveState};
use MenuAction::*;
use bevy::prelude::*;
use confirm::*;

/// 按钮直接携带业务动作，消息和显示规则共用同一个类型。
#[derive(Component, Message, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Start,
    Levels,
    MainSettings,
    #[cfg(not(target_arch = "wasm32"))]
    Quit,
    Resume,
    ToggleMode,
    Save,
    SaveAs,
    Export,
    Reset,
    Settings,
    SaveSettings,
    Back,
}

impl MenuAction {
    /// 声明默认文案与暂停菜单左侧的图标。
    fn style(self) -> (&'static str, Option<UiIcon>) {
        match self {
            Start => ("button.start_playing", None),
            Levels => ("button.level_mode", None),
            MainSettings => ("button.settings", None),
            #[cfg(not(target_arch = "wasm32"))]
            Quit => ("button.quit_game", None),
            Resume => ("button.resume", Some(UiIcon::PauseResume)),
            ToggleMode => ("button.toggle_builder_mode", Some(UiIcon::PauseToggleMode)),
            Save => ("button.save_world", Some(UiIcon::PauseSave)),
            SaveAs => ("button.save_as_new_puzzle", Some(UiIcon::PauseSaveAs)),
            Export => ("button.export_as_puzzle", Some(UiIcon::PauseExport)),
            Reset => ("button.reset_solution", Some(UiIcon::PauseReset)),
            Settings => ("button.settings", Some(UiIcon::PauseSettings)),
            SaveSettings => ("button.save_settings", Some(UiIcon::PauseSaveSettings)),
            Back => ("button.back_to_save_list", Some(UiIcon::PauseBack)),
        }
    }

    /// 按存档和进入模式筛选操作，并为保存、返回选择正确的文案。
    fn label(self, save: &SaveState, solution: &SolutionState) -> Option<&'static str> {
        let kind = save.current_kind;
        Some(match self {
            ToggleMode if solution.entry != WorldEntryMode::EditPuzzle => return None,
            SaveAs if kind != Some(SaveKind::Puzzle) => return None,
            Export if kind != Some(SaveKind::Free) => return None,
            Reset if kind != Some(SaveKind::Solution) => return None,
            SaveSettings if !matches!(kind, Some(SaveKind::Free | SaveKind::Puzzle)) => {
                return None;
            }
            Save => match kind {
                Some(SaveKind::Solution) => "button.save_solution",
                Some(SaveKind::Free) => "button.save_world",
                _ => "button.save_puzzle",
            },
            Back if save.current_collection() == SaveCollection::Levels => {
                "button.back_to_level_list"
            }
            _ => self.style().0,
        })
    }

    /// 主菜单使用宽大粗体按钮，暂停菜单使用带图标的紧凑按钮。
    fn spawn(self, parent: &mut ChildSpawnerCommands) {
        let (key, icon) = self.style();
        let main = !PAUSE_ACTIONS.contains(&self);
        let kind = match self {
            Start | Resume => ButtonKind::Positive,
            #[cfg(not(target_arch = "wasm32"))]
            Quit => ButtonKind::Destructive,
            _ => ButtonKind::Standard,
        };
        let height = if matches!(self, Start | Levels | MainSettings) {
            50.0
        } else {
            34.0
        };
        parent
            .spawn((
                full_width_button(height),
                self,
                ButtonSkin { kind, ..default() },
            ))
            .with_children(|button| {
                if let Some(icon) = icon {
                    button.spawn((
                        icon,
                        UiGlyph,
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(14),
                            width: px(24),
                            height: px(24),
                            align_self: AlignSelf::Center,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                }
                button.spawn((
                    Text::default(),
                    TextFont {
                        font_size: default_font_size(if main { 18.0 } else { 16.0 }),
                        weight: if main {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        },
                        ..default()
                    },
                    TextColor(CONTROL_TEXT),
                    LocalizedText { key },
                ));
            });
    }
}

/// 主菜单的退出按钮只在原生平台显示。
pub(crate) fn spawn_start_menu_buttons(panel: &mut ChildSpawnerCommands) {
    for action in [Start, Levels, MainSettings] {
        action.spawn(panel);
    }
    #[cfg(not(target_arch = "wasm32"))]
    panel
        .spawn(Node {
            width: percent(100),
            height: px(42),
            column_gap: px(12),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|footer| {
            footer
                .spawn(Node {
                    width: px(140),
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|parent| Quit.spawn(parent));
        });
}

/// 暂停菜单的操作范围及展示顺序。
const PAUSE_ACTIONS: &[MenuAction] = &[
    Resume,
    ToggleMode,
    Save,
    SaveAs,
    Export,
    Reset,
    Settings,
    SaveSettings,
    Back,
];

/// 根据暂停菜单的操作表生成按钮。
pub(crate) fn spawn_pause_menu_buttons(panel: &mut ChildSpawnerCommands) {
    for &action in PAUSE_ACTIONS {
        action.spawn(panel);
    }
}

/// 入队后等待后台写完，失败时仍允许重试。自由世界保留手动保存视角的功能。
fn save_disabled_reason(
    save: &SaveState,
    solution: &SolutionState,
    busy: SessionBusy,
) -> Option<&'static str> {
    let status = solution.save_checkpoint.status();
    if busy == SessionBusy::Saving || status == WriteStatus::Pending {
        Some("status.session_saving")
    } else if matches!(
        save.current_kind,
        Some(SaveKind::Puzzle | SaveKind::Solution)
    ) && status == WriteStatus::Committed
        && !solution.dirty
        && !solution.hotbar_dirty
    {
        Some("status.no_save_changes")
    } else {
        None
    }
}

/// 执行前再次检查当前页面与存档权限，避免消费切换前排队的点击。
fn dispatch_menu(
    mut actions: MessageReader<MenuAction>,
    mode: Res<State<GameMode>>,
    mut nav: ResMut<UiNavigation>,
    mut save: ResMut<SaveState>,
    mut solution: ResMut<SolutionState>,
    busy: Res<SessionBusy>,
    builder: Res<BuilderMode>,
    locale: Res<I18n>,
    config: Res<crate::shared::config::GameConfig>,
    touch: Res<crate::shared::touch_profile::TouchProfile>,
    main: Option<Res<UiRootEntity>>,
    playing: Option<Res<PlayingUiRootEntity>>,
    mut commands: Commands,
) {
    let root = playing.map(|r| r.0);
    for &action in actions.read() {
        let pause = PAUSE_ACTIONS.contains(&action);
        if pause != (*mode.get() == GameMode::Playing)
            || (pause && (!nav.is_paused() || busy.is_busy()))
            || action.label(&save, &solution).is_none()
        {
            continue;
        }
        match action {
            Start | Levels => {
                save.set_collection(if action == Levels {
                    SaveCollection::Levels
                } else {
                    SaveCollection::User
                });
                solution.save_list_entry = WorldEntryMode::PlaySolution;
                nav.show_start_menu(StartMenuPage::SaveList);
            }
            MainSettings | Settings => {
                let parent = if pause {
                    root
                } else {
                    main.as_ref().map(|r| r.0)
                };
                nav.mount_panel(&mut commands, parent, UiPanelId::Settings, None, |parent| {
                    crate::game::ui::screens::spawn_settings_panel(
                        &locale,
                        parent,
                        &config,
                        touch.enabled,
                    )
                });
            }
            #[cfg(not(target_arch = "wasm32"))]
            Quit => {
                commands.write_message(AppExit::Success);
            }
            Resume => nav.close_pause(),
            ToggleMode if *builder == BuilderMode::Edit => {
                commands.write_message(session::BeginSolutionPlay);
            }
            ToggleMode => save_before_edit_spec(&locale).open(&mut commands, on_save_before_edit),
            Save if save_disabled_reason(&save, &solution, *busy).is_some() => continue,
            Save if puzzle_save_needs_confirm(&save, &solution) => {
                open_save_puzzle_confirm(&locale, &mut commands, false)
            }
            Save => session::save_current_world(&mut commands),
            SaveAs => open_save_as_new_puzzle_prompt(&locale, &mut commands, false),
            Export => open_export_as_puzzle_prompt(&locale, &mut commands),
            Reset => reset_solution_spec(&locale).open(&mut commands, on_reset_solution),
            SaveSettings => commands.run_system_cached(super::save_settings::mount_save_settings),
            Back if solution.has_unsaved_changes() => {
                return_to_save_list_spec(&locale, save.current_collection())
                    .open(&mut commands, on_return_to_save_list)
            }
            Back => {
                commands
                    .queue(|world: &mut World| session::exit_to_save_list_in_world(world, None));
            }
        }
        if pause {
            break;
        }
    }
}

/// 存档变化时同步可见性和本地化键，语言变化由通用系统刷新。
fn sync_pause_buttons(
    save: Res<SaveState>,
    solution: Res<SolutionState>,
    busy: Res<SessionBusy>,
    mut buttons: Query<(
        Entity,
        Ref<MenuAction>,
        &Children,
        &mut Node,
        Option<&HoverTooltip>,
    )>,
    labels: Query<&LocalizedText>,
    mut commands: Commands,
) {
    for (entity, button, children, mut node, tip) in &mut buttons {
        // 后台写入完成不会修改 ECS 资源，保存按钮在暂停期间单独轮询。
        if !(*button == Save || button.is_added() || save.is_changed() || solution.is_changed()) {
            continue;
        }
        let label = button.label(&save, &solution);
        show_if(&mut node, label.is_some());
        if let Some(mut key) = label {
            if *button == Save {
                let reason = save_disabled_reason(&save, &solution, *busy);
                if let Some(reason) = reason {
                    if tip.is_none_or(|tip| tip.description_key != reason) {
                        commands.entity(entity).insert(disabled_with_reason(reason));
                    }
                    if reason == "status.session_saving" {
                        key = reason;
                    }
                } else if tip.is_some() {
                    commands
                        .entity(entity)
                        .remove::<(DisabledButton, HoverTooltip)>();
                }
            }
            for child in children.iter() {
                if labels.get(child).is_ok_and(|l| l.key != key) {
                    commands.entity(child).insert(LocalizedText { key });
                }
            }
        }
    }
}

/// 注册两个菜单共用的生命周期。
pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    /// 菜单动作先于界面挂载，忙碌遮罩保留到场景切换完成。
    fn build(&self, app: &mut App) {
        use crate::game::schedule::GameSet;
        register_form_actions::<MenuAction>(app, |nav| nav.active_panel().is_none());
        app.add_systems(
            Update,
            // 先按帧初的焦点处理返回，避免弹窗提交后同一个 Esc 又关闭下层页面。
            (
                start_menu_escape.before(super::text_prompt_hotkeys),
                dispatch_menu,
                sync_menu_mounts,
            )
                .chain()
                .in_set(GameSet::Menus),
        )
        .add_systems(
            Update,
            sync_pause_buttons
                .run_if(|nav: Res<UiNavigation>| nav.is_paused())
                .in_set(GameSet::UiFeat),
        );
    }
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
        || close.ui_navigation.prompt_open()
        || close.inline_edit.is_active()
    {
        return;
    }
    let _ = close.dismiss_start_menu_overlay(&mut commands);
}
/// 按当前屏同步挂载主菜单与存档列表
fn sync_menu_mounts(
    playing: Option<Res<PlayingUiRootEntity>>,
    locale: Res<crate::shared::i18n::I18n>,
    mode: Res<State<GameMode>>,
    navigation: Res<UiNavigation>,
    save_state: Res<SaveState>,
    busy: Res<SessionBusy>,
    root: Option<Res<UiRootEntity>>,
    mut mounts: ResMut<UiMountState>,
    mut save_list_render: ResMut<SaveListRenderState>,
    mut commands: Commands,
) {
    let at_menu = *mode.get() == GameMode::StartMenu;
    sync_view(
        &mut commands,
        &mut mounts.pause,
        playing
            .map(|r| r.0)
            .filter(|_| !at_menu && navigation.is_paused()),
        spawn_pause_panel,
    );
    let root = root.map(|r| r.0);
    if at_menu && root.is_none() {
        return;
    }
    // 切到游玩时，保留过渡帧的遮罩直到加载完成。
    if at_menu || !busy.is_busy() {
        sync_view(
            &mut commands,
            &mut mounts.session_busy,
            root.filter(|_| at_menu),
            |parent| spawn_session_busy_overlay(&locale, parent, *busy),
        );
    }
    let page = at_menu.then(|| navigation.start_menu());
    sync_view(
        &mut commands,
        &mut mounts.main_menu,
        root.filter(|_| page == Some(StartMenuPage::Main)),
        spawn_main_menu,
    );
    let list = root.filter(|_| page == Some(StartMenuPage::SaveList));
    if sync_view(&mut commands, &mut mounts.save_list, list, |parent| {
        spawn_save_list(parent, &locale, save_state.collection)
    }) {
        *save_list_render = SaveListRenderState {
            paint_buttons: list.is_some(),
            ..default()
        };
    }
}
