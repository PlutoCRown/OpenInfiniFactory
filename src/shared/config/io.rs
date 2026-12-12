/// 读取持久配置并统一校验数值。
pub fn load_config() -> GameConfig {
    let Some(contents) = persistent_storage::read(persistent_storage::CONFIG_KEY) else {
        let config = GameConfig::default();
        // Web 首次加载完成前不写默认配置，避免覆盖已有设置。
        if persistent_storage::is_ready() {
            save_config(&config);
        }
        return config;
    };
    let mut config = ron::from_str::<GameConfig>(&contents)
        .unwrap_or_else(|error| {
            warn!("Failed to load config: {error}");
            GameConfig::default()
        })
        .normalized();
    // 旧版默认行给右上角菜单留了一格，换边时去掉空位，保留各键的缩放和手调布局。
    let layout = &mut config.virtual_controls;
    if [layout.simulate, layout.sim_fast, layout.sim_step].map(|t| (t.offset_x, t.offset_y))
        == [(110., 24.), (196., 24.), (282., 24.)]
    {
        let defaults = VirtualControlsLayout::DEFAULT;
        layout.simulate.offset_x = defaults.simulate.offset_x;
        layout.sim_fast.offset_x = defaults.sim_fast.offset_x;
        layout.sim_step.offset_x = defaults.sim_step.offset_x;
    }
    config
}

/// 将完整配置序列化后加入写入队列。
pub fn save_config(config: &GameConfig) {
    match ron::ser::to_string_pretty(config, PrettyConfig::default()) {
        Ok(serialized) => {
            persistent_storage::write(persistent_storage::CONFIG_KEY, &serialized);
        }
        Err(error) => warn!("Failed to serialize config: {error}"),
    }
}

/// 浏览器没有可打开的本地配置目录。
#[cfg(target_arch = "wasm32")]
pub fn open_config_folder() {}

/// 打开本地配置目录，必要时先创建。
#[cfg(not(target_arch = "wasm32"))]
pub fn open_config_folder() {
    use std::fs;
    use std::process::Command;

    let dir = crate::shared::platform::saves_directory();
    if let Err(error) = fs::create_dir_all(dir) {
        warn!("Failed to create config directory: {error}");
        return;
    }

    if let Err(error) = Command::new("open").arg(dir).spawn() {
        warn!("Failed to open config folder: {error}");
    }
}

/// 按配置优先级查找按键，录制组合键时跳过修饰键本身。
fn first_pressed(keys: &ButtonInput<KeyCode>, chord: bool) -> Option<ConfigKey> {
    CONFIG_KEYS
        .iter()
        .copied()
        .find(|key| (!chord || !key.is_modifier()) && keys.just_pressed(key.key_code()))
}

/// 捕获首次按下的非修饰键以及当前修饰键。
pub fn chord_from_input(keys: &ButtonInput<KeyCode>) -> Option<ConfigChord> {
    first_pressed(keys, true).map(|key| ConfigChord::capture(key, keys))
}

/// 普通动作也可直接使用 Shift。
pub fn key_from_input(keys: &ButtonInput<KeyCode>) -> Option<ConfigKey> {
    first_pressed(keys, false)
}

/// 优先捕获鼠标按键，再查找键盘输入。
pub fn input_from_buttons(
    keys: &ButtonInput<KeyCode>,
    mouse_buttons: &ButtonInput<MouseButton>,
) -> Option<ConfigInput> {
    ConfigInput::BUTTONS
        .iter()
        .find_map(|&(button, input)| mouse_buttons.just_pressed(button).then_some(input))
        .or_else(|| key_from_input(keys).map(ConfigInput::Key))
}
