use bevy::prelude::*;

use super::super::types::{
    LocalizedText, PanelCloseButton, PanelFlowLayout, PanelPosition, PanelTitleBar, PanelTitleText,
    PanelWindow,
};
use super::button::{BUTTON_BG, button_border, raised_border, styled_button};
use super::icon::spawn_ui_icon;
use super::surface::{panel_gradient, recessed_surface, surface_shadow};
use super::text::default_font_size;
use crate::game::ui::access::{i18n, ui_font, ui_icons};

pub const PANEL_BG: Color = Color::srgb_u8(45, 44, 45);
pub const PANEL_LIGHT_EDGE: Color = Color::srgb(0.392, 0.384, 0.380);
pub const PANEL_DARK_EDGE: Color = Color::srgb(0.065, 0.050, 0.043);
pub const TITLE_TEXT: Color = Color::srgb(1.0, 0.902, 0.753);
pub const STATUS_TEXT: Color = Color::srgb(0.90, 0.84, 0.76);
const TITLE_FONT_SIZE: f32 = 14.0;
const TITLE_BAR_PAD: f32 = 2.0;
/// 关闭钮边长（可视与热区一致）
const TITLE_CLOSE_SIZE: f32 = 36.0;
const TITLE_CLOSE_ICON: f32 = 16.0;

#[derive(Clone, Copy)]
pub struct PanelOptions {
    pub width: f32,
    /// 固定高度；`None` 时按内容自适应
    pub height: Option<f32>,
    pub title_key: &'static str,
    pub show_close: bool,
    /// 为 true 时以 Display::None 生成（常驻面板先藏着）
    pub start_hidden: bool,
    /// 父级 flex 居中：Relative + PanelFlowLayout，拖动后再切 Absolute
    pub flow: bool,
    /// 内容自带分区凹槽时，保留平坦外壳而不再套一层内容框。
    pub flat_content: bool,
}

impl PanelOptions {
    pub const fn new(width: f32, title_key: &'static str) -> Self {
        Self {
            width,
            height: None,
            title_key,
            show_close: false,
            start_hidden: false,
            flow: false,
            flat_content: false,
        }
    }

    pub const fn with_height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    pub const fn closable(mut self) -> Self {
        self.show_close = true;
        self
    }

    pub const fn start_hidden(mut self) -> Self {
        self.start_hidden = true;
        self
    }

    /// 使用独立分区组成内容，供主菜单及存档选择页面搭建参考图的层级。
    pub const fn flat_content(mut self) -> Self {
        self.flat_content = true;
        self
    }
}

pub fn spawn_panel(
    root: &mut ChildSpawnerCommands,
    options: PanelOptions,
    markers: impl Bundle,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    spawn_panel_with_title(
        root,
        options,
        markers,
        i18n.t(options.title_key),
        LocalizedText {
            key: options.title_key,
        },
        PanelCloseButton,
        content,
    );
}

pub fn spawn_panel_with_title_marker(
    root: &mut ChildSpawnerCommands,
    options: PanelOptions,
    markers: impl Bundle,
    title_marker: impl Component,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    spawn_panel_with_title(
        root,
        options,
        markers,
        i18n.t(options.title_key),
        title_marker,
        PanelCloseButton,
        content,
    );
}

/// 标题文案在 spawn 时写好（须已 bind_ui_scope）；`close_extras` 在 show_close 时挂到关闭钮
pub fn spawn_panel_with_title(
    root: &mut ChildSpawnerCommands,
    options: PanelOptions,
    markers: impl Bundle,
    title: impl Into<String>,
    title_marker: impl Component,
    close_extras: impl Bundle,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let title = title.into();
    let close_icon = options.show_close.then(|| ui_icons().close);
    let mut entity = root.spawn((
        panel_window_bundle(
            Val::Px(options.width),
            options.height.map(Val::Px).unwrap_or(Val::Auto),
            Val::Percent(100.0),
            options.start_hidden,
            !options.flow,
        ),
        GlobalZIndex(0),
        markers,
    ));
    if options.flow {
        entity.insert(PanelFlowLayout);
    }
    entity.with_children(|panel| {
        panel.spawn(panel_title_bar()).with_children(|bar| {
            bar.spawn((panel_title_label(title), title_marker));
            match close_icon {
                Some(close_icon) => spawn_panel_close(bar, close_icon, close_extras),
                None => {
                    let _ = close_extras;
                }
            }
        });
        if options.flat_content {
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(content);
        } else {
            panel.spawn(panel_content()).with_children(content);
        }
    });
}

pub fn panel_raised_border() -> BorderColor {
    BorderColor {
        top: PANEL_LIGHT_EDGE,
        left: Color::srgb(0.24, 0.21, 0.19),
        right: Color::srgb(0.12, 0.09, 0.08),
        bottom: PANEL_DARK_EDGE,
    }
}

pub const PANEL_INSET_BG: Color = Color::srgb_u8(32, 30, 32);
pub const INVENTORY_TRAY_PADDING: f32 = 8.0;
pub const INVENTORY_SLOT_GAP: f32 = 6.0;

/// 背包托盘使用与面板内容一致的柔和凹槽。
pub fn inventory_tray_row_bundle() -> impl Bundle {
    recessed_surface(
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(INVENTORY_SLOT_GAP),
            padding: UiRect::all(Val::Px(INVENTORY_TRAY_PADDING)),
            ..default()
        },
        PANEL_INSET_BG,
    )
}

/// 紧凑浮层复用面板的薄边、柔光和近边缘阴影。
pub fn compact_raised_panel(mut style: Node) -> impl Bundle {
    style.border = UiRect::all(Val::Px(1.0));
    style.border_radius = BorderRadius::all(Val::Px(3.0));
    (
        style,
        BackgroundColor(PANEL_BG),
        panel_raised_border(),
        panel_gradient(),
        surface_shadow(false),
    )
}

pub fn panel_bundle_auto(max_width_px: f32) -> impl Bundle {
    panel_window_bundle(Val::Auto, Val::Auto, Val::Px(max_width_px), false, true)
}

/// 固定宽度、高度随内容（文本输入等需要稳定宽栏时用）
pub fn panel_bundle(width_px: f32) -> impl Bundle {
    panel_window_bundle(
        Val::Px(width_px),
        Val::Auto,
        Val::Percent(100.0),
        false,
        true,
    )
}

/// 组合自适应内容的面板，绝对布局使用中心锚点定位。
fn panel_window_bundle(
    width: Val,
    height: Val,
    max_width: Val,
    start_hidden: bool,
    absolute: bool,
) -> impl Bundle {
    (
        Node {
            width,
            height,
            max_width,
            max_height: Val::Percent(100.0),
            position_type: if absolute {
                PositionType::Absolute
            } else {
                PositionType::Relative
            },
            left: if absolute {
                Val::Percent(50.0)
            } else {
                Val::Auto
            },
            top: if absolute {
                Val::Percent(50.0)
            } else {
                Val::Auto
            },
            margin: UiRect::ZERO,
            padding: UiRect::all(Val::Px(8.0)),
            border: UiRect::all(Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(2.0)),
            display: if start_hidden {
                Display::None
            } else {
                Display::Flex
            },
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            overflow: Overflow::clip(),
            ..default()
        },
        if absolute {
            UiTransform::from_translation(Val2::percent(-50.0, -50.0))
        } else {
            UiTransform::IDENTITY
        },
        PanelWindow,
        PanelPosition::default(),
        if start_hidden {
            Visibility::Hidden
        } else {
            Visibility::Visible
        },
        BackgroundColor(PANEL_BG),
        panel_raised_border(),
        BackgroundGradient::default(),
        // 外框只保留一道薄投影，内层凹槽不再叠加整面高斯阴影。
        BoxShadow::new(
            Color::srgba(0.02, 0.015, 0.01, 0.85),
            Val::ZERO,
            Val::Px(2.0),
            Val::ZERO,
            Val::Px(3.0),
        ),
        Pickable {
            should_block_lower: true,
            is_hoverable: false,
        },
    )
}

/// 标题栏提供拖拽命中区域，关闭按钮单独处理点击。
pub fn panel_title_bar() -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            // 四周等距，避免关闭按钮顶距与右边距不一致
            padding: UiRect::all(Val::Px(TITLE_BAR_PAD)),
            display: Display::Flex,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(8.0),
            flex_shrink: 0.0,
            ..default()
        },
        PanelTitleBar,
        ZIndex(10),
        BackgroundColor(Color::NONE),
        Pickable {
            should_block_lower: true,
            is_hoverable: true,
        },
    )
}

/// 面板标题文案（字号/加粗字重统一在此；MiSansVF 用 SEMIBOLD）
pub fn panel_title_label(value: impl Into<String>) -> impl Bundle {
    let font = ui_font();
    (
        Text::new(value),
        TextFont {
            font: font.into(),
            font_size: default_font_size(TITLE_FONT_SIZE),
            weight: FontWeight::SEMIBOLD,
            ..default()
        },
        TextColor(TITLE_TEXT),
        PanelTitleText,
        Pickable::IGNORE,
        Node {
            flex_grow: 1.0,
            ..default()
        },
    )
}

/// 面板关闭钮
pub fn spawn_panel_close(
    parent: &mut ChildSpawnerCommands,
    image: Handle<Image>,
    extras: impl Bundle,
) {
    parent
        .spawn((
            styled_button(
                Node {
                    width: Val::Px(TITLE_CLOSE_SIZE),
                    height: Val::Px(TITLE_CLOSE_SIZE),
                    border: button_border(),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    flex_shrink: 0.0,
                    ..default()
                },
                raised_border(),
                BUTTON_BG,
            ),
            extras,
        ))
        .with_children(|btn| {
            spawn_ui_icon(btn, image, TITLE_CLOSE_ICON);
        });
}

/// 面板内容使用统一深凹面，与外层凸起边框形成清晰层次。
pub fn panel_content() -> impl Bundle {
    recessed_surface(
        Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_height: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(12.0),
            padding: UiRect::all(Val::Px(8.0)),
            overflow: Overflow::clip(),
            ..default()
        },
        PANEL_INSET_BG,
    )
}

pub fn absolute_text_bundle(
    value: impl Into<String>,
    font_size: f32,
    color: Color,
    left: Option<Val>,
    right: Option<Val>,
    top: Option<Val>,
    bottom: Option<Val>,
) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: default_font_size(font_size),
            ..default()
        },
        TextColor(color),
        Node {
            position_type: PositionType::Absolute,
            left: left.unwrap_or(Val::Auto),
            right: right.unwrap_or(Val::Auto),
            top: top.unwrap_or(Val::Auto),
            bottom: bottom.unwrap_or(Val::Auto),
            ..default()
        },
        Pickable::IGNORE,
    )
}
