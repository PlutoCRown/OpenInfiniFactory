/// 组合键：修饰键 + 主键（primary_modifier 在 macOS 为 Command，其它平台为 Control）
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConfigChord {
    pub key: ConfigKey,
    pub primary_modifier: bool,
    pub shift: bool,
    pub alt: bool,
}

impl ConfigChord {
    /// 记录主键触发时的平台修饰键状态。
    fn capture(key: ConfigKey, keys: &ButtonInput<KeyCode>) -> Self {
        Self {
            key,
            primary_modifier: primary_modifier_pressed(keys),
            shift: shift_modifier_pressed(keys),
            alt: alt_modifier_pressed(keys),
        }
    }

    /// 检查主键及所有修饰键是否同时匹配。
    pub fn just_triggered(self, keys: &ButtonInput<KeyCode>) -> bool {
        keys.just_pressed(self.key.key_code()) && self == Self::capture(self.key, keys)
    }
}

/// 平台主修饰键的文案与左右键位。
const PRIMARY_MODIFIER: (&str, [KeyCode; 2]) = if cfg!(target_os = "macos") {
    ("Command", [KeyCode::SuperLeft, KeyCode::SuperRight])
} else {
    ("Ctrl", [KeyCode::ControlLeft, KeyCode::ControlRight])
};

/// 使用文本名称，避免界面字体缺少特殊符号。
pub fn primary_modifier_label() -> &'static str {
    PRIMARY_MODIFIER.0
}

/// 判断任意一侧的平台主修饰键是否按下。
pub fn primary_modifier_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed(PRIMARY_MODIFIER.1)
}

/// 判断任意一侧的 Shift 是否按下。
pub fn shift_modifier_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
}

/// 判断任意一侧的 Alt 是否按下。
pub fn alt_modifier_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
}

/// 下拉选项由默认项、显示顺序和本地化标签共同定义。
macro_rules! choices {
    ($(#[$attr:meta])* $name:ident, $default:ident { $($choice:ident => $label:literal),+ $(,)? }) => {
        /// 可持久化的设置档位。
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Reflect, Serialize, Deserialize)]
        $(#[$attr])*
        pub enum $name { $($choice),+ }

        impl Default for $name {
            /// 旧配置缺失时使用指定档位。
            fn default() -> Self { Self::$default }
        }

        impl $name {
            /// 按设置页顺序列出档位。
            pub const ALL: [Self; [$($label),+].len()] = [$(Self::$choice),+];

            /// 返回本地化标签。
            pub fn label_key(self) -> &'static str {
                match self { $(Self::$choice => $label),+ }
            }
        }
    };
}

choices! {
    ConfigSelectionMode, Point {
        Point => "selection_mode.point", Line => "selection_mode.line", Plane => "selection_mode.plane",
    }
}
choices! {
    #[serde(rename_all = "snake_case")]
    ConfigGameplayRenderRate, Fps60 {
        FollowUi => "settings.render_rate.follow_ui", Fps120 => "settings.render_rate.120",
        Fps90 => "settings.render_rate.90", Fps60 => "settings.render_rate.60", Fps30 => "settings.render_rate.30",
    }
}
choices! {
    #[serde(rename_all = "snake_case")]
    ConfigSsaoQuality, Medium {
        Off => "settings.option_off", Low => "settings.ssao.low", Medium => "settings.ssao.medium",
        High => "settings.ssao.high", Ultra => "settings.ssao.ultra",
    }
}
choices! {
    #[serde(rename_all = "snake_case")]
    ConfigWindowMode, Windowed {
        Windowed => "settings.window_mode.windowed", Borderless => "settings.window_mode.borderless",
    }
}

impl ConfigGameplayRenderRate {
    /// 游戏画面帧率独立于界面，跟随界面时没有固定帧率。
    pub fn fps(self) -> Option<f64> {
        match self {
            Self::FollowUi => None,
            Self::Fps120 => Some(120.0),
            Self::Fps90 => Some(90.0),
            Self::Fps60 => Some(60.0),
            Self::Fps30 => Some(30.0),
        }
    }
}

/// 旧配置没有结构调试动作时使用初始按键。
fn default_debug_structure_key() -> ConfigKey {
    DEFAULT_KEY_BINDINGS.debug_structure
}

/// 同一张动作表定义配置字段、初始值、翻译键与配置读写。
macro_rules! bindings {
    (
        actions { $($action:ident = $first:ident => $label:literal,)* }
        simulation { $($sim:ident = $sim_code:ident => $sim_label:literal,)* }
        controls { $($(#[$attr:meta])* $control:ident = $last:ident => $name:literal,)* }
        mouse $buttons:tt
        chords { $($chord:ident = $main:ident, $shift:literal => $clabel:literal,)* }
    ) => {
        // 存档中的枚举顺序与设置页分组顺序不同。
        bindings!(@define
            keys {
                $($action = $first => $label,)*
                $($sim = $sim_code => $sim_label,)*
                $($(#[$attr])* $control = $last => $name,)*
            }
            mouse $buttons
            chords { $($chord = $main, $shift => $clabel,)* }
        );
        impl ActionKeyName {
            /// 通用动作在编辑键之后插入组合键，最后列出调试与移动。
            pub const GENERAL: [Self; [$($label,)* $($clabel,)* $($name,)*].len()] =
                [$(Self::$action,)* $(Self::$chord,)* $(Self::$control,)*];
            /// 模拟动作使用单独的设置页分组。
            pub const SIMULATION: [Self; [$($sim_label,)*].len()] = [$(Self::$sim,)*];
        }
    };
    (@define
        keys { $($(#[$key_meta:meta])* $key:ident = $code:ident => $label:literal),* $(,)? }
        mouse { $($mouse:ident = $button:ident => $mlabel:literal),* $(,)? }
        chords { $($chord:ident = $main:ident, $shift:literal => $clabel:literal),* $(,)? }
    ) => { paste::paste! {
        /// 可重新绑定的键盘、鼠标与组合键。
        #[derive(Clone, Serialize, Deserialize)]
        pub struct KeyBindings {
            $($(#[$key_meta])* pub [<$key:snake>]: ConfigKey,)*
            $(pub [<$mouse:snake>]: ConfigInput,)*
            $(#[serde(default = "ConfigChord::default_" [<$chord:snake>])]
              pub [<$chord:snake>]: ConfigChord,)*
        }

        /// 首次启动及补全旧配置所用的绑定。
        pub const DEFAULT_KEY_BINDINGS: KeyBindings = KeyBindings {
            $([<$key:snake>]: ConfigKey::$code,)*
            $([<$mouse:snake>]: ConfigInput::$button,)*
            $([<$chord:snake>]: ConfigChord::[<default_ $chord:snake>](),)*
        };

        impl Default for KeyBindings {
            /// 使用游戏内置键位。
            fn default() -> Self { DEFAULT_KEY_BINDINGS }
        }

        /// 配置界面与游戏输入共用的动作标识。
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
        pub enum ActionKeyName { $($key,)* $($mouse,)* $($chord,)* }

        impl ActionKeyName {
            /// 鼠标动作按默认绑定顺序排列。
            pub const MOUSE: [Self; [$($mlabel),*].len()] = [$(Self::$mouse),*];

            /// 判断动作是否需要同时记录修饰键。
            pub fn is_chord(self) -> bool { matches!(self, $(Self::$chord)|*) }

            /// 返回设置页动作名称的翻译键。
            pub fn label_key(self) -> &'static str {
                match self {
                    $(Self::$key => concat!("action.", $label),)*
                    $(Self::$mouse => concat!("action.", $mlabel),)*
                    $(Self::$chord => concat!("action.", $clabel),)*
                }
            }
        }

        impl ConfigChord {
            $(/// 使用平台主修饰键创建默认快捷键。
            pub const fn [<default_ $chord:snake>]() -> Self {
                Self { key: ConfigKey::$main, primary_modifier: true, shift: $shift, alt: false }
            })*
        }

        impl GameConfig {
            /// 读取完整快捷键，普通动作沿用撤销键兜底。
            pub fn chord(&self, action: ActionKeyName) -> ConfigChord {
                match action {
                    $(ActionKeyName::$chord => self.key_bindings.[<$chord:snake>],)*
                    _ => ConfigChord::default_undo(),
                }
            }

            /// 仅修改组合键动作。
            pub fn set_chord(&mut self, action: ActionKeyName, chord: ConfigChord) {
                match action {
                    $(ActionKeyName::$chord => self.key_bindings.[<$chord:snake>] = chord,)*
                    _ => {}
                }
            }

            /// 读取动作的主键或鼠标按钮。
            pub fn input(&self, action: ActionKeyName) -> ConfigInput {
                match action {
                    $(ActionKeyName::$key => ConfigInput::Key(self.key_bindings.[<$key:snake>]),)*
                    $(ActionKeyName::$mouse => self.key_bindings.[<$mouse:snake>],)*
                    $(ActionKeyName::$chord => ConfigInput::Key(self.chord(action).key),)*
                }
            }

            /// 拒绝不匹配的输入设备，组合键单独写入。
            pub fn set_input(&mut self, action: ActionKeyName, input: ConfigInput) -> bool {
                match (action, input) {
                    $((ActionKeyName::$mouse, _) => self.key_bindings.[<$mouse:snake>] = input,)*
                    $((ActionKeyName::$key, ConfigInput::Key(key)) => self.key_bindings.[<$key:snake>] = key,)*
                    _ => return false,
                }
                true
            }
        }
    }};
}

bindings! {
    actions {
        Pause = Escape => "pause",
        Inventory = KeyE => "inventory",
        Alternate = KeyC => "alternate",
        RotateOrRollback = KeyR => "rotate",
    }
    simulation {
        Simulate = KeyF => "simulation_start",
        SimulationStep = KeyC => "simulation_step",
        SimulationFast = KeyF => "simulation_fast",
        SimulationRollback = KeyR => "simulation_rollback",
    }
    controls {
        Debug = Slash => "debug",
        #[serde(default = "default_debug_structure_key")] DebugStructure = KeyP => "debug_structure",
        Forward = KeyW => "forward",
        Backward = KeyS => "backward",
        Left = KeyA => "left",
        Right = KeyD => "right",
        JumpOrFlyUp = Space => "jump_or_fly_up",
        FlyDown = ShiftLeft => "fly_down",
    }
    mouse {
        Place = MouseLeft => "place",
        Delete = MouseRight => "delete",
        Pick = MouseMiddle => "pick",
    }
    chords {
        Undo = KeyZ, false => "undo",
        Redo = KeyZ, true => "redo",
        Copy = KeyC, false => "copy",
        Paste = KeyV, false => "paste",
        ToggleSelectionTool = KeyX, false => "toggle_selection_tool",
    }
}

/// 可用按钮独立于各动作的初始绑定，避免更改默认值影响持久化编号。
macro_rules! mouse_buttons {
    ($($button:ident),+) => { paste::paste! {
        /// 普通动作可绑定的输入类型，鼠标编号与捕获顺序相同。
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
        pub enum ConfigInput { Key(ConfigKey), $([<Mouse $button>],)* }

        impl ConfigInput {
            /// 捕获鼠标输入时同时提供引擎按键与存档编号。
            const BUTTONS: &[(MouseButton, Self)] = &[$((MouseButton::$button, Self::[<Mouse $button>])),*];

            /// 仅键盘绑定具有键码。
            pub fn key_code(self) -> Option<KeyCode> {
                match self { Self::Key(key) => Some(key.key_code()), _ => None }
            }

            /// 将持久化鼠标编号还原为引擎按键。
            pub fn mouse_button(self) -> Option<MouseButton> {
                match self { $(Self::[<Mouse $button>] => Some(MouseButton::$button),)* Self::Key(_) => None }
            }

            /// 返回按键和鼠标按钮的显示名。
            pub fn name(self) -> &'static str {
                match self {
                    Self::Key(key) => key.name(),
                    $(Self::[<Mouse $button>] => concat!("Mouse ", stringify!($button)),)*
                }
            }
        }
    }};
}
mouse_buttons!(Left, Right, Middle);

/// 按捕获优先级声明可用按键及其显示名。
macro_rules! config_keys {
    ($($key:ident => $name:literal),* $(,)?) => {
        /// 可持久化的键盘按键。
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
        pub enum ConfigKey { $($key),* }
        /// 同帧按下多个键时按此顺序捕获。
        const CONFIG_KEYS: &[ConfigKey] = &[$(ConfigKey::$key),*];

        impl ConfigKey {
            /// 转换为引擎按键。
            pub fn key_code(self) -> KeyCode { match self { $(Self::$key => KeyCode::$key),* } }
            /// 判断是否仅用于修饰组合键。
            pub fn is_modifier(self) -> bool { matches!(self, Self::ShiftLeft | Self::ShiftRight) }
            /// 返回键位按钮文案。
            pub fn name(self) -> &'static str { match self { $(Self::$key => $name),* } }
        }
    };
}

config_keys! {
    Escape => "Esc", Space => "Space", ShiftLeft => "Left Shift", ShiftRight => "Right Shift", Slash => "/",
    KeyA => "A", KeyC => "C", KeyD => "D", KeyE => "E", KeyF => "F", KeyI => "I",
    KeyP => "P", KeyR => "R", KeyS => "S", KeyV => "V", KeyW => "W", KeyX => "X", KeyZ => "Z",
    Digit1 => "1", Digit2 => "2", Digit3 => "3", Digit4 => "4", Digit5 => "5",
    Digit6 => "6", Digit7 => "7", Digit8 => "8", Digit9 => "9",
}
