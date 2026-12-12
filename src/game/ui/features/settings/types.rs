use bevy::prelude::*;

use crate::shared::config::{
    ActionKeyName, ConfigGameplayRenderRate, ConfigSelectionMode, ConfigSsaoQuality,
    ConfigWindowMode, GRAVITY_SCALE_MAX, GRAVITY_SCALE_MIN, GameConfig, MIN_RENDER_SCALE,
    MOUSE_SENSITIVITY_MAX, MOUSE_SENSITIVITY_MIN, ShadowResolution, UI_SCALE_MAX, UI_SCALE_MIN,
    VIRTUAL_CONTROLS_MARGIN_MAX,
};
use crate::shared::i18n::{I18n, Language};
use ShadowResolution::{High, Low, Medium};

use crate::game::ui::components::form::BoundField;

/// 设置页文字只保存读取绑定，直接定位键位、滑条和下拉框。
#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub enum SettingsText {
    KeyBinding(ActionKeyName),
    DebugHttp,
    Value(SettingsField),
    Switch(SwitchField),
    Dropdown(SettingsDropdown),
}

/// 标识不受表单滚动区域裁切的下拉列表。
#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub struct SettingsDropdownList {
    pub dropdown: SettingsDropdown,
    pub trigger: Entity,
}

/// 从一份清单生成滑条组件标识和配置字段的双向绑定。
macro_rules! slider_fields {
    ($($id:ident => $key:ident, $min:expr, $max:expr, $step:expr;)+) => {
        /// 滑条直接携带对应的配置字段。
        #[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
        pub enum SettingsField { $($id),+ }

        impl SettingsField {
            /// 初值、预览和写入使用同一范围与步长。
            pub fn slider(self) -> BoundField<GameConfig> {
                match self {
                    $(Self::$id => BoundField {
                        get: |s| s.$key,
                        set: |s, v| s.$key = v,
                        min: $min,
                        max: $max,
                        step: $step,
                    }),+
                }
            }
        }
    };
}

slider_fields! {
    Fov => fov_degrees, 50., 110., 1.;
    UiScale => ui_scale, UI_SCALE_MIN, UI_SCALE_MAX, 0.1;
    Gravity => gravity_scale, GRAVITY_SCALE_MIN, GRAVITY_SCALE_MAX, 0.1;
    MouseSensitivityX => mouse_sensitivity_x, MOUSE_SENSITIVITY_MIN, MOUSE_SENSITIVITY_MAX, 0.1;
    MouseSensitivityY => mouse_sensitivity_y, MOUSE_SENSITIVITY_MIN, MOUSE_SENSITIVITY_MAX, 0.1;
    RenderScale => render_scale, MIN_RENDER_SCALE, 1., 0.05;
    VirtualControlsOpacity => virtual_controls_opacity, 0., 1., 0.05;
    VirtualControlsMargin => virtual_controls_margin, 0., VIRTUAL_CONTROLS_MARGIN_MAX, 0.005;
    MasterVolume => master_volume, 0., 1., 0.05;
    MusicVolume => music_volume, 0., 1., 0.05;
    SfxVolume => sfx_volume, 0., 1., 0.05;
}

/// 单选和下拉的选项、读取、写入与选中态使用同一组类型化字段。
macro_rules! choice_fields {
    (
        segmented { $($segment:ident($rt:ty) => $rf:ident, $values:expr;)+ }
        switches { $($switch:ident => $sf:ident;)+ }
        dropdown { $($drop:ident($dt:ty) => $df:ident;)+ }
    ) => {
        /// 行内单选组。
        #[derive(Clone, Copy, Eq, PartialEq)]
        pub enum SegmentGroup { $($segment),+ }

        /// 布尔字段作为开关的双向绑定。
        #[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
        pub enum SwitchField { $($switch),+ }

        impl SwitchField {
            /// 获取当前配置中的开关状态。
            pub fn enabled(self, config: &GameConfig) -> bool {
                match self { $(Self::$switch => config.$sf,)+ }
            }
        }

        /// 需要独立浮层的选项组。
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum SettingsDropdown { Language, $($drop),+ }

        /// 分段与下拉选项携带实际配置值。
        #[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
        pub enum Choice { Language(Language), Switch(SwitchField, bool), $($segment($rt),)+ $($drop($dt)),+ }

        impl SegmentGroup {
            /// 按字段声明顺序逐项生成分段，无需临时选项列表。
            pub fn for_each(self, emit: impl FnMut(Choice)) {
                match self {
                    $(Self::$segment => ($values).into_iter().map(Choice::$segment).for_each(emit),)+
                }
            }
        }

        impl SettingsDropdown {
            /// 下拉列表沿用配置声明的顺序。
            pub fn for_each(self, emit: impl FnMut(Choice)) {
                match self {
                    Self::Language => Language::ALL.into_iter().map(Choice::Language).for_each(emit),
                    $(Self::$drop => <$dt>::ALL.into_iter().map(Choice::$drop).for_each(emit),)+
                }
            }

            /// 语言未显式设置时跟随本次启动实际使用的语言。
            fn current(self, locale: &I18n, config: &GameConfig) -> Choice {
                match self {
                    Self::Language => Choice::Language(config.language.unwrap_or_else(|| locale.language())),
                    $(Self::$drop => Choice::$drop(config.$df),)+
                }
            }
        }

        impl Choice {
            /// 仅分段选项需要选中外观。
            pub fn selected(self, config: &GameConfig) -> bool {
                match self {
                    $(Self::$segment(v) => config.$rf == v,)+
                    _ => false,
                }
            }

            /// 将点击时携带的值写回对应字段。
            pub fn apply(self, config: &mut GameConfig) {
                match self {
                    Self::Language(v) => config.language = Some(v),
                    Self::Switch(field, value) => match field { $(SwitchField::$switch => config.$sf = value,)+ },
                    $(Self::$segment(v) => config.$rf = v,)+
                    $(Self::$drop(v) => config.$df = v,)+
                }
            }
        }
    };
}

choice_fields! {
    segmented {
        Place(ConfigSelectionMode) => place_selection_mode, ConfigSelectionMode::ALL;
        Delete(ConfigSelectionMode) => delete_selection_mode, ConfigSelectionMode::ALL;
        Resolution(ShadowResolution) => shadow_resolution, [Low, Medium, High];
    }
    switches {
        Shadows => shadows_enabled;
        Reflections => screen_space_reflections;
        Vsync => vsync_enabled;
        Skybox => skybox_enabled;
    }
    dropdown {
        Ssao(ConfigSsaoQuality) => ssao_quality;
        GameplayRenderRate(ConfigGameplayRenderRate) => gameplay_render_rate;
        WindowMode(ConfigWindowMode) => window_mode;
    }
}

impl Choice {
    /// 按钮和当前值共用显示文案，语言名称始终使用原文。
    pub fn label(self, locale: &I18n) -> String {
        use Choice::*;
        let key = match self {
            Language(v) => return v.native_name().to_owned(),
            Resolution(v) => return v.pixels().to_string(),
            Place(v) | Delete(v) => v.label_key(),
            Switch(_, v) => {
                if v {
                    "settings.option_on"
                } else {
                    "settings.option_off"
                }
            }
            Ssao(v) => v.label_key(),
            GameplayRenderRate(v) => v.label_key(),
            WindowMode(v) => v.label_key(),
        };
        locale.t(key).to_owned()
    }
}

impl SettingsDropdown {
    /// 仅在待生效语言与当前语言不同时显示重启提示。
    pub fn trigger_label(self, locale: &I18n, config: &GameConfig) -> String {
        let choice = self.current(locale, config);
        if let Choice::Language(pending) = choice
            && pending != locale.language()
        {
            return locale.fmt(
                "settings.language_pending_restart",
                &[("lang", pending.native_name())],
            );
        }
        choice.label(locale)
    }
}

/// 行内控件支持滑条、下拉、分段和开关。
#[derive(Clone, Copy)]
pub enum SettingsControl {
    Slider(SettingsField),
    Dropdown(SettingsDropdown),
    Segmented(SegmentGroup),
    Switch(SwitchField),
}

/// 每个字段绑定一个文案键与控件，数值范围由字段自身定义。
pub type SettingsItem = (&'static str, SettingsControl);

use SettingsControl::*;
use SettingsField::{
    Fov, Gravity, MasterVolume, MouseSensitivityX, MouseSensitivityY, MusicVolume, RenderScale,
    SfxVolume, VirtualControlsMargin, VirtualControlsOpacity,
};

/// 游玩与输入相关的设置。
pub const GAMEPLAY_SETTINGS: &[SettingsItem] = &[
    ("settings.fov", Slider(Fov)),
    ("settings.ui_scale_label", Slider(SettingsField::UiScale)),
    ("settings.gravity", Slider(Gravity)),
    ("settings.mouse_sensitivity_x", Slider(MouseSensitivityX)),
    ("settings.mouse_sensitivity_y", Slider(MouseSensitivityY)),
    ("settings.language", Dropdown(SettingsDropdown::Language)),
    (
        "settings.place_selection_mode",
        Segmented(SegmentGroup::Place),
    ),
    (
        "settings.delete_selection_mode",
        Segmented(SegmentGroup::Delete),
    ),
];

/// 渲染与窗口相关的设置。
pub const GRAPHICS_SETTINGS: &[SettingsItem] = &[
    ("settings.render_scale", Slider(RenderScale)),
    ("settings.shadows", Switch(SwitchField::Shadows)),
    (
        "settings.shadow_resolution",
        Segmented(SegmentGroup::Resolution),
    ),
    ("settings.reflections", Switch(SwitchField::Reflections)),
    ("settings.ssao", Dropdown(SettingsDropdown::Ssao)),
    (
        "settings.render_rate",
        Dropdown(SettingsDropdown::GameplayRenderRate),
    ),
    ("settings.vsync", Switch(SwitchField::Vsync)),
    ("settings.skybox", Switch(SwitchField::Skybox)),
    (
        "settings.window_mode",
        Dropdown(SettingsDropdown::WindowMode),
    ),
];

/// 三组音量共用同一套百分比控件。
pub const AUDIO_SETTINGS: &[SettingsItem] = &[
    ("settings.master_volume", Slider(MasterVolume)),
    ("settings.music_volume", Slider(MusicVolume)),
    ("settings.sfx_volume", Slider(SfxVolume)),
];

/// 仅触控设备显示虚拟控件的透明度和左右边距。
pub const TOUCH_SETTINGS: &[SettingsItem] = &[
    (
        "settings.virtual_controls_opacity",
        Slider(VirtualControlsOpacity),
    ),
    (
        "settings.virtual_controls_margin",
        Slider(VirtualControlsMargin),
    ),
];

/// 触控边距预览覆盖屏幕两侧，不参与指针拾取。
#[derive(Component)]
pub(crate) struct TouchMarginMask;

impl SettingsField {
    /// 影响布局、物理和渲染目标的字段在松手时提交。
    pub fn live(self) -> bool {
        !matches!(self, Self::UiScale | Self::Gravity | Self::RenderScale)
    }

    /// 使用预览进度或已保存的配置计算字段文案。
    pub fn display(
        self,
        settings: &GameConfig,
        preview: Option<f32>,
        window_size: Option<UVec2>,
    ) -> String {
        let field = self.slider();
        let value = preview
            .map(|p| field.quantize(p))
            .unwrap_or_else(|| (field.get)(settings));
        match self {
            Self::Fov => format!("{value:.0}°"),
            Self::UiScale | Self::Gravity | Self::MouseSensitivityX | Self::MouseSensitivityY => {
                format!("{value:.1}×")
            }
            Self::VirtualControlsOpacity => format!("{value:.2}"),
            Self::VirtualControlsMargin => {
                let percent = format!("{:.1}%", value * 100.0);
                let Some(size) = window_size else {
                    return percent;
                };
                format!("{percent} · {:.0} px", size.x as f32 * value)
            }
            Self::RenderScale => {
                let percent = format!("{:.0}%", value * 100.0);
                let Some(size) = window_size else {
                    return percent;
                };
                let (width, height) = crate::game::cameras::scaled_view_size(size, value);
                format!("{percent} · {width}×{height}")
            }
            Self::MasterVolume | Self::MusicVolume | Self::SfxVolume => {
                format!("{:.0}%", value * 100.0)
            }
        }
    }
}

/// 设置控件直接发送类型化消息，页面状态决定写入时机。
#[derive(Component, Message, Clone, Copy, Debug, Eq, PartialEq)]
pub enum SettingsAction {
    Tab(SettingsTab),
    Choose(Choice),
    ToggleDropdown(SettingsDropdown),
    Bind(ActionKeyName),
    OpenVirtualLayout,
    ResetDefaults,
    OpenFolder,
    StartDebugHttp,
}

impl SettingsAction {
    /// 为固定按钮和页签提供语言键。
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Tab(SettingsTab::Gameplay) => "button.gameplay",
            Self::Tab(SettingsTab::Graphics) => "button.graphics",
            Self::Tab(SettingsTab::KeyBindings) => "button.key_bindings",
            Self::Tab(SettingsTab::Audio) => "button.audio",
            Self::Bind(action) => action.label_key(),
            Self::OpenVirtualLayout => "virtual.layout_open",
            Self::ResetDefaults => "button.reset_defaults",
            Self::OpenFolder => "button.open_config_folder",
            Self::StartDebugHttp => "button.start_debug_http",
            _ => "",
        }
    }
}

/// 设置滑条正在交互的预览值；提交型滑条在松手前不修改游戏设置
#[derive(Resource, Default, PartialEq)]
pub struct ActiveSettingsSlider(pub Option<(SettingsField, f32)>);

impl ActiveSettingsSlider {
    /// 只有正在编辑的滑条使用预览值。
    pub fn preview(&self, field: SettingsField) -> Option<f32> {
        self.0
            .filter(|(current, _)| *current == field)
            .map(|(_, value)| value)
    }
}

/// 每个内容节点携带自己的页签，独立于全局选中项。
#[derive(Component, PartialEq)]
pub struct SettingsPage(pub SettingsTab);

/// 当前设置分页。
#[derive(Resource, Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum SettingsTab {
    #[default]
    Gameplay,
    Graphics,
    KeyBindings,
    Audio,
}

/// 正在等待用户输入新按键的操作。
#[derive(Resource, Default, PartialEq)]
pub struct PendingKeyBind(pub Option<ActionKeyName>);

/// 当前展开的设置选项。
#[derive(Resource, Default, PartialEq)]
pub struct OpenSettingsDropdown(pub Option<SettingsDropdown>);

/// 渲染倍率使用窗口物理像素，拖动中的尺寸与松手提交后的尺寸一致。
#[test]
fn render_scale_displays_physical_pixels() {
    let mut config = GameConfig::default();
    let field = SettingsField::RenderScale;
    let size = Some(UVec2::new(3618, 2468));
    config.render_scale = 1.0;
    assert_eq!(field.display(&config, None, size), "100% · 3618×2468");
    let preview = field.display(&config, Some(0.0), size);
    assert_eq!(preview, "50% · 1809×1234");
    field.slider().apply(&mut config, 0.0);
    assert_eq!(field.display(&config, None, size), preview);
}
