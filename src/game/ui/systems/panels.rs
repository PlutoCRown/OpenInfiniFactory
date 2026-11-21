use bevy::ecs::system::SystemParam;
use bevy::picking::pointer::PointerButton;
use bevy::picking::prelude::{PointerClick, PointerDrag, PointerDragEnd, PointerDragStart};
use bevy::prelude::*;

use crate::game::blocks::BlockPresent;
use crate::game::state::{GameMode, UiPanelId};
use crate::game::ui::components::ui_logical_bounds;
use crate::game::ui::core::confirm_dialog::{ConfirmButtonId, ConfirmDialogState};
use crate::game::ui::core::{StartMenuPage, UiModal};
use crate::game::ui::types::{
    DropdownSurface, InlineTextEditState, OpenBlockPanelDropdown, OpenSettingsDropdown,
    PanelCloseButton, PanelDragState, PanelFlowLayout, PanelPosition, PanelTitleBar,
    PanelVisibility, PanelWindow, PendingKeyBind, TextPromptRoot, TextPromptState, UiHost,
    UiNavigation, UiPanelBinding,
};
use crate::game::world::grid::WorldBlocks;

/// 点击下拉触发器与列表之外的 UI 时关闭所有下拉
pub fn dismiss_dropdowns_on_outside_click(
    click: On<PointerClick>,
    surfaces: Query<(), With<DropdownSurface>>,
    parents: Query<&ChildOf>,
    mut open_block_dropdown: ResMut<OpenBlockPanelDropdown>,
    mut open_settings_dropdown: ResMut<OpenSettingsDropdown>,
) {
    if open_block_dropdown.0.is_none() && open_settings_dropdown.0.is_none() {
        return;
    }

    let mut entity = click.entity;
    loop {
        if surfaces.contains(entity) {
            return;
        }
        let Ok(parent) = parents.get(entity) else {
            break;
        };
        entity = parent.parent();
    }
    open_block_dropdown.0 = None;
    open_settings_dropdown.0 = None;
}

/// 关闭覆盖层所需的 UI 资源集合（权威簇 C4）
#[derive(SystemParam)]
pub struct PanelCloseDeps<'w> {
    pub ui_navigation: ResMut<'w, UiNavigation>,
    pub ui_host: ResMut<'w, UiHost>,
    pub confirm: ResMut<'w, ConfirmDialogState>,
    pub text_prompt: ResMut<'w, TextPromptState>,
    pub open_block_dropdown: ResMut<'w, OpenBlockPanelDropdown>,
    pub open_settings_dropdown: ResMut<'w, OpenSettingsDropdown>,
    pub pending_key_bind: ResMut<'w, PendingKeyBind>,
    pub inline_edit: ResMut<'w, InlineTextEditState>,
    pub drag: ResMut<'w, PanelDragState>,
}

impl PanelCloseDeps<'_> {
    /// 关闭 UiHost 上的活动面板（设置 / 系统方块）
    fn dismiss_active_panel(&mut self, commands: &mut Commands) -> bool {
        let Some(panel) = self.ui_navigation.active_panel() else {
            return false;
        };

        if self.ui_navigation.is_settings_open() {
            self.open_settings_dropdown.0 = None;
            self.pending_key_bind.0 = None;
        }
        self.open_block_dropdown.0 = None;
        self.inline_edit.clear();
        self.ui_host
            .unmount_panel(panel, &mut self.ui_navigation, Some(commands));
        self.drag.clear();
        true
    }

    /// 关闭模态与 UiHost 面板（确认/输入/下拉/设置/方块）
    fn dismiss_modals_and_host_panels(&mut self, commands: &mut Commands) -> bool {
        match self.ui_navigation.modal() {
            Some(UiModal::LevelComplete) => {
                self.ui_navigation.close_modal();
                return true;
            }
            Some(UiModal::ConfirmNextLevel) => {
                self.ui_navigation.open_modal(UiModal::LevelComplete);
                return true;
            }
            _ => {}
        }
        if self.text_prompt.is_open() {
            self.text_prompt.cancel();
            return true;
        }
        if self.confirm.is_open() {
            self.confirm.resolve(ConfirmButtonId::Cancel);
            return true;
        }
        if self.open_block_dropdown.0.is_some() || self.open_settings_dropdown.0.is_some() {
            self.open_block_dropdown.0 = None;
            self.open_settings_dropdown.0 = None;
            return true;
        }
        if self.ui_navigation.tutorial().is_some() {
            self.ui_navigation.close_tutorial();
            return true;
        }
        self.dismiss_active_panel(commands)
    }

    /// 关闭最顶层覆盖 UI（Esc / 关钮共用）
    /// 顺序：输入框 → 确认框 → 下拉 → UiHost 面板 → 背包 → 暂停
    pub fn dismiss_playing_overlay(&mut self, commands: &mut Commands) -> bool {
        if self.dismiss_modals_and_host_panels(commands) {
            return true;
        }
        if self.ui_navigation.is_inventory_open() {
            self.ui_navigation.close_inventory();
            commands.trigger(crate::game::ui::core::runtime::OverlayClosed(
                crate::game::ui::core::runtime::UiOverlay::Inventory,
            ));
            return true;
        }
        if self.ui_navigation.is_paused() {
            self.ui_navigation.close_pause();
            return true;
        }
        false
    }

    /// 主菜单 Esc：先关模态/设置，再从存档列表退回主菜单
    pub fn dismiss_start_menu_overlay(&mut self, commands: &mut Commands) -> bool {
        if self.dismiss_modals_and_host_panels(commands) {
            return true;
        }
        if self.ui_navigation.start_menu() == StartMenuPage::SaveList {
            self.ui_navigation.show_start_menu(StartMenuPage::Main);
            return true;
        }
        false
    }
}

/// 按导航状态同步显隐，并恢复未拖动面板的默认布局。
pub fn update_panel_visibility(
    mode: Res<State<GameMode>>,
    ui_navigation: Res<UiNavigation>,
    world: Res<WorldBlocks>,
    mut open_block_dropdown: ResMut<OpenBlockPanelDropdown>,
    mut primed: Local<bool>,
    added_visibility: Query<(), Added<PanelVisibility>>,
    added_binding: Query<(), Added<UiPanelBinding>>,
    added_window: Query<(), Added<PanelWindow>>,
    mut nodes: ParamSet<(
        Query<(&PanelVisibility, &mut Node)>,
        Query<(&UiPanelBinding, &mut Node)>,
        Query<
            (
                &mut Node,
                &mut Visibility,
                &mut PanelPosition,
                &mut UiTransform,
                Option<&PanelFlowLayout>,
            ),
            (With<PanelWindow>, Without<TextPromptRoot>),
        >,
    )>,
) {
    let active_panel = ui_navigation.active_panel();
    if open_block_dropdown.0.is_some()
        && !active_block_has_panel(&ui_navigation, &world, active_panel)
    {
        open_block_dropdown.0 = None;
    }

    let dirty = !*primed
        || mode.is_changed()
        || ui_navigation.is_changed()
        || !added_visibility.is_empty()
        || !added_binding.is_empty()
        || !added_window.is_empty();
    if !dirty {
        return;
    }
    *primed = true;

    let mode = mode.get();
    for (visibility, mut style) in &mut nodes.p0() {
        let next = display_for(panel_visible(*visibility, *mode, &ui_navigation));
        if style.display != next {
            style.display = next;
        }
    }

    for (binding, mut style) in &mut nodes.p1() {
        let next = display_for(active_panel == Some(binding.0));
        if style.display != next {
            style.display = next;
        }
    }

    for (mut style, mut visibility, mut position, mut transform, flow) in &mut nodes.p2() {
        let flow = flow.is_some();
        if style.display == Display::None {
            position.dragged = false;
            reset_panel_layout(&mut style, &mut transform, flow);
            visibility.set_if_neq(Visibility::Hidden);
        } else if position.dragged {
            visibility.set_if_neq(Visibility::Visible);
        } else {
            reset_panel_layout(&mut style, &mut transform, flow);
            visibility.set_if_neq(Visibility::Visible);
        }
    }
}

pub fn panel_close_clicked(
    mut click: On<PointerClick>,
    mut close: PanelCloseDeps,
    mut commands: Commands,
    close_buttons: Query<(), With<PanelCloseButton>>,
) {
    if click.button != PointerButton::Primary || close_buttons.get(click.entity).is_err() {
        return;
    }
    click.propagate(false);
    close.dismiss_playing_overlay(&mut commands);
}

/// 标题栏开始拖动时保存实际布局位置，并清除初始居中变换。
pub fn panel_drag_started(
    mut event: On<PointerDragStart>,
    title_bars: Query<&ChildOf, With<PanelTitleBar>>,
    mut panels: Query<
        (
            &mut Node,
            &ComputedNode,
            &UiGlobalTransform,
            &mut UiTransform,
            &mut PanelPosition,
            Option<&ChildOf>,
        ),
        With<PanelWindow>,
    >,
    geometry: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut drag: ResMut<PanelDragState>,
) {
    if event.button != PointerButton::Primary || event.entity != event.original_event_target() {
        return;
    }
    let Ok(panel) = title_bars.get(event.entity) else {
        return;
    };
    let panel_entity = panel.parent();
    let Ok((mut style, computed, transform, mut local_transform, mut position, parent)) =
        panels.get_mut(panel_entity)
    else {
        return;
    };
    let origin = parent
        .and_then(|parent| geometry.get(parent.parent()).ok())
        .map(|(computed, transform)| ui_logical_bounds(computed, transform).min)
        .unwrap_or(Vec2::ZERO);
    let top_left = ui_logical_bounds(computed, transform).min - origin;
    style.position_type = PositionType::Absolute;
    style.left = Val::Px(top_left.x);
    style.top = Val::Px(top_left.y);
    style.right = Val::Auto;
    style.bottom = Val::Auto;
    style.margin = UiRect::ZERO;
    *local_transform = UiTransform::IDENTITY;
    position.dragged = true;
    drag.panel = Some(panel_entity);
    drag.pointer = Some(event.pointer.id);
    event.propagate(false);
}

/// 拖动增量换算成 UI 布局单位，避免缩放与居中位移造成跳跃。
pub fn panel_dragged(
    mut event: On<PointerDrag>,
    mut drag: ResMut<PanelDragState>,
    ui_scale: Res<UiScale>,
    mut panels: Query<&mut Node, With<PanelWindow>>,
) {
    if event.button != PointerButton::Primary || drag.pointer != Some(event.pointer.id) {
        return;
    }
    let Some(panel) = drag.panel else {
        return;
    };
    let Ok(mut style) = panels.get_mut(panel) else {
        drag.clear();
        return;
    };
    let (Val::Px(left), Val::Px(top)) = (style.left, style.top) else {
        drag.clear();
        return;
    };
    let delta = event.delta / ui_scale.0.max(0.01);
    style.left = Val::Px((left + delta.x).max(10.0));
    style.top = Val::Px((top + delta.y).max(10.0));
    event.propagate(false);
}

/// 仅由当前拖动指针结束面板拖拽。
pub fn panel_drag_ended(mut event: On<PointerDragEnd>, mut drag: ResMut<PanelDragState>) {
    if event.button == PointerButton::Primary && drag.pointer == Some(event.pointer.id) {
        event.propagate(false);
        drag.clear();
    }
}

fn panel_visible(
    visibility: PanelVisibility,
    mode: GameMode,
    ui_navigation: &UiNavigation,
) -> bool {
    match visibility {
        PanelVisibility::StartMenuPage(screen) => {
            mode == GameMode::StartMenu && ui_navigation.start_menu() == screen
        }
        PanelVisibility::PauseMenu => mode == GameMode::Playing && ui_navigation.is_paused(),
        PanelVisibility::Inventory => {
            mode == GameMode::Playing && ui_navigation.is_inventory_open()
        }
        PanelVisibility::ConfirmDialog => {
            ui_navigation.modal() == Some(crate::game::ui::core::UiModal::Confirm)
        }
    }
}

fn active_block_has_panel(
    ui_navigation: &UiNavigation,
    world: &WorldBlocks,
    active_panel: Option<UiPanelId>,
) -> bool {
    let Some(pos) = ui_navigation.active_block_pos() else {
        return false;
    };
    world
        .system_blocks()
        .get(&pos)
        .or_else(|| world.blocks().get(&pos))
        .and_then(|block| block.kind.ui_panel())
        == active_panel
}

fn display_for(visible: bool) -> Display {
    if visible {
        Display::Flex
    } else {
        Display::None
    }
}

/// 未拖动的普通面板以中心定位，流式面板恢复父级布局。
fn reset_panel_layout(style: &mut Node, transform: &mut UiTransform, flow: bool) {
    let next = Node {
        left: if flow { Val::Auto } else { Val::Percent(50.0) },
        top: if flow { Val::Auto } else { Val::Percent(50.0) },
        right: Val::Auto,
        bottom: Val::Auto,
        margin: UiRect::ZERO,
        position_type: if flow {
            PositionType::Relative
        } else {
            PositionType::Absolute
        },
        ..style.clone()
    };
    if *style != next {
        *style = next;
    }
    let next_transform = if flow {
        UiTransform::IDENTITY
    } else {
        UiTransform::from_translation(Val2::percent(-50.0, -50.0))
    };
    if *transform != next_transform {
        *transform = next_transform;
    }
}

pub fn update_ui_layers(
    ui_navigation: Res<UiNavigation>,
    editor_open: Option<Res<crate::game::ui::features::virtual_remote::VirtualLayoutEditorOpen>>,
    mut primed: Local<bool>,
    mut last_editor_open: Local<bool>,
    // 不能用 Added<GlobalZIndex>：会与下面的 &mut GlobalZIndex 触发 B0001
    added: Query<(), Or<(Added<UiPanelBinding>, Added<PanelVisibility>)>>,
    mut layered_nodes: Query<(
        &mut GlobalZIndex,
        Option<&UiPanelBinding>,
        Option<&PanelVisibility>,
    )>,
) {
    const BASE_LAYER: i32 = 100;
    const LAYOUT_EDITOR_CONFIRM_Z: i32 = 60_000;

    let editor_flag = editor_open.as_ref().is_some_and(|open| open.0);
    let dirty = !*primed
        || ui_navigation.is_changed()
        || editor_flag != *last_editor_open
        || editor_open.as_ref().is_some_and(|open| open.is_changed())
        || !added.is_empty();
    *last_editor_open = editor_flag;
    if !dirty {
        return;
    }
    *primed = true;

    let top_panel_z = ui_navigation
        .top_modal_layer()
        .map(panel_layer_z)
        .unwrap_or(PANEL_LAYER_BASE);
    let confirm_z = if ui_navigation.modal() == Some(crate::game::ui::core::UiModal::Confirm) {
        if editor_flag {
            LAYOUT_EDITOR_CONFIRM_Z
        } else {
            top_panel_z + CONFIRM_LAYER_STEP
        }
    } else {
        PANEL_LAYER_BASE
    };
    for (mut z, binding, visibility) in &mut layered_nodes {
        let next = if visibility == Some(&PanelVisibility::ConfirmDialog) {
            confirm_z
        } else if let Some(binding) = binding {
            ui_navigation
                .panel_layer(binding.0)
                .map(panel_layer_z)
                .unwrap_or(PANEL_LAYER_BASE)
        } else if visibility.is_some() {
            BASE_LAYER
        } else {
            continue;
        };
        if z.0 != next {
            z.0 = next;
        }
    }
}

const PANEL_LAYER_BASE: i32 = 1_000;
const PANEL_LAYER_STEP: i32 = 20;
const CONFIRM_LAYER_STEP: i32 = 20;

fn panel_layer_z(layer: usize) -> i32 {
    PANEL_LAYER_BASE + layer as i32 * PANEL_LAYER_STEP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::ui::components::{panel_bundle_auto, panel_title_bar, panel_title_label};
    use crate::game::ui::core::UiPanelContext;
    use crate::shared::i18n::{I18n, Language};
    use bevy::asset::{AssetApp, AssetPlugin};
    use bevy::camera::{
        ComputedCameraValues, NormalizedRenderTarget, RenderTarget, RenderTargetInfo, Viewport,
    };
    use bevy::picking::{
        DefaultPickingPlugins,
        pointer::{Location, PointerAction, PointerId, PointerInput},
    };
    use bevy::ui_widgets::ButtonPlugin;

    /// 用真实布局与指针命中系统构建面板，保持无窗口、无 GPU。
    fn panel_test_app(scale: f32, flow: bool) -> (App, Entity, Entity, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::input::InputPlugin,
            bevy::window::WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            },
            bevy::transform::TransformPlugin,
            bevy::image::ImagePlugin::default(),
            bevy::mesh::MeshPlugin,
            bevy::camera::visibility::VisibilityPlugin,
            bevy::text::TextPlugin,
            bevy::ui::UiPlugin,
            bevy::state::app::StatesPlugin,
        ))
        .init_asset::<TextureAtlasLayout>()
        .add_plugins((
            DefaultPickingPlugins,
            ButtonPlugin,
            crate::game::ui::components::UiSurfacePlugin,
        ))
        .insert_resource(UiScale(scale))
        .insert_resource(I18n::new(Language::English))
        .insert_resource(crate::game::ui::systems::UiFont(Handle::default()))
        .insert_resource(crate::game::ui::components::UiIconAssets {
            rules: Handle::default(),
            crosshair: Handle::default(),
            edit: Handle::default(),
            delete: Handle::default(),
            close: Handle::default(),
        })
        .init_resource::<PanelDragState>()
        .init_resource::<UiNavigation>()
        .init_resource::<WorldBlocks>()
        .init_resource::<OpenBlockPanelDropdown>()
        .init_state::<GameMode>()
        .add_systems(Update, update_panel_visibility)
        .add_observer(panel_drag_started)
        .add_observer(panel_dragged)
        .add_observer(panel_drag_ended);
        app.world_mut()
            .resource_mut::<UiNavigation>()
            .open(UiPanelId::Settings, UiPanelContext::SettingsFromStartMenu);
        app.world_mut().spawn((
            Camera2d,
            bevy::ui::IsDefaultUiCamera,
            RenderTarget::None {
                size: UVec2::new(1000, 800),
            },
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(1000, 800),
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: UVec2::new(1000, 800),
                    ..default()
                }),
                ..default()
            },
        ));
        let root = app
            .world_mut()
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    position_type: PositionType::Absolute,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .id();
        let host = app
            .world_mut()
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(25.0),
                    top: Val::Px(20.0),
                    width: Val::Percent(85.0),
                    height: Val::Percent(85.0),
                    align_items: if flow {
                        AlignItems::Center
                    } else {
                        AlignItems::Default
                    },
                    justify_content: if flow {
                        JustifyContent::Center
                    } else {
                        JustifyContent::Default
                    },
                    ..default()
                },
                ChildOf(root),
                Pickable::IGNORE,
            ))
            .id();
        let panel = app
            .world_mut()
            .spawn((
                panel_bundle_auto(),
                UiPanelBinding(UiPanelId::Settings),
                ChildOf(host),
            ))
            .id();
        app.world_mut().get_mut::<Node>(panel).unwrap().width = Val::Px(200.0);
        if flow {
            app.world_mut().entity_mut(panel).insert(PanelFlowLayout);
        }
        let bar = app
            .world_mut()
            .spawn((panel_title_bar(), ChildOf(panel)))
            .id();
        app.world_mut().get_mut::<Node>(bar).unwrap().height = Val::Px(40.0);
        {
            let _scope = crate::game::ui::access::enter_ui_world(app.world());
            app.world_mut()
                .spawn((panel_title_label("Drag panel"), ChildOf(bar)));
        }
        let close = app
            .world_mut()
            .spawn((
                bevy::ui_widgets::Button,
                PanelCloseButton,
                Node {
                    width: Val::Px(30.0),
                    height: Val::Px(30.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                ChildOf(bar),
            ))
            .id();
        app.world_mut().spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(80.0),
                flex_shrink: 0.0,
                ..default()
            },
            ChildOf(panel),
            Pickable::IGNORE,
        ));
        app.finish();
        app.cleanup();
        for _ in 0..3 {
            app.update();
        }
        (app, host, panel, bar, close)
    }

    /// 内容自适应面板在两种 UI 比例下居中，隐藏并重开后恢复初始位置。
    #[test]
    fn panels_center_and_reopen_at_each_ui_scale() {
        for scale in [1.0, 2.0] {
            for flow in [false, true] {
                let (mut app, host, panel, _, _) = panel_test_app(scale, flow);
                let bounds = |app: &App, entity| {
                    ui_logical_bounds(
                        app.world().get::<ComputedNode>(entity).unwrap(),
                        app.world().get::<UiGlobalTransform>(entity).unwrap(),
                    )
                };
                assert!(
                    (bounds(&app, host).center() - bounds(&app, panel).center()).length() < 1.1,
                    "scale {scale}, flow {flow}"
                );
                assert!(
                    bounds(&app, panel).height() < bounds(&app, host).height() * 0.9,
                    "auto height should fit content"
                );
                app.world_mut()
                    .resource_mut::<UiNavigation>()
                    .close_all_panels();
                app.update();
                app.world_mut()
                    .resource_mut::<UiNavigation>()
                    .open(UiPanelId::Settings, UiPanelContext::SettingsFromStartMenu);
                app.update();
                assert!(
                    (bounds(&app, host).center() - bounds(&app, panel).center()).length() < 1.1
                );
            }
        }
    }

    /// 用同一台正交相机改变布局视口，等文字度量和变换传播完成。
    fn resize_viewport(app: &mut App, width: u32, height: u32, scale: f32) {
        let size = UVec2::new(width, height);
        let world = app.world_mut();
        let (mut camera, mut target) = world
            .query::<(&mut Camera, &mut RenderTarget)>()
            .single_mut(world)
            .unwrap();
        camera.computed.target_info.as_mut().unwrap().physical_size = size;
        camera.viewport.as_mut().unwrap().physical_size = size;
        *target = RenderTarget::None { size };
        world.resource_mut::<UiScale>().0 = scale;
        for _ in 0..4 {
            app.update();
        }
    }

    /// 中英文长按钮在宽屏同排，调整同一窗口和 UI 比例后整颗按钮换行。
    #[test]
    fn modal_buttons_fit_after_resize_and_scale() {
        use crate::game::ui::core::confirm_dialog::*;
        let (mut app, host, _, _, _) = panel_test_app(1.0, false);
        let root = app.world().get::<ChildOf>(host).unwrap().parent();
        app.world_mut().entity_mut(host).despawn();
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/fonts/MiSansVF.ttf"
        ))
        .unwrap();
        let font = app
            .world_mut()
            .resource_mut::<Assets<Font>>()
            .add(Font::from_bytes(bytes));
        app.insert_resource(crate::game::ui::systems::UiFont(font))
            .init_resource::<ConfirmDialogState>()
            .add_message::<crate::game::ui::core::host::UiAction>()
            .add_observer(emit_confirm_dialog_actions)
            .add_systems(
                Update,
                (update_confirm_dialog_ui, crate::game::ui::apply_ui_font),
            );
        app.world_mut()
            .resource_mut::<UiNavigation>()
            .open_modal(crate::game::ui::core::UiModal::Confirm);
        {
            let _scope = crate::game::ui::access::enter_ui_world(app.world());
            app.world_mut()
                .commands()
                .entity(root)
                .with_children(|root| {
                    spawn_confirm_dialog(root, crate::game::ui::core::host::UiInstanceId::SETTINGS);
                });
            app.world_mut().flush();
        }
        for labels in [
            [
                "Save the current solution",
                "Leave without saving",
                "Return to the game",
            ],
            [
                "保存当前关卡的方案",
                "放弃本次修改并退出",
                "返回游戏继续编辑",
            ],
        ] {
            app.world_mut()
                .resource_mut::<ConfirmDialogState>()
                .reset_for_open(ConfirmProps {
                    title: "OpenInfiniFactory".into(),
                    message: "…".into(),
                    confirm_text: labels[0].into(),
                    cancel_text: labels[1].into(),
                    extra: Some(ConfirmExtraButton {
                        text: labels[2].into(),
                        tag: 1,
                    }),
                });
            for (width, height, scale, same_row) in [
                (1440, 900, 1.0, true),
                (680, 390, 1.5, false),
                (1440, 900, 1.0, true),
            ] {
                resize_viewport(&mut app, width, height, scale);
                let world = app.world_mut();
                let bounds: Vec<_> = world
                    .query_filtered::<(&ComputedNode, &UiGlobalTransform), With<ConfirmButtonId>>()
                    .iter(world)
                    .map(|(n, t)| ui_logical_bounds(n, t))
                    .collect();
                let (node, transform) = world
                    .query_filtered::<(&ComputedNode, &UiGlobalTransform), With<PanelVisibility>>()
                    .single(world)
                    .unwrap();
                let panel = ui_logical_bounds(node, transform);
                for button in &bounds {
                    assert!(
                        panel.contains(button.min) && panel.contains(button.max),
                        "{panel:?} {button:?}"
                    );
                }
                assert_eq!(bounds.len(), 3);
                let capacity = width as f32 / scale;
                for (i, b) in bounds.iter().enumerate() {
                    assert!(
                        b.width() > 40.
                            && b.height() > 20.
                            && b.min.x >= -1.
                            && b.max.x <= capacity + 1.,
                        "{labels:?} {capacity} {bounds:?}"
                    );
                    for other in &bounds[i + 1..] {
                        assert!(b.intersect(*other).is_empty());
                    }
                }
                assert_eq!(
                    bounds
                        .iter()
                        .all(|b| (b.min.y - bounds[0].min.y).abs() < 1.),
                    same_row,
                    "{labels:?} {capacity} {bounds:?}"
                );
                let hits: Vec<_> = world
                    .query::<(&ConfirmButtonId, &UiGlobalTransform)>()
                    .iter(world)
                    .map(|(id, t)| (*id, t.translation.trunc()))
                    .collect();
                for (expected, position) in hits {
                    for action in [
                        PointerAction::Move { delta: Vec2::ZERO },
                        PointerAction::Press(PointerButton::Primary),
                        PointerAction::Release(PointerButton::Primary),
                    ] {
                        app.world_mut().write_message(PointerInput::new(
                            PointerId::Mouse,
                            Location {
                                target: NormalizedRenderTarget::None { width, height },
                                position,
                            },
                            action,
                        ));
                        app.update();
                    }
                    let actions: Vec<_> = app
                        .world_mut()
                        .resource_mut::<Messages<crate::game::ui::core::host::UiAction>>()
                        .drain()
                        .collect();
                    assert_eq!(
                        actions.len(),
                        1,
                        "{width} {height} {position:?} {expected:?}"
                    );
                    assert_eq!(
                        actions[0].kind,
                        crate::game::ui::core::host::UiActionKind::ConfirmDialog(expected)
                    );
                }
            }
        }
    }

    /// 真实主菜单在窗口放大后保持正常宽度，首次拖动不能改变菜单尺寸。
    #[test]
    fn main_menu_size_stays_stable_across_resize_and_drag() {
        for scale in [1.0, 2.0] {
            let (mut app, host, _, _, _) = panel_test_app(scale, true);
            let root = app.world().get::<ChildOf>(host).unwrap().parent();
            app.world_mut().entity_mut(host).despawn();
            {
                let _scope = crate::game::ui::access::enter_ui_world(app.world());
                app.world_mut()
                    .commands()
                    .entity(root)
                    .with_children(crate::game::ui::screens::spawn_main_menu);
                app.world_mut().flush();
            }
            for logical_width in [1280.0, 2560.0, 3840.0, 360.0] {
                let size = UVec2::new((logical_width * scale) as u32, (900.0 * scale) as u32);
                {
                    let mut cameras = app.world_mut().query::<(&mut Camera, &mut RenderTarget)>();
                    let (mut camera, mut target) = cameras.single_mut(app.world_mut()).unwrap();
                    camera.computed.target_info.as_mut().unwrap().physical_size = size;
                    camera.viewport.as_mut().unwrap().physical_size = size;
                    *target = RenderTarget::None { size };
                }
                app.world_mut()
                    .resource_mut::<UiNavigation>()
                    .show_start_menu(StartMenuPage::SaveList);
                app.update();
                app.world_mut()
                    .resource_mut::<UiNavigation>()
                    .show_start_menu(StartMenuPage::Main);
                for _ in 0..3 {
                    app.update();
                }
                let panel = app
                    .world_mut()
                    .query::<(Entity, &PanelVisibility)>()
                    .iter(app.world())
                    .find(|(_, visibility)| {
                        **visibility == PanelVisibility::StartMenuPage(StartMenuPage::Main)
                    })
                    .map(|(entity, _)| entity)
                    .unwrap();
                let bar = app
                    .world_mut()
                    .query_filtered::<(Entity, &ChildOf), With<PanelTitleBar>>()
                    .iter(app.world())
                    .find(|(_, parent)| parent.parent() == panel)
                    .map(|(entity, _)| entity)
                    .unwrap();
                let before = app.world().get::<ComputedNode>(panel).unwrap().size() / scale;
                if logical_width >= 1280.0 {
                    assert!(
                        (before.x - 420.0).abs() < 1.1,
                        "width {logical_width}, scale {scale}: menu size {before:?}"
                    );
                } else {
                    assert!(before.x > 250.0 && before.x <= logical_width);
                }
                let bar_bounds = ui_logical_bounds(
                    app.world().get::<ComputedNode>(bar).unwrap(),
                    app.world().get::<UiGlobalTransform>(bar).unwrap(),
                );
                let start = Vec2::new(bar_bounds.min.x + 15.0, bar_bounds.center().y) * scale;
                let movement = Vec2::new(30.0, 20.0);
                for (position, action) in [
                    (start, PointerAction::Move { delta: Vec2::ZERO }),
                    (start, PointerAction::Press(PointerButton::Primary)),
                    (start + movement, PointerAction::Move { delta: movement }),
                    (
                        start + movement,
                        PointerAction::Release(PointerButton::Primary),
                    ),
                ] {
                    app.world_mut().write_message(PointerInput::new(
                        PointerId::Mouse,
                        Location {
                            target: NormalizedRenderTarget::None {
                                width: size.x,
                                height: size.y,
                            },
                            position,
                        },
                        action,
                    ));
                    app.update();
                }
                assert!(
                    app.world().get::<PanelPosition>(panel).unwrap().dragged,
                    "width {logical_width}, scale {scale}: title bar drag was not triggered"
                );
                let after = app.world().get::<ComputedNode>(panel).unwrap().size() / scale;
                assert!(
                    (after - before).length() < 1.1,
                    "width {logical_width}, scale {scale}: menu resized on drag {before:?} -> {after:?}"
                );
            }
        }
    }

    /// 真实鼠标命中标题文字后首帧即可拖动，缩放、流式布局和关闭钮都不干扰拖拽。
    #[test]
    fn native_pointer_drag_moves_scaled_panels_without_jumping() {
        for scale in [1.0, 2.0] {
            for flow in [false, true] {
                let (mut app, _, panel, bar, close) = panel_test_app(scale, flow);
                let initial = app
                    .world()
                    .get::<UiGlobalTransform>(panel)
                    .unwrap()
                    .translation
                    .trunc();
                let bar_bounds = ui_logical_bounds(
                    app.world().get::<ComputedNode>(bar).unwrap(),
                    app.world().get::<UiGlobalTransform>(bar).unwrap(),
                );
                let start = Vec2::new(bar_bounds.min.x + 15.0, bar_bounds.center().y) * scale;
                let movement = Vec2::new(80.0, 40.0);
                for (position, action) in [
                    (start, PointerAction::Move { delta: Vec2::ZERO }),
                    (start, PointerAction::Press(PointerButton::Primary)),
                    (start + movement, PointerAction::Move { delta: movement }),
                ] {
                    app.world_mut().write_message(PointerInput::new(
                        PointerId::Mouse,
                        Location {
                            target: NormalizedRenderTarget::None {
                                width: 1000,
                                height: 800,
                            },
                            position,
                        },
                        action,
                    ));
                    app.update();
                }
                assert_eq!(
                    app.world().resource::<PanelDragState>().panel,
                    Some(panel),
                    "scale {scale}, flow {flow}"
                );
                let moved = app
                    .world()
                    .get::<UiGlobalTransform>(panel)
                    .unwrap()
                    .translation
                    .trunc();
                assert!(
                    (moved - initial - movement).length() < 1.1,
                    "scale {scale}, flow {flow}: {initial:?} -> {moved:?}"
                );
                app.world_mut().write_message(PointerInput::new(
                    PointerId::Mouse,
                    Location {
                        target: NormalizedRenderTarget::None {
                            width: 1000,
                            height: 800,
                        },
                        position: start + movement,
                    },
                    PointerAction::Release(PointerButton::Primary),
                ));
                app.update();
                assert!(app.world().resource::<PanelDragState>().panel.is_none());
                let close_position = app
                    .world()
                    .get::<UiGlobalTransform>(close)
                    .unwrap()
                    .translation
                    .trunc();
                for (position, action) in [
                    (close_position, PointerAction::Move { delta: Vec2::ZERO }),
                    (close_position, PointerAction::Press(PointerButton::Primary)),
                    (
                        close_position + movement,
                        PointerAction::Move { delta: movement },
                    ),
                    (
                        close_position + movement,
                        PointerAction::Release(PointerButton::Primary),
                    ),
                ] {
                    app.world_mut().write_message(PointerInput::new(
                        PointerId::Mouse,
                        Location {
                            target: NormalizedRenderTarget::None {
                                width: 1000,
                                height: 800,
                            },
                            position,
                        },
                        action,
                    ));
                    app.update();
                }
                assert!(app.world().resource::<PanelDragState>().panel.is_none());
                let after_close_drag = app
                    .world()
                    .get::<UiGlobalTransform>(panel)
                    .unwrap()
                    .translation
                    .trunc();
                assert!((after_close_drag - moved).length() < 1.1);
            }
        }
    }
}
