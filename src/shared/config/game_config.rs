pub const DEFAULT_KEY_BINDINGS: KeyBindings = KeyBindings {
    pause: ConfigKey::Escape,
    inventory: ConfigKey::KeyE,
    alternate: ConfigKey::KeyC,
    rotate_or_rollback: ConfigKey::KeyR,
    simulate: ConfigKey::KeyF,
    simulation_step: ConfigKey::KeyC,
    simulation_fast: ConfigKey::KeyF,
    simulation_rollback: ConfigKey::KeyR,
    debug: ConfigKey::Slash,
    debug_structure: ConfigKey::KeyP,
    forward: ConfigKey::KeyW,
    backward: ConfigKey::KeyS,
    left: ConfigKey::KeyA,
    right: ConfigKey::KeyD,
    jump_or_fly_up: ConfigKey::Space,
    fly_down: ConfigKey::ShiftLeft,
    place: ConfigInput::MouseLeft,
    delete: ConfigInput::MouseRight,
    pick: ConfigInput::MouseMiddle,
    undo: ConfigChord::default_undo(),
    redo: ConfigChord::default_redo(),
    copy: ConfigChord::default_copy(),
    paste: ConfigChord::default_paste(),
    toggle_selection_tool: ConfigChord::default_toggle_selection_tool(),
};

pub const DEFAULT_CONFIG: GameConfig = GameConfig {
    fov_degrees: 70.0,
    ui_scale: 1.0,
    gravity_scale: 1.2,
    mouse_sensitivity_x: 1.0,
    mouse_sensitivity_y: 1.0,
    virtual_controls_opacity: 1.0,
    master_volume: 1.0,
    music_volume: 0.0,
    sfx_volume: 1.0,
    render_scale: 1.0,
    shadow_resolution: ShadowResolution::High,
    shadows_enabled: true,
    screen_space_reflections: desktop_reflections_supported(),
    ssao_quality: ConfigSsaoQuality::High,
    gameplay_render_rate: ConfigGameplayRenderRate::Fps60,
    vsync_enabled: true,
    skybox_enabled: true,
    window_mode: ConfigWindowMode::Windowed,
    window_state: None,
    language: None,
    place_selection_mode: ConfigSelectionMode::Point,
    delete_selection_mode: ConfigSelectionMode::Point,
    key_bindings: DEFAULT_KEY_BINDINGS,
    virtual_controls: VirtualControlsLayout::DEFAULT,
};

#[derive(Resource, Clone, Serialize, Deserialize)]
pub struct GameConfig {
    pub fov_degrees: f32,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default = "default_gravity_scale")]
    pub gravity_scale: f32,
    #[serde(default = "default_mouse_sensitivity")]
    pub mouse_sensitivity_x: f32,
    #[serde(default = "default_mouse_sensitivity")]
    pub mouse_sensitivity_y: f32,
    #[serde(default = "default_virtual_controls_opacity")]
    pub virtual_controls_opacity: f32,
    #[serde(default = "default_master_volume")]
    pub master_volume: f32,
    #[serde(default = "default_music_volume")]
    pub music_volume: f32,
    #[serde(default = "default_sfx_volume")]
    pub sfx_volume: f32,
    /// 三维画面相对于目标宽高的渲染倍率。
    #[serde(default = "default_render_scale")]
    pub render_scale: f32,
    /// 每级方向光阴影贴图的边长档位。
    #[serde(default)]
    pub shadow_resolution: ShadowResolution,
    #[serde(default = "default_shadows_enabled")]
    pub shadows_enabled: bool,
    /// 桌面三维场景使用屏幕空间反射，按玩家画质偏好保存。
    #[serde(default = "desktop_reflections_supported")]
    pub screen_space_reflections: bool,
    #[serde(default = "default_ssao_quality")]
    pub ssao_quality: ConfigSsaoQuality,
    #[serde(default = "default_gameplay_render_rate")]
    pub gameplay_render_rate: ConfigGameplayRenderRate,
    #[serde(default = "default_vsync_enabled")]
    pub vsync_enabled: bool,
    #[serde(default = "default_skybox_enabled")]
    pub skybox_enabled: bool,
    /// 桌面窗口模式（Web/移动端忽略）
    #[serde(default)]
    pub window_mode: ConfigWindowMode,
    /// 桌面窗口的普通尺寸、屏幕位置及最大化状态。
    #[serde(default)]
    pub window_state: Option<WindowState>,
    #[serde(default)]
    pub language: Option<Language>,
    #[serde(default)]
    pub place_selection_mode: ConfigSelectionMode,
    #[serde(default)]
    pub delete_selection_mode: ConfigSelectionMode,
    #[serde(default = "default_key_bindings")]
    pub key_bindings: KeyBindings,
    #[serde(default = "default_virtual_controls")]
    pub virtual_controls: VirtualControlsLayout,
}

/// 桌面窗口恢复信息：尺寸使用逻辑像素，位置使用屏幕物理像素。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub position: Option<[i32; 2]>,
    pub maximized: bool,
}

impl Default for GameConfig {
    fn default() -> Self {
        DEFAULT_CONFIG
    }
}

fn default_ui_scale() -> f32 {
    DEFAULT_CONFIG.ui_scale
}

fn default_gravity_scale() -> f32 {
    DEFAULT_CONFIG.gravity_scale
}

fn default_mouse_sensitivity() -> f32 {
    DEFAULT_CONFIG.mouse_sensitivity_x
}

/// 旧配置缺失触控控件透明度时使用默认值
fn default_virtual_controls_opacity() -> f32 {
    DEFAULT_CONFIG.virtual_controls_opacity
}

fn default_master_volume() -> f32 {
    DEFAULT_CONFIG.master_volume
}

fn default_music_volume() -> f32 {
    DEFAULT_CONFIG.music_volume
}

fn default_sfx_volume() -> f32 {
    DEFAULT_CONFIG.sfx_volume
}

/// 未指定倍率的配置保留原生分辨率。
fn default_render_scale() -> f32 {
    DEFAULT_CONFIG.render_scale
}

/// 每级方向光阴影贴图的分辨率。
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowResolution {
    Low,
    Medium,
    #[default]
    High,
}

impl ShadowResolution {
    /// 返回引擎分配的方形贴图边长。
    pub const fn pixels(self) -> usize {
        match self {
            Self::Low => 512,
            Self::Medium => 1024,
            Self::High => 2048,
        }
    }
}

/// 桌面渲染后端支持本项目的延迟反射通道。
pub const fn desktop_reflections_supported() -> bool {
    cfg!(not(any(
        target_arch = "wasm32",
        target_os = "android",
        target_os = "ios"
    )))
}

fn default_shadows_enabled() -> bool {
    DEFAULT_CONFIG.shadows_enabled
}

fn default_ssao_quality() -> ConfigSsaoQuality {
    DEFAULT_CONFIG.ssao_quality
}

fn default_gameplay_render_rate() -> ConfigGameplayRenderRate {
    DEFAULT_CONFIG.gameplay_render_rate
}

fn default_vsync_enabled() -> bool {
    DEFAULT_CONFIG.vsync_enabled
}

fn default_skybox_enabled() -> bool {
    DEFAULT_CONFIG.skybox_enabled
}

fn default_key_bindings() -> KeyBindings {
    DEFAULT_CONFIG.key_bindings
}

fn default_virtual_controls() -> VirtualControlsLayout {
    VirtualControlsLayout::DEFAULT
}
