impl GameConfig {
    /// 统一校验配置数值，损坏或非有限值回到默认设置。
    pub fn normalized(mut self) -> Self {
        for (value, min, max, default) in [
            (
                &mut self.fov_degrees,
                50.0,
                110.0,
                DEFAULT_CONFIG.fov_degrees,
            ),
            (
                &mut self.render_scale,
                MIN_RENDER_SCALE,
                1.0,
                DEFAULT_CONFIG.render_scale,
            ),
            (
                &mut self.ui_scale,
                UI_SCALE_MIN,
                UI_SCALE_MAX,
                DEFAULT_CONFIG.ui_scale,
            ),
            (
                &mut self.gravity_scale,
                GRAVITY_SCALE_MIN,
                GRAVITY_SCALE_MAX,
                DEFAULT_CONFIG.gravity_scale,
            ),
            (
                &mut self.mouse_sensitivity_x,
                MOUSE_SENSITIVITY_MIN,
                MOUSE_SENSITIVITY_MAX,
                DEFAULT_CONFIG.mouse_sensitivity_x,
            ),
            (
                &mut self.mouse_sensitivity_y,
                MOUSE_SENSITIVITY_MIN,
                MOUSE_SENSITIVITY_MAX,
                DEFAULT_CONFIG.mouse_sensitivity_y,
            ),
            (
                &mut self.virtual_controls_opacity,
                0.0,
                1.0,
                DEFAULT_CONFIG.virtual_controls_opacity,
            ),
            (
                &mut self.master_volume,
                0.0,
                1.0,
                DEFAULT_CONFIG.master_volume,
            ),
            (
                &mut self.music_volume,
                0.0,
                1.0,
                DEFAULT_CONFIG.music_volume,
            ),
            (&mut self.sfx_volume, 0.0, 1.0, DEFAULT_CONFIG.sfx_volume),
        ] {
            *value = if value.is_finite() {
                value.clamp(min, max)
            } else {
                default
            };
        }
        self.window_state = self.window_state.filter(|state| {
            state.width.is_finite()
                && state.height.is_finite()
                && state.width >= 1.0
                && state.height >= 1.0
        });
        self
    }

    pub fn chord(&self, action: ActionKeyName) -> ConfigChord {
        match action {
            ActionKeyName::Undo => self.key_bindings.undo,
            ActionKeyName::Redo => self.key_bindings.redo,
            ActionKeyName::Copy => self.key_bindings.copy,
            ActionKeyName::Paste => self.key_bindings.paste,
            ActionKeyName::ToggleSelectionTool => self.key_bindings.toggle_selection_tool,
            _ => ConfigChord::default_undo(),
        }
    }

    pub fn set_chord(&mut self, action: ActionKeyName, chord: ConfigChord) {
        match action {
            ActionKeyName::Undo => self.key_bindings.undo = chord,
            ActionKeyName::Redo => self.key_bindings.redo = chord,
            ActionKeyName::Copy => self.key_bindings.copy = chord,
            ActionKeyName::Paste => self.key_bindings.paste = chord,
            ActionKeyName::ToggleSelectionTool => self.key_bindings.toggle_selection_tool = chord,
            _ => {}
        }
    }

    pub fn input(&self, action: ActionKeyName) -> ConfigInput {
        match action {
            ActionKeyName::Pause => ConfigInput::Key(self.key_bindings.pause),
            ActionKeyName::Inventory => ConfigInput::Key(self.key_bindings.inventory),
            ActionKeyName::Alternate => ConfigInput::Key(self.key_bindings.alternate),
            ActionKeyName::RotateOrRollback => {
                ConfigInput::Key(self.key_bindings.rotate_or_rollback)
            }
            ActionKeyName::Simulate => ConfigInput::Key(self.key_bindings.simulate),
            ActionKeyName::SimulationStep => ConfigInput::Key(self.key_bindings.simulation_step),
            ActionKeyName::SimulationFast => ConfigInput::Key(self.key_bindings.simulation_fast),
            ActionKeyName::SimulationRollback => {
                ConfigInput::Key(self.key_bindings.simulation_rollback)
            }
            ActionKeyName::Debug => ConfigInput::Key(self.key_bindings.debug),
            ActionKeyName::DebugStructure => ConfigInput::Key(self.key_bindings.debug_structure),
            ActionKeyName::Forward => ConfigInput::Key(self.key_bindings.forward),
            ActionKeyName::Backward => ConfigInput::Key(self.key_bindings.backward),
            ActionKeyName::Left => ConfigInput::Key(self.key_bindings.left),
            ActionKeyName::Right => ConfigInput::Key(self.key_bindings.right),
            ActionKeyName::JumpOrFlyUp => ConfigInput::Key(self.key_bindings.jump_or_fly_up),
            ActionKeyName::FlyDown => ConfigInput::Key(self.key_bindings.fly_down),
            ActionKeyName::Undo
            | ActionKeyName::Redo
            | ActionKeyName::Copy
            | ActionKeyName::Paste
            | ActionKeyName::ToggleSelectionTool => ConfigInput::Key(self.chord(action).key),
            ActionKeyName::Place => self.key_bindings.place,
            ActionKeyName::Delete => self.key_bindings.delete,
            ActionKeyName::Pick => self.key_bindings.pick,
        }
    }

    /// 接受该动作支持的输入，供界面决定是否保存并结束等待。
    pub fn set_input(&mut self, action: ActionKeyName, input: ConfigInput) -> bool {
        match action {
            ActionKeyName::Place => self.key_bindings.place = input,
            ActionKeyName::Delete => self.key_bindings.delete = input,
            ActionKeyName::Pick => self.key_bindings.pick = input,
            _ => {
                let ConfigInput::Key(key) = input else {
                    return false;
                };
                let slot = match action {
                    ActionKeyName::Pause => &mut self.key_bindings.pause,
                    ActionKeyName::Inventory => &mut self.key_bindings.inventory,
                    ActionKeyName::Alternate => &mut self.key_bindings.alternate,
                    ActionKeyName::RotateOrRollback => &mut self.key_bindings.rotate_or_rollback,
                    ActionKeyName::Simulate => &mut self.key_bindings.simulate,
                    ActionKeyName::SimulationStep => &mut self.key_bindings.simulation_step,
                    ActionKeyName::SimulationFast => &mut self.key_bindings.simulation_fast,
                    ActionKeyName::SimulationRollback => &mut self.key_bindings.simulation_rollback,
                    ActionKeyName::Debug => &mut self.key_bindings.debug,
                    ActionKeyName::DebugStructure => &mut self.key_bindings.debug_structure,
                    ActionKeyName::Forward => &mut self.key_bindings.forward,
                    ActionKeyName::Backward => &mut self.key_bindings.backward,
                    ActionKeyName::Left => &mut self.key_bindings.left,
                    ActionKeyName::Right => &mut self.key_bindings.right,
                    ActionKeyName::JumpOrFlyUp => &mut self.key_bindings.jump_or_fly_up,
                    ActionKeyName::FlyDown => &mut self.key_bindings.fly_down,
                    _ => return false,
                };
                *slot = key;
            }
        }
        true
    }
}
