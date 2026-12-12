//! 虚拟遥感触摸输入与显隐

use VirtualControlId::*;
use bevy::picking::pointer::{PointerButton, PointerId};
use bevy::picking::prelude::{PointerCancel, PointerDrag, PointerPress, PointerRelease};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::game::blocks::BlockPresent;
use crate::game::input::VirtualInput;
use crate::game::state::{
    BuilderMode, PlacementState, SimulationState, SolutionState, WorldEntryMode,
};
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::ui::components::UiIcon;
use crate::game::ui::types::{AreaKind, InventoryItem, InventoryItems};
use crate::game::world::grid::WorldBlocks;
use crate::game::world::rendering::BlockIconAssets;
use crate::shared::config::{GameConfig, VirtualControlId};
use crate::shared::i18n::I18n;
use crate::shared::touch_profile::TouchProfile;

use super::editor::VirtualLayoutEditor;
use super::spawn::{
    control_node, control_ref_size, control_style, height_unit, knob_color, knob_node,
};
use super::{AlternatePreview, Hud, Knob, LandscapeHint, Target};

/// 按捕获顺序保留每根手指或鼠标的位置，同一键可由多指同时按住。
#[derive(Resource, Default)]
pub(super) struct RemoteInput(Vec<Contact>);

/// 每根指针只维护自己的起点和最新位置。
struct Contact {
    id: PointerId,
    target: Target,
    origin: Vec2,
    pos: Vec2,
}

impl RemoteInput {
    /// 任意指针仍在按住时，控件保持按下。
    fn held(&self, id: VirtualControlId) -> bool {
        self.0.iter().any(|p| p.target == Target::Button(id))
    }

    /// 系统取消、控件外松开和正常释放都在最后一根手指离开后发送边沿。
    fn release(&mut self, id: PointerId, input: &mut VirtualInput) -> Option<Target> {
        let index = self.0.iter().position(|p| p.id == id)?;
        let target = self.0.remove(index).target;
        match target {
            Target::Button(Place) if !self.held(Place) => input.place.just_released = true,
            Target::Button(Delete) if !self.held(Delete) => input.delete.just_released = true,
            _ => {}
        }
        Some(target)
    }

    /// 批量结束在界面外抬起或被编辑手势取消的指针。
    fn release_where(&mut self, input: &mut VirtualInput, ended: impl Fn(&Contact) -> bool) {
        while let Some(pointer) = self.0.iter().find(|p| ended(p)) {
            self.release(pointer.id, input);
        }
    }
}

/// 本帧输入和绘制共用一份按压状态与归一化的摇杆位移。
#[derive(Resource, Default, PartialEq)]
pub(super) struct ControlState {
    pressed: [bool; VirtualControlId::ALL.len()],
    stick: Vec2,
}

/// 摇杆中心死区。
const JOYSTICK_DEADZONE: f32 = 0.18;
/// 跳跃键滑动切换飞行的阈值。
const FLY_SWIPE_THRESHOLD: f32 = 24.0;
/// 拖动视角的灵敏度。
const LOOK_SENSITIVITY: f32 = 1.5;

/// 按下和释放边沿由事件写入，持续状态每帧从指针重算，随后由 InputGather 消费。
pub(super) fn update_virtual_remote_input(
    touch: Res<TouchProfile>,
    editor: Option<Res<VirtualLayoutEditor>>,
    touches: Res<Touches>,
    mouse: Res<ButtonInput<MouseButton>>,
    config: Res<GameConfig>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut input: ResMut<VirtualInput>,
    mut runtime: ResMut<RemoteInput>,
    mut state: ResMut<ControlState>,
) {
    if !touch.enabled || editor.is_some() {
        state.set_if_neq(default());
        runtime.0.clear();
        input.move_axis = Vec2::ZERO;
        input.look_delta = Vec2::ZERO;
        input.jump = default();
        input.fly_up = false;
        input.fly_down = false;
        input.place = default();
        input.delete = default();
        return;
    }
    runtime.release_where(&mut input, |p| match p.id {
        PointerId::Mouse => mouse.just_released(MouseButton::Left),
        PointerId::Touch(id) => touches.get_pressed(id).is_none(),
        _ => false,
    });
    let mut next = ControlState::default();
    for p in &runtime.0 {
        let Target::Button(id) = p.target else {
            continue;
        };
        next.pressed[id as usize] = true;
        let delta = p.pos - p.origin;
        match id {
            Jump => {
                input.fly_up |= delta.y < -FLY_SWIPE_THRESHOLD;
                input.fly_down |= delta.y > FLY_SWIPE_THRESHOLD;
            }
            Joystick => {
                let radius = control_ref_size(id, config.virtual_controls.transform(id))
                    * height_unit(&windows)
                    * 0.5;
                next.stick = (delta / radius).clamp_length_max(1.0);
            }
            _ => {}
        }
    }
    if next.stick.length() >= JOYSTICK_DEADZONE {
        input.move_axis = Vec2::new(next.stick.x, -next.stick.y);
    }
    input.place.pressed = next.pressed[Place as usize];
    input.delete.pressed = next.pressed[Delete as usize];
    input.jump.pressed = next.pressed[Jump as usize];
    input.sim_fast = next.pressed[SimFast as usize];
    state.set_if_neq(next);
}

/// 捕获游玩触摸，编辑时右半屏按下可取消放置或删除。
pub(super) fn on_virtual_press(
    mut press: On<PointerPress>,
    touch: Res<TouchProfile>,
    editor: Option<ResMut<VirtualLayoutEditor>>,
    locale: Res<I18n>,
    mut commands: Commands,
    gate: GameplayPlayGate,
    placement: Res<PlacementState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    targets: Query<&Target>,
    mut runtime: ResMut<RemoteInput>,
    mut input: ResMut<VirtualInput>,
) {
    if !touch.enabled || press.button != PointerButton::Primary {
        return;
    }
    let Ok(&target) = targets.get(press.entity) else {
        return;
    };
    let pos = press.pointer.position;
    let pointer_id = press.pointer.id;
    if let Some(mut editor) = editor {
        press.propagate(false);
        editor.press(target, pos.x, &locale, &mut commands);
        return;
    }
    if !gate.allows_active_play() {
        return;
    }
    press.propagate(false);
    if matches!(target, Target::Look)
        && placement.edit_gesture.is_some()
        && windows.single().is_ok_and(|w| pos.x >= w.width() * 0.5)
    {
        input.cancel_edit_gesture = true;
        runtime.release_where(&mut input, |p| {
            matches!(p.target, Target::Button(Place | Delete))
        });
        return;
    }
    runtime.release(pointer_id, &mut input);
    match target {
        Target::Button(Place) => input.place.just_pressed = true,
        Target::Button(Delete) => input.delete.just_pressed = true,
        Target::Button(Jump) => input.jump.just_pressed = true,
        _ => {}
    }
    runtime.0.push(Contact {
        id: pointer_id,
        target,
        pos,
        origin: pos,
    });
}

/// 编辑器按命中目标调整布局，游玩时始终按最初捕获的目标处理拖动。
pub(super) fn on_virtual_drag(
    mut drag: On<PointerDrag>,
    touch: Res<TouchProfile>,
    editor: Option<ResMut<VirtualLayoutEditor>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    targets: Query<(&Target, &ComputedNode, &UiGlobalTransform)>,
    mut runtime: ResMut<RemoteInput>,
    mut input: ResMut<VirtualInput>,
) {
    if !touch.enabled || drag.button != PointerButton::Primary {
        return;
    }
    if let Some(mut editor) = editor {
        if let Ok((&target, node, ui)) = targets.get(drag.entity) {
            drag.propagate(false);
            editor.drag(target, &drag, node, ui, height_unit(&windows));
        }
        return;
    }
    let Some(p) = runtime.0.iter_mut().find(|p| p.id == drag.pointer.id) else {
        return;
    };
    drag.propagate(false);
    let delta = drag.pointer.position - std::mem::replace(&mut p.pos, drag.pointer.position);
    if matches!(p.target, Target::Look | Target::Button(Place | Delete)) {
        input.look_delta += delta * LOOK_SENSITIVITY;
    }
}

/// 在原按钮上释放才触发点按动作。
pub(super) fn on_virtual_release(
    mut release: On<PointerRelease>,
    touch: Res<TouchProfile>,
    editor: Option<Res<VirtualLayoutEditor>>,
    gate: GameplayPlayGate,
    targets: Query<&Target>,
    mut runtime: ResMut<RemoteInput>,
    mut input: ResMut<VirtualInput>,
) {
    if !touch.enabled || release.button != PointerButton::Primary {
        return;
    }
    let ended = runtime.release(release.pointer.id, &mut input);
    let released = targets.get(release.entity).ok();
    if editor.is_none()
        && gate.allows_active_play()
        && let Some(Target::Button(control)) = ended
        && released == ended.as_ref()
    {
        match control {
            Pause => input.pause = true,
            Inventory if !gate.simulation.is_active() => input.inventory = true,
            Simulate if gate.simulation.is_active() => input.rollback = true,
            Simulate => input.simulate = true,
            SimStep => input.sim_step = true,
            Rotate => input.rotate = true,
            Alternate => input.alternate = true,
            BlockConfig => input.open_block_config = true,
            _ => {}
        }
    }
    if ended.is_some() || released.is_some() {
        release.propagate(false);
    }
}

/// 触摸被系统取消时释放原控件，但不执行点击动作。
pub(super) fn on_virtual_cancel(
    mut cancel: On<PointerCancel>,
    mut runtime: ResMut<RemoteInput>,
    mut input: ResMut<VirtualInput>,
) {
    if runtime.release(cancel.pointer.id, &mut input).is_some() {
        cancel.propagate(false);
    }
}

/// 共用游玩与预览布局，输入未变时跳过节点写入。
pub(super) fn apply_virtual_control_layout(
    touch: Res<TouchProfile>,
    config: Res<GameConfig>,
    editor: Option<Res<VirtualLayoutEditor>>,
    state: Res<ControlState>,
    mut was_editing: Local<bool>,
    mut controls: Query<(
        Has<Hud>,
        &Target,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
    )>,
    mut knobs: Query<(&mut Node, &mut BackgroundColor), (With<Knob>, Without<Target>)>,
    mut icons: Query<&mut ImageNode>,
    simulation: Res<SimulationState>,
    mut was_simulating: Local<bool>,
    mut commands: Commands,
    added: Query<(), Added<Target>>,
) {
    if !touch.enabled {
        return;
    }
    let editing = editor.is_some();
    let sim_active = !editing && simulation.is_active();
    let mode_changed = std::mem::replace(&mut *was_simulating, sim_active) != sim_active;
    let relayout = std::mem::replace(&mut *was_editing, editing) != editing
        || config.is_changed()
        || !added.is_empty()
        || editor.as_ref().is_some_and(|draft| draft.is_changed());
    if !relayout && !mode_changed && !state.is_changed() {
        return;
    }
    let (layout, opacity, selected) = match &editor {
        Some(draft) => (&draft.layout, 1.0, draft.selected),
        None => (
            &config.virtual_controls,
            config.virtual_controls_opacity.clamp(0.0, 1.0),
            None,
        ),
    };
    for (playing, control, mut node, mut bg, mut border, children) in &mut controls {
        if playing == editing {
            continue;
        }
        let Target::Button(id) = *control else {
            continue;
        };
        if relayout {
            node.set_if_neq(control_node(id, layout, config.virtual_controls_margin));
        }
        let down = state.pressed[id as usize];
        if editing && selected == Some(id) {
            bg.set_if_neq(BackgroundColor(Color::srgba(0.55, 0.72, 0.95, 0.75)));
        } else {
            let (fill, edge) = control_style(down, opacity);
            bg.set_if_neq(fill);
            border.set_if_neq(edge);
        }
        for child in children.iter() {
            if (relayout || mode_changed)
                && let Ok(icon) = icons.get_mut(child)
            {
                icon.map_unchanged(|image| &mut image.color)
                    .set_if_neq(Color::WHITE.with_alpha(opacity));
                if id == Simulate {
                    commands.entity(child).insert(if sim_active {
                        UiIcon::TouchStop
                    } else {
                        UiIcon::PauseResume
                    });
                }
            }
            if let Ok((mut knob, mut knob_bg)) = knobs.get_mut(child) {
                knob.set_if_neq(knob_node(state.stick));
                knob_bg.set_if_neq(knob_color(down, opacity));
            }
        }
    }
}

/// 按游玩、模拟和预览状态控制根层与按键显隐。
pub(super) fn sync_virtual_remote_visibility(
    touch: Res<TouchProfile>,
    gate: GameplayPlayGate,
    placement: Res<PlacementState>,
    builder_mode: Res<BuilderMode>,
    editor: Option<Res<VirtualLayoutEditor>>,
    solution_state: Res<SolutionState>,
    world: Res<WorldBlocks>,
    inventory: Res<InventoryItems>,
    block_icons: Option<Res<BlockIconAssets>>,
    mut preview: Query<&mut ImageNode, With<AlternatePreview>>,
    mut hud: Query<(Option<&Target>, &mut Visibility), With<Hud>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut hints: Query<&mut Node, With<LandscapeHint>>,
) {
    if !touch.enabled {
        return;
    }
    if cfg!(target_arch = "wasm32")
        && let Ok(window) = windows.single()
    {
        for mut node in &mut hints {
            crate::game::ui::components::form::show_if(&mut node, window.height() > window.width());
        }
    }
    let show = editor.is_none() && gate.allows_active_play();
    let sim_active = gate.simulation.is_active();
    let play_mode = *builder_mode == BuilderMode::Play;
    let show_config = show
        && (*builder_mode == BuilderMode::Edit || solution_state.entry == WorldEntryMode::Free)
        && !sim_active
        && placement
            .target
            .and_then(|t| world.system_blocks().get(&t.pos))
            .and_then(|b| b.kind.ui_panel())
            .is_some();

    // 与建造输入一致，框选工具会拦截切换，只有工厂层方块支持变体。
    let alternate = if !show
        || !play_mode
        || sim_active
        || inventory.hotbar[placement.selected] == Some(InventoryItem::Area(AreaKind::Selection))
    {
        None
    } else {
        placement
            .target
            .and_then(|hit| world.blocks().get(&hit.pos))
            .and_then(|block| block.kind.alternate())
            .and_then(|kind| block_icons.as_ref()?.get(kind))
    };
    let show_alternate = alternate.is_some();
    if let Some(handle) = alternate
        && let Ok(image) = preview.single_mut()
    {
        image
            .map_unchanged(|node| &mut node.image)
            .set_if_neq(handle);
    }

    for (control, mut visibility) in &mut hud {
        let visible = match control {
            Some(Target::Button(BlockConfig)) => show_config,
            Some(Target::Button(Alternate)) => show_alternate,
            Some(Target::Button(SimFast | SimStep)) => show && play_mode && sim_active,
            Some(Target::Button(Simulate)) => show && play_mode,
            Some(Target::Button(Rotate)) => show && !sim_active,
            Some(Target::Button(Inventory)) => show && !sim_active,
            _ => show,
        };
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}
