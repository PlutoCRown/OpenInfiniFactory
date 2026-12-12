/// 玩家设置，字段顺序与现有 RON 文件保持一致。
#[derive(Resource, Clone, Serialize, Deserialize)]
pub struct GameConfig {
    pub fov_degrees: f32,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default = "default_gravity_scale")]
    pub gravity_scale: f32,
    #[serde(default = "default_mouse_sensitivity_x")]
    pub mouse_sensitivity_x: f32,
    #[serde(default = "default_mouse_sensitivity_y")]
    pub mouse_sensitivity_y: f32,
    #[serde(default = "default_virtual_controls_opacity")]
    pub virtual_controls_opacity: f32,
    /// 虚拟控件在屏幕左右两侧各自留出的宽度比例，旧配置沿用原位置。
    #[serde(default)]
    pub virtual_controls_margin: f32,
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
    #[serde(default = "default_shadow_resolution")]
    pub shadow_resolution: ShadowResolution,
    #[serde(default = "default_shadows_enabled")]
    pub shadows_enabled: bool,
    /// 桌面三维场景使用屏幕空间反射，按玩家画质偏好保存。
    #[serde(default = "default_screen_space_reflections")]
    pub screen_space_reflections: bool,
    #[serde(default = "default_ssao_quality")]
    pub ssao_quality: ConfigSsaoQuality,
    #[serde(default = "default_gameplay_render_rate")]
    pub gameplay_render_rate: ConfigGameplayRenderRate,
    #[serde(default = "default_vsync_enabled")]
    pub vsync_enabled: bool,
    #[serde(default = "default_skybox_enabled")]
    pub skybox_enabled: bool,
    /// 桌面窗口模式（Web 和移动端忽略）。
    #[serde(default = "default_window_mode")]
    pub window_mode: ConfigWindowMode,
    /// 桌面窗口的普通尺寸、屏幕位置及最大化状态。
    #[serde(default = "default_window_state")]
    pub window_state: Option<WindowState>,
    #[serde(default = "default_language")]
    pub language: Option<Language>,
    #[serde(default = "default_place_selection_mode")]
    pub place_selection_mode: ConfigSelectionMode,
    #[serde(default = "default_delete_selection_mode")]
    pub delete_selection_mode: ConfigSelectionMode,
    #[serde(default = "default_key_bindings")]
    pub key_bindings: KeyBindings,
    #[serde(default = "default_virtual_controls")]
    pub virtual_controls: VirtualControlsLayout,
}

/// 首次启动和重置设置使用相同的配置。
pub const DEFAULT_CONFIG: GameConfig = GameConfig {
    fov_degrees: 70.0,
    ui_scale: 1.0,
    gravity_scale: 1.2,
    mouse_sensitivity_x: 1.0,
    mouse_sensitivity_y: 1.0,
    virtual_controls_opacity: 1.0,
    virtual_controls_margin: 0.0,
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

fn default_ui_scale() -> f32 { DEFAULT_CONFIG.ui_scale }
fn default_gravity_scale() -> f32 { DEFAULT_CONFIG.gravity_scale }
fn default_mouse_sensitivity_x() -> f32 { DEFAULT_CONFIG.mouse_sensitivity_x }
fn default_mouse_sensitivity_y() -> f32 { DEFAULT_CONFIG.mouse_sensitivity_y }
fn default_virtual_controls_opacity() -> f32 { DEFAULT_CONFIG.virtual_controls_opacity }
fn default_master_volume() -> f32 { DEFAULT_CONFIG.master_volume }
fn default_music_volume() -> f32 { DEFAULT_CONFIG.music_volume }
fn default_sfx_volume() -> f32 { DEFAULT_CONFIG.sfx_volume }
fn default_render_scale() -> f32 { DEFAULT_CONFIG.render_scale }
fn default_shadow_resolution() -> ShadowResolution { DEFAULT_CONFIG.shadow_resolution }
fn default_shadows_enabled() -> bool { DEFAULT_CONFIG.shadows_enabled }
fn default_screen_space_reflections() -> bool { DEFAULT_CONFIG.screen_space_reflections }
fn default_ssao_quality() -> ConfigSsaoQuality { DEFAULT_CONFIG.ssao_quality }
fn default_gameplay_render_rate() -> ConfigGameplayRenderRate { DEFAULT_CONFIG.gameplay_render_rate }
fn default_vsync_enabled() -> bool { DEFAULT_CONFIG.vsync_enabled }
fn default_skybox_enabled() -> bool { DEFAULT_CONFIG.skybox_enabled }
fn default_window_mode() -> ConfigWindowMode { DEFAULT_CONFIG.window_mode }
fn default_window_state() -> Option<WindowState> { DEFAULT_CONFIG.window_state }
fn default_language() -> Option<Language> { DEFAULT_CONFIG.language }
fn default_place_selection_mode() -> ConfigSelectionMode { DEFAULT_CONFIG.place_selection_mode }
fn default_delete_selection_mode() -> ConfigSelectionMode { DEFAULT_CONFIG.delete_selection_mode }
fn default_key_bindings() -> KeyBindings { DEFAULT_CONFIG.key_bindings }
fn default_virtual_controls() -> VirtualControlsLayout { DEFAULT_CONFIG.virtual_controls }

impl GameConfig {
    /// 非有限值恢复默认设置，窗口尺寸无效时忽略恢复信息。
    pub fn normalized(mut self) -> Self {
        self.fov_degrees = normalized_value(self.fov_degrees, DEFAULT_CONFIG.fov_degrees, 50.0, 110.0);
        self.ui_scale = normalized_value(self.ui_scale, DEFAULT_CONFIG.ui_scale, UI_SCALE_MIN, UI_SCALE_MAX);
        self.gravity_scale = normalized_value(self.gravity_scale, DEFAULT_CONFIG.gravity_scale, GRAVITY_SCALE_MIN, GRAVITY_SCALE_MAX);
        self.mouse_sensitivity_x = normalized_value(self.mouse_sensitivity_x, DEFAULT_CONFIG.mouse_sensitivity_x, MOUSE_SENSITIVITY_MIN, MOUSE_SENSITIVITY_MAX);
        self.mouse_sensitivity_y = normalized_value(self.mouse_sensitivity_y, DEFAULT_CONFIG.mouse_sensitivity_y, MOUSE_SENSITIVITY_MIN, MOUSE_SENSITIVITY_MAX);
        self.virtual_controls_opacity = normalized_value(self.virtual_controls_opacity, DEFAULT_CONFIG.virtual_controls_opacity, 0.0, 1.0);
        self.virtual_controls_margin = normalized_value(self.virtual_controls_margin, DEFAULT_CONFIG.virtual_controls_margin, 0.0, VIRTUAL_CONTROLS_MARGIN_MAX);
        self.master_volume = normalized_value(self.master_volume, DEFAULT_CONFIG.master_volume, 0.0, 1.0);
        self.music_volume = normalized_value(self.music_volume, DEFAULT_CONFIG.music_volume, 0.0, 1.0);
        self.sfx_volume = normalized_value(self.sfx_volume, DEFAULT_CONFIG.sfx_volume, 0.0, 1.0);
        self.render_scale = normalized_value(self.render_scale, DEFAULT_CONFIG.render_scale, MIN_RENDER_SCALE, 1.0);
        self.window_state = self.window_state.filter(|state| {
            [state.width, state.height].into_iter().all(|v| v.is_finite() && v >= 1.0)
        });
        self
    }
}

/// 对有限数值限幅，损坏的值回退到该设置的默认值。
fn normalized_value(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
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
