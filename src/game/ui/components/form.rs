//! 设置表单、下拉列表与物品槽。
use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::{
    ButtonSkin, auto_width_button, centered_node, default_button_size, default_font_size,
    hidden_overlay, localized_text, menu_button, tab_button, text, text_button, transparent_node,
    weighted_text,
};
use crate::game::blocks::BlockPresent;
use crate::game::ui::core::{UiNavigation, text_input::primary_click};
use crate::game::ui::features::settings::types::RadioGroup;
use crate::game::ui::types::{
    AreaKind, DropdownSurface, InventoryItem, InventorySlot, LocalizedText, SettingsAction,
    SettingsDropdown, SettingsDropdownList, SettingsField, SettingsText, SlotArea,
};
use crate::shared::i18n::I18n;

/// 数值字段使用统一的读取、量化和写入规则，进度输入范围为 0 到 1。
pub struct BoundField<S> {
    pub get: fn(&S) -> f32,
    pub set: fn(&mut S, f32),
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

impl<S> BoundField<S> {
    /// 按滑条实际步长生成预览值或提交值。
    pub fn quantize(&self, progress: f32) -> f32 {
        let raw = self.min + progress.clamp(0.0, 1.0) * (self.max - self.min);
        ((raw / self.step).round() * self.step).clamp(self.min, self.max)
    }
    /// 按 Bevy 滑条范围返回 0 到 100 的百分数。
    pub fn percent(&self, state: &S) -> f32 {
        (((self.get)(state) - self.min) / (self.max - self.min) * 100.0).clamp(0.0, 100.0)
    }
    /// 将量化后的值写入字段，并返回实际提交值。
    pub fn apply(&self, state: &mut S, progress: f32) -> f32 {
        let value = self.quantize(progress);
        (self.set)(state, value);
        value
    }
}

/// 以具体动作类型区分两类表单，只转发当前页面上的主键点击。
pub fn register_form_actions<A: Component + Message + Copy>(
    app: &mut App,
    active: fn(&UiNavigation) -> bool,
) {
    app.add_message::<A>().add_observer(
        move |mut click: On<PointerClick>,
              nav: Res<UiNavigation>,
              mut writer: MessageWriter<A>,
              actions: Query<&A>| {
            if nav.modal().is_none()
                && active(&nav)
                && let Ok(&action) = actions.get(click.entity)
                && primary_click(&mut click)
            {
                click.propagate(false);
                writer.write(action);
            }
        },
    );
}

/// 按活动页切换内容，保留未提交的数字和滑条输入。
pub fn show_page<P: Component + PartialEq>(
    panels: &mut Query<(&P, &mut Node)>,
    active: Option<&P>,
) {
    for (page, mut node) in panels {
        show_if(&mut node, active == Some(page));
    }
}

/// 仅在可见性发生变化时更新弹性布局。
pub fn show_if(node: &mut Mut<Node>, visible: bool) {
    let display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
}

/// 构建单行输入框，保留调用处对裁剪和焦点顺序的选择。
pub fn single_line_input(initial: String, size: f32, overflow: Overflow) -> impl Bundle {
    single_line_editor(
        initial,
        Some(24),
        TextFont::from_font_size(default_font_size(size)),
        Node {
            width: percent(100.),
            overflow,
            ..default()
        },
    )
}

/// 原位改名、弹窗和数字框共用单行输入行为，调用方提供字数上限和布局。
pub fn single_line_editor(
    initial: String,
    limit: Option<usize>,
    font: TextFont,
    node: Node,
) -> impl Bundle {
    use bevy::text::{EditableText, TextCursorStyle};
    (
        node,
        EditableText {
            max_characters: limit,
            allow_newlines: false,
            visible_lines: Some(1.0),
            ..EditableText::new(initial)
        },
        bevy::ui_widgets::TextInput,
        font,
        TextColor(super::CONTROL_TEXT),
        TextLayout::no_wrap(),
        TextCursorStyle::default(),
    )
}

/// 共享凹槽按钮外观，保留独立的背包和草稿点击行为。
pub fn slot_button(size: f32) -> impl Bundle {
    (
        Button,
        bevy::picking::hover::Hovered::default(),
        super::slot_surface(centered_node(px(default_button_size(size)))),
    )
}

/// 图标沿槽位四边铺满，不挤占编号和缺图文案的位置。
pub(crate) fn slot_icon() -> impl Bundle {
    (
        ImageNode::default(),
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: Val::ZERO,
            right: Val::ZERO,
            top: Val::ZERO,
            bottom: Val::ZERO,
            ..default()
        },
    )
}

/// 在快捷栏槽位左上角显示编号。
pub fn slot_number(index: usize, left: f32, top: f32) -> impl Bundle {
    (
        super::absolute_text_bundle(
            (index + 1).to_string(),
            10.,
            super::CONTROL_TEXT,
            Some(px(left)),
            None,
            Some(px(top)),
            None,
        ),
        ZIndex(1),
    )
}

/// 物品格和背包面板宽度使用相同的设计尺寸。
pub(in crate::game::ui) const INVENTORY_SLOT_SIZE: f32 = 54.;

/// 生成背包或快捷栏的物品槽。
pub(in crate::game::ui) fn spawn_slot(
    parent: &mut ChildSpawnerCommands,
    area: SlotArea,
    index: usize,
) {
    // 凹槽物品格：不挂 HoverButton，避免移出后被全局按钮逻辑改成凸起边框
    parent
        .spawn((
            slot_button(INVENTORY_SLOT_SIZE),
            InventorySlot { area, index },
        ))
        .with_children(|slot| {
            slot.spawn(slot_icon());
            if area == SlotArea::Hotbar {
                slot.spawn((
                    slot_number(index, 5.0, 2.0),
                    crate::game::ui::features::inventory::SlotNumber,
                ));
            }
            slot.spawn((
                text("", 12.0, super::CONTROL_TEXT),
                Pickable::IGNORE,
                TextLayout::justify(Justify::Center),
                Node {
                    margin: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
            ));
        });
}

/// 绑定配置动作和动态键位文案。
pub(in crate::game::ui) fn spawn_localized_settings_button(
    parent: &mut ChildSpawnerCommands,
    action: SettingsAction,
) {
    use SettingsAction::*;
    let width = match action {
        Bind(_) | OpenVirtualLayout => percent(100),
        _ => Val::Auto,
    };
    let mut button = parent.spawn((settings_button(Node { width, ..default() }), action));
    let binding = match action {
        Bind(key) => Some(SettingsText::KeyBinding(key)),
        StartDebugHttp => Some(SettingsText::DebugHttp),
        _ => None,
    };
    if let Some(binding) = binding {
        button.with_child((text("", 14., Color::WHITE), binding));
    } else {
        button.with_child((
            localized_text(action.label_key(), 14., Color::WHITE),
            TextLayout::no_wrap(),
        ));
    }
}

/// 设置页按钮共享固定高度和内容边距。
fn settings_button(style: Node) -> impl Bundle {
    text_button(Node {
        height: px(default_button_size(36.)),
        flex_shrink: 0.,
        ..style
    })
}

/// 存档筛选和存档设置共用紧凑页签，选中态由各自页面维护。
pub(in crate::game::ui) fn spawn_compact_tab(
    row: &mut ChildSpawnerCommands,
    action: impl Component,
    key: &'static str,
    selected: bool,
) {
    let style = Node {
        height: px(38),
        ..default()
    };
    let mut tab = row.spawn((tab_button(style), action));
    if selected {
        tab.insert(ButtonSkin {
            tab: true,
            selected,
            ..default()
        });
    }
    tab.with_child(localized_text(key, 14., super::CONTROL_TEXT));
}

/// 在现有容器内构建带类型绑定的表单，控件发出的动作由所属表单处理。
pub trait FormBuilder {
    /// 沿公共轨道排列固定宽度或紧凑页签。
    fn form_tabs<A: Component>(
        &mut self,
        tabs: impl IntoIterator<Item = (A, &'static str)>,
        compact: bool,
    );
    /// 读取绑定字段的初始值，生成共享的滑条和轨道。
    fn field_slider<S>(&mut self, marker: impl Component + Copy, field: BoundField<S>, model: &S);
}

impl FormBuilder for ChildSpawnerCommands<'_> {
    /// 统一构建两类设置页签，保留各自的字号和宽度。
    fn form_tabs<A: Component>(
        &mut self,
        tabs: impl IntoIterator<Item = (A, &'static str)>,
        compact: bool,
    ) {
        self.spawn(super::tab_bar()).with_children(|row| {
            for (action, key) in tabs {
                if compact {
                    spawn_compact_tab(row, action, key, false);
                } else {
                    let style = Node {
                        width: px(default_button_size(150.)),
                        min_width: Val::ZERO,
                        height: px(default_button_size(42.)),
                        ..default()
                    };
                    row.spawn((tab_button(style), action)).with_child((
                        weighted_text("", 15., Color::WHITE, FontWeight::SEMIBOLD),
                        LocalizedText { key },
                    ));
                }
            }
        });
    }
    /// 统一用百分比初始化原生控件。
    fn field_slider<S>(&mut self, marker: impl Component + Copy, field: BoundField<S>, model: &S) {
        self.spawn(super::controls::slider_bundle(marker, field.percent(model)));
    }
}

/// 将滑条数值固定在行标题的右侧。
pub(in crate::game::ui) fn spawn_settings_slider_value(
    parent: &mut ChildSpawnerCommands,
    field: SettingsField,
) {
    parent
        .spawn(transparent_node(Node {
            position_type: PositionType::Absolute,
            right: Val::ZERO,
            top: Val::ZERO,
            height: Val::Px(default_button_size(40.0)),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexEnd,
            ..default()
        }))
        .with_child((
            text("", 13.0, super::CONTROL_TEXT),
            TextLayout::justify(Justify::Right),
            SettingsText::Value(field),
        ));
}

/// 触发器与浮层共用一次构建，列表直接绑定触发实体，挂在视口外避免滚动裁切。
pub(in crate::game::ui) fn spawn_settings_dropdown(
    parent: &mut ChildSpawnerCommands,
    layer: Entity,
    dropdown: SettingsDropdown,
    locale: &I18n,
) {
    let trigger = parent
        .spawn((
            settings_button(Node {
                width: percent(100),
                max_width: px(160),
                column_gap: px(10),
                overflow: Overflow::clip(),
                ..default()
            }),
            SettingsAction::ToggleDropdown(dropdown),
            DropdownSurface,
        ))
        .with_children(|button| {
            button.spawn((
                text("", 14., Color::WHITE),
                SettingsText::Dropdown(dropdown),
                Node {
                    flex_grow: 1.,
                    min_width: Val::ZERO,
                    overflow: Overflow::clip(),
                    ..default()
                },
            ));
            spawn_dropdown_chevron(button);
        })
        .id();
    parent
        .commands()
        .spawn((
            ChildOf(layer),
            dropdown_list_node(),
            GlobalZIndex(20_000),
            SettingsDropdownList { dropdown, trigger },
            DropdownSurface,
        ))
        .with_children(|list| {
            dropdown.for_each(|choice| {
                list.spawn((menu_button(32.), SettingsAction::Choose(choice)))
                    .with_child(text(choice.label(locale), 13., Color::WHITE));
            });
        });
}

/// 单选项按内容宽度排列，空间不足时换行。
pub(in crate::game::ui) fn spawn_settings_radio_group(
    parent: &mut ChildSpawnerCommands,
    group: RadioGroup,
    locale: &I18n,
) {
    parent
        .spawn(transparent_node(Node {
            width: Val::Percent(100.0),
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(4.0),
            column_gap: Val::Px(6.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexStart,
            ..default()
        }))
        .with_children(|row| {
            group.for_each(|choice| {
                row.spawn((auto_width_button(36.), SettingsAction::Choose(choice)))
                    .with_child((
                        text(choice.label(locale), 14., Color::WHITE),
                        TextLayout::no_wrap(),
                    ));
            });
        });
}

/// 两根相反方向的短线组成下拉箭头。
fn spawn_dropdown_chevron(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(transparent_node(Node {
            width: px(12.),
            height: px(8.),
            flex_shrink: 0.,
            ..default()
        }))
        .with_children(|chevron| {
            for (left, right, degrees) in
                [(Val::ZERO, Val::Auto, 45.), (Val::Auto, Val::ZERO, -45.)]
            {
                chevron.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left,
                        right,
                        top: px(1.),
                        width: px(7.),
                        height: px(2.),
                        ..default()
                    },
                    BackgroundColor(super::CONTROL_TEXT),
                    UiTransform::from_rotation(Rot2::degrees(degrees)),
                    Pickable::IGNORE,
                ));
            }
        });
}

/// 下拉列表在首次定位完成前保持隐藏。
fn dropdown_list_node() -> impl Bundle {
    (
        Node {
            width: Val::Px(260.0),
            flex_direction: FlexDirection::Column,
            row_gap: px(5),
            padding: UiRect::all(px(8)),
            ..hidden_overlay()
        },
        super::CutSurface::Panel,
        super::FaceColor(Color::srgb_u8(250, 250, 246)),
        BorderColor::all(Color::srgb_u8(100, 113, 112)),
        Visibility::Hidden,
    )
}

/// 物品图标尚未准备好时使用的底色。
pub(in crate::game::ui) fn slot_color(item: InventoryItem) -> Color {
    match item {
        InventoryItem::Area(AreaKind::Selection) => Color::srgb(0.22, 0.66, 0.62),
        InventoryItem::LightPanel => Color::srgb(0.92, 0.92, 0.95),
        InventoryItem::Block(kind) => kind.item_slot_color(),
    }
}

/// 图标缺失时显示的物品简称。
pub(in crate::game::ui) fn short_item_name(item: InventoryItem) -> &'static str {
    match item {
        InventoryItem::Area(AreaKind::Selection) => "short.area.selection",
        InventoryItem::LightPanel => "short.item.light_panel",
        InventoryItem::Block(kind) => kind.short_name_key(),
    }
}
