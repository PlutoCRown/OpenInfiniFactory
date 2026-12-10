use super::{
    CutSurface, FaceColor, UiIcon, page_column, recessed_surface, spawn_icon_button, text,
    weighted_text,
};
use bevy::prelude::*;

use super::super::types::{LocalizedText, PanelCloseButton, PanelTitleBar, PanelWindow};

pub const PANEL_BG: Color = Color::srgb_u8(250, 250, 246);
/// 标题使用实验室主题的墨黑色。
pub const TITLE_TEXT: Color = super::CONTROL_TEXT;
/// 正文与次级提示色。
pub const STATUS_TEXT: Color = Color::srgb_u8(73, 86, 89);
const TITLE_FONT_SIZE: f32 = 19.0;
const TITLE_BAR_PAD: f32 = 2.0;
/// 关闭钮边长（可视与热区一致）
const TITLE_CLOSE_SIZE: f32 = 36.0;
const TITLE_CLOSE_ICON: f32 = 16.0;

#[derive(Clone, Copy)]
pub struct PanelOptions {
    pub width: Val,
    /// 限制面板外框的最大宽度。
    pub max_width: Val,
    /// 外框高度，Auto 随内容增长。
    pub height: Val,
    pub title_key: &'static str,
    pub show_close: bool,
    /// 为 true 时以 Display::None 生成（常驻面板先藏着）
    pub start_hidden: bool,
    /// 父级 flex 居中：Relative，拖动后再切 Absolute
    pub flow: bool,
    /// 内容自带分区凹槽时，保留平坦外壳而不再套一层内容框。
    pub flat_content: bool,
}

impl PanelOptions {
    pub const fn new(width: Val, title_key: &'static str) -> Self {
        Self {
            width,
            height: Val::Auto,
            max_width: Val::Percent(100.0),
            title_key,
            show_close: false,
            start_hidden: false,
            flow: false,
            flat_content: false,
        }
    }

    /// 大表单随父视口布局，保留四周留白和可选阅读宽度。
    pub const fn viewport(title: &'static str, max_width: Val) -> Self {
        Self {
            height: Val::Percent(94.0),
            max_width,
            ..Self::new(Val::Percent(96.0), title)
        }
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
        "",
        LocalizedText {
            key: options.title_key,
        },
        PanelCloseButton,
        content,
    );
}

/// 挂载面板标题与内容，并将关闭操作组件附到关闭按钮。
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
    let mut entity = root.spawn((panel_window_bundle(options), GlobalZIndex(0), markers));
    entity.with_children(|panel| {
        panel.spawn(panel_title_bar()).with_children(|bar| {
            bar.spawn((panel_title_label(title), title_marker));
            if options.show_close {
                spawn_panel_close(bar, close_extras);
            }
        });
        if options.flat_content {
            panel
                .spawn(Node {
                    row_gap: px(12),
                    ..page_column()
                })
                .with_children(content);
        } else {
            panel.spawn(panel_content()).with_children(content);
        }
    });
}

pub fn panel_raised_border() -> BorderColor {
    BorderColor::all(Color::srgb_u8(96, 109, 109))
}

/// 内容区的冷白底色。
pub const PANEL_INSET_BG: Color = Color::srgb_u8(239, 242, 238);
pub const INVENTORY_TRAY_PADDING: f32 = 8.0;
pub const INVENTORY_SLOT_GAP: f32 = 6.0;

/// 背包托盘使用与面板内容一致的柔和凹槽。
pub fn inventory_tray_row_bundle() -> impl Bundle {
    recessed_surface(inventory_tray_node(), PANEL_INSET_BG)
}

/// 快捷栏和可换行的背包网格使用相同的槽间距和边距。
pub(in crate::game::ui) fn inventory_tray_node() -> Node {
    Node {
        column_gap: px(INVENTORY_SLOT_GAP),
        padding: UiRect::all(px(INVENTORY_TRAY_PADDING)),
        ..default()
    }
}

/// 紧凑浮层复用面板的薄边、柔光和近边缘阴影。
pub fn compact_raised_panel(mut style: Node) -> impl Bundle {
    style.border = UiRect::ZERO;
    (
        style,
        FaceColor(PANEL_BG),
        CutSurface::Panel,
        panel_raised_border(),
    )
}

/// 内容决定弹窗宽度，窗口边界限制其最大尺寸。
pub fn panel_bundle_auto() -> impl Bundle {
    panel_window_bundle(PanelOptions::new(Val::Auto, ""))
}

/// 初始位置、拖动和重新打开时由同一组件管理锚点。
fn panel_window_bundle(options: PanelOptions) -> impl Bundle {
    let mut window = PanelWindow {
        flow: options.flow,
        dragged: false,
    };
    let mut node = Node {
        width: options.width,
        height: options.height,
        max_width: options.max_width,
        max_height: percent(100),
        padding: UiRect::all(px(8)),
        flex_direction: FlexDirection::Column,
        row_gap: px(8),
        overflow: Overflow::clip(),
        ..default()
    };
    let transform = window.reset(&mut node);
    let visibility = if options.start_hidden {
        node.display = Display::None;
        Visibility::Hidden
    } else {
        Visibility::Visible
    };
    (
        compact_raised_panel(node),
        transform,
        window,
        visibility,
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
    (
        weighted_text(value, TITLE_FONT_SIZE, TITLE_TEXT, FontWeight::SEMIBOLD),
        Pickable::IGNORE,
        Node {
            flex_grow: 1.0,
            ..default()
        },
    )
}

/// 面板关闭钮
pub fn spawn_panel_close(parent: &mut ChildSpawnerCommands, extras: impl Bundle) {
    spawn_icon_button(
        parent,
        extras,
        UiIcon::Close,
        TITLE_CLOSE_SIZE,
        TITLE_CLOSE_ICON,
    );
}

/// 面板内容使用统一深凹面，与外层凸起边框形成清晰层次。
pub fn panel_content() -> impl Bundle {
    recessed_surface(
        Node {
            row_gap: px(12),
            padding: UiRect::all(px(8)),
            overflow: Overflow::clip(),
            ..page_column()
        },
        PANEL_INSET_BG,
    )
}

/// 让标签按指定边距独立定位并将指针事件传给父节点。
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
        text(value, font_size, color),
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

/// 共用标题、内容插槽与操作行，保留确认框靠右换行布局。
pub struct ModalDialog<'a> {
    pub title: &'a str,
    pub align_end: bool,
}

impl ModalDialog<'_> {
    /// 渲染按钮数组，点击仍由所属实例的动作组件负责。
    pub fn render<A: Bundle>(
        self,
        panel: &mut ChildSpawnerCommands,
        button_height: f32,
        body: impl FnOnce(&mut ChildSpawnerCommands),
        buttons: impl IntoIterator<Item = (A, String, bool)>,
    ) {
        use super::{DisabledButton, auto_width_button, flex_row_auto};
        panel
            .spawn(panel_title_bar())
            .with_child(panel_title_label(self.title));
        panel.spawn(panel_content()).with_children(|content| {
            body(content);
            let mut row = content.spawn(flex_row_auto(button_height, 8.0));
            if self.align_end {
                row.insert(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::FlexEnd,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(8.0),
                    ..default()
                });
            }
            row.with_children(|row| {
                for (action, label, disabled) in buttons {
                    let mut button = row.spawn((auto_width_button(button_height), action));
                    if disabled {
                        button.insert(DisabledButton);
                    }
                    button.with_child((text(label, 15.0, Color::WHITE), TextLayout::no_wrap()));
                }
            });
        });
    }
}
