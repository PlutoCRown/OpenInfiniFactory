//! 每帧游玩输入快照（键盘 ∪ 虚拟摇杆）

use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;

use crate::game::player::controller::MouseLookBaseline;
use crate::shared::config::{ActionKeyName, GameConfig};
use crate::shared::touch_profile::TouchProfile;

/// 离散动作的按下边沿
#[derive(Clone, Copy, Debug, Default)]
pub struct ActionPulse {
    pub just_pressed: bool,
    pub pressed: bool,
    pub just_released: bool,
}

impl ActionPulse {
    /// 保留触控边沿，同时接受键盘或鼠标的持续按压和释放。
    fn merge<T: Copy + Eq + std::hash::Hash + Send + Sync + 'static>(
        &mut self,
        buttons: &ButtonInput<T>,
        key: T,
    ) {
        self.just_pressed |= buttons.just_pressed(key);
        self.pressed |= buttons.pressed(key);
        self.just_released |= buttons.just_released(key);
    }
}

/// 本帧游玩输入（由键盘与虚拟摇杆共同写入）
#[derive(Resource, Clone, Debug, Default)]
pub struct GameplayInputState {
    pub move_axis: Vec2,
    pub look_delta: Vec2,
    pub jump: ActionPulse,
    pub fly_up: bool,
    pub fly_down: bool,
    pub place: ActionPulse,
    pub delete: ActionPulse,
    pub pick: ActionPulse,
    pub cancel_edit_gesture: bool,
    pub open_block_config: bool,
    pub pause: bool,
    pub inventory: bool,
    pub rotate: bool,
    pub alternate: bool,
    pub simulate: bool,
    pub sim_step: bool,
    pub sim_fast: bool,
    pub rollback: bool,
}

/// 指针事件写入下一次采集的增量，消费后立即腾空，不改动本帧游玩快照。
#[derive(Resource, Default, Deref, DerefMut)]
pub(crate) struct VirtualInput(pub GameplayInputState);

/// 从键盘鼠标采集并与虚拟摇杆合并
pub(super) fn gather_gameplay_input(
    launch: Option<Res<crate::shared::launch::LaunchOptions>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut mouse_motion: MessageReader<MouseMotion>,
    mut look_baseline: ResMut<MouseLookBaseline>,
    config: Res<GameConfig>,
    touch: Res<TouchProfile>,
    mut pending: ResMut<VirtualInput>,
    mut input: ResMut<GameplayInputState>,
) {
    let mut frame = std::mem::take(&mut pending.0);
    // 基准画面只接受 HTTP 控制，防止焦点变化或实际键鼠输入改变测量视角。
    if launch.is_some_and(|launch| launch.benchmark_render) {
        mouse_motion.clear();
        *input = GameplayInputState::default();
        return;
    }
    let bindings = &config.key_bindings;
    let held = |key| f32::from(keys.pressed(key));
    let movement = Vec2::new(
        held(bindings.right.key_code()) - held(bindings.left.key_code()),
        held(bindings.forward.key_code()) - held(bindings.backward.key_code()),
    );
    frame.move_axis = (movement + frame.move_axis).clamp_length_max(1.);
    frame.jump.merge(&keys, bindings.jump_or_fly_up.key_code());
    frame.fly_up |= keys.pressed(bindings.jump_or_fly_up.key_code());
    frame.fly_down |= keys.pressed(bindings.fly_down.key_code());
    frame.pause |= keys.just_pressed(bindings.pause.key_code());
    frame.inventory |= keys.just_pressed(bindings.inventory.key_code());
    frame.rotate |= keys.just_pressed(bindings.rotate_or_rollback.key_code());
    frame.alternate |= keys.just_pressed(bindings.alternate.key_code());
    frame.simulate |= keys.just_pressed(bindings.simulate.key_code());
    frame.sim_step |= keys.just_pressed(bindings.simulation_step.key_code());
    frame.sim_fast |= keys.pressed(bindings.simulation_fast.key_code());
    frame.rollback |= keys.just_pressed(bindings.simulation_rollback.key_code());

    if touch.enabled {
        mouse_motion.clear();
    } else {
        for (pulse, action, fallback) in [
            (&mut frame.place, ActionKeyName::Place, MouseButton::Left),
            (&mut frame.delete, ActionKeyName::Delete, MouseButton::Right),
            (&mut frame.pick, ActionKeyName::Pick, MouseButton::Middle),
        ] {
            let button = config.input(action).mouse_button().unwrap_or(fallback);
            pulse.merge(&mouse_buttons, button);
        }
        let mut look_delta = Vec2::ZERO;
        for event in mouse_motion.read() {
            if look_baseline.resync_on_next_motion {
                if event.delta != Vec2::ZERO {
                    // 丢掉回中并进的那次位移，基准视为已在中心
                    look_baseline.resync_on_next_motion = false;
                }
                continue;
            }
            look_delta += event.delta;
        }
        frame.look_delta += look_delta;
    }
    *input = frame;
}
