use crate::game::ui::core::text_input::NameField;
use bevy::prelude::*;
use bevy::ui::widget::NodeImageMode;
use bevy::ui_widgets::ScrollArea;

use crate::game::ui::components::{
    BUTTON_BG, ButtonKind, ButtonSkin, CONTROL_TEXT, PanelOptions, PreserveButtonTextColor, UiIcon,
    centered_node, default_button_size, form::spawn_compact_tab, localized_text, overlay_node,
    raised_border, recessed_surface, scroll_viewport, spawn_icon_button, spawn_panel_with_title,
    spawn_ui_icon, styled_button, tab_bar, text, text_button,
};
use crate::game::ui::core::StartMenuPage;
use crate::game::ui::features::save::{save_list_title, types::*};
use crate::game::ui::types::{LocalizedText, PanelVisibility};
use crate::shared::{i18n::I18n, save::SaveCollection};
use SaveListAction::*;

/// 按当前存档集合挂载列表，固定文案随语言自动刷新。
pub fn spawn_save_list(root: &mut ChildSpawnerCommands, locale: &I18n, collection: SaveCollection) {
    spawn_panel_with_title(
        root,
        PanelOptions::viewport("save.title.play_solution", percent(100))
            .closable()
            .flat_content(),
        PanelVisibility::StartMenuPage(StartMenuPage::SaveList),
        save_list_title(locale, collection),
        SaveLabel::Title,
        Back,
        |content| {
            if collection.allows_puzzle_editing() {
                content.spawn(tab_bar()).with_children(spawn_filters);
            }
            content
                .spawn(Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_height: px(0),
                    column_gap: px(12),
                    ..default()
                })
                .with_children(|body| {
                    spawn_puzzle_column(body);
                    spawn_right_column(body, locale.t("save.preview"));
                });
            spawn_footer(content);
        },
    );
}

/// 玩家存档有筛选标签，内置关卡直接按教程顺序展示。
fn spawn_filters(tabs: &mut ChildSpawnerCommands) {
    use ArchiveFilter::*;
    for (filter, key) in [
        (All, "save.filter.all"),
        (Puzzle, "save.kind.puzzle"),
        (Free, "save.kind.free"),
        (Favorite, "save.filter.favorite"),
    ] {
        spawn_compact_tab(tabs, filter, key, filter == All);
    }
}

/// 列表和预览共用可滚动的整高凹槽。
fn scroll_column(node: Node, color: Color) -> impl Bundle {
    (
        recessed_surface(
            Node {
                height: percent(100),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..node
            },
            color,
        ),
        ScrollArea,
    )
}

/// 横向列表和工具栏都占一整行，窄屏时工具栏可折行。
fn row(gap: f32) -> Node {
    Node {
        width: percent(100),
        flex_shrink: 0.0,
        align_items: AlignItems::Center,
        column_gap: px(gap),
        ..default()
    }
}

/// 顶栏、底栏和新建区保留相同的折行间距。
fn toolbar(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(6),
        ..row(gap)
    }
}

/// 左侧在存档行上方显示标题，下方保留新建操作。
fn spawn_puzzle_column(body: &mut ChildSpawnerCommands) {
    body.spawn(scroll_column(
        Node {
            width: percent(32),
            min_width: px(164),
            max_width: px(360),
            flex_shrink: 0.0,
            ..default()
        },
        BUTTON_BG,
    ))
    .with_children(|column| {
        column.spawn(section_heading());
        column
            .spawn((
                scroll_viewport(42.0),
                ScrollArea,
                UiIcon::Rules,
                ImageNode {
                    image_mode: NodeImageMode::Tiled {
                        tile_x: false,
                        tile_y: true,
                        stretch_value: 1.0,
                    },
                    ..default()
                },
            ))
            .with_child((row_column(0.0, 0.0), SaveListPuzzleRows::default()));
        column
            .spawn(Node {
                padding: UiRect::all(px(6)),
                align_items: AlignItems::Default,
                ..toolbar(6.0)
            })
            .with_children(|actions| {
                actions.spawn(text_action(NewPuzzle, "button.new_puzzle"));
                actions.spawn(text_action(NewFree, "button.new_free"));
            });
    });
}

/// 说明和自由世界提示只在选中相应存档时占用空间。
fn notice(width: Val) -> Node {
    Node {
        display: Display::None,
        width,
        padding: UiRect::all(px(12)),
        flex_shrink: 0.0,
        ..default()
    }
}

/// 右侧按顺序放置标题、封面以及方案区或自由模式提示。
fn spawn_right_column(body: &mut ChildSpawnerCommands, preview_title: &str) {
    body.spawn(scroll_column(
        Node {
            flex_grow: 1.0,
            flex_basis: Val::ZERO,
            min_width: Val::ZERO,
            ..default()
        },
        Color::srgb_u8(247, 248, 244),
    ))
    .with_children(|detail| {
        spawn_preview_header(detail, preview_title);
        detail
            .spawn((
                Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_height: px(100),
                    overflow: Overflow::clip(),
                    ..centered_node(Val::Auto)
                },
                BackgroundColor(BUTTON_BG),
                SaveListCoverHost,
            ))
            .with_children(|host| {
                host.spawn((
                    localized_text("save.choose_preview", 16.0, CONTROL_TEXT),
                    SaveListCoverLoading,
                    Pickable::IGNORE,
                ));
                host.spawn((
                    Node {
                        padding: UiRect::all(px(12)),
                        overflow: Overflow::scroll_y(),
                        flex_direction: FlexDirection::Column,
                        ..overlay_node()
                    },
                    ScrollArea,
                ))
                .with_child((
                    text("", 14.0, CONTROL_TEXT),
                    notice(percent(100)),
                    BackgroundColor(Color::srgba(0.97, 0.98, 0.96, 0.94)),
                    SaveLabel::Description,
                ));
            });
        spawn_solution_strip(detail);
        detail.spawn((
            localized_text("save.title.free_mode", 13.0, CONTROL_TEXT),
            SaveSection::FreeHint,
            notice(Val::Auto),
        ));
    });
}

/// 当前存档名称弹性占宽，改名热区和谜题编辑按钮各自响应点击。
fn spawn_preview_header(detail: &mut ChildSpawnerCommands, title: &str) {
    detail
        .spawn((
            Node {
                min_height: px(48),
                padding: UiRect::axes(px(10), px(6)),
                ..toolbar(8.0)
            },
            BackgroundColor(BUTTON_BG),
        ))
        .with_children(|header| {
            header
                .spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_basis: px(120),
                        min_width: Val::ZERO,
                        min_height: px(36),
                        align_items: AlignItems::Center,
                        column_gap: px(6),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    NameField::Puzzle,
                    Rename(SaveTarget::World),
                    Pickable::default(),
                ))
                .with_children(|field| {
                    field.spawn((
                        Pickable::IGNORE,
                        text(title, 14.0, CONTROL_TEXT),
                        TextLayout::no_wrap(),
                        SaveLabel::Preview,
                    ));
                    spawn_list_tool(field, Rename(SaveTarget::World), UiIcon::Edit);
                });
            header.spawn(text_action(EditSelectedPuzzle, "button.edit_puzzle"));
        });
}

/// 封面下方的方案列表可纵向滚动。
fn spawn_solution_strip(detail: &mut ChildSpawnerCommands) {
    detail
        .spawn((
            Node {
                height: px(270),
                max_height: Val::Vh(40.0),
                min_height: px(170),
                flex_shrink: 1.0,
                overflow: Overflow::clip(),
                ..row_column(8.0, 12.0)
            },
            SaveSection::Solutions,
        ))
        .with_children(|solutions| {
            solutions
                .spawn(Node {
                    height: px(default_button_size(30.0)),
                    ..row(6.0)
                })
                .with_child((
                    localized_text("save.title.select_solution", 14.0, CONTROL_TEXT),
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                ));
            solutions
                .spawn((
                    recessed_surface(scroll_viewport(0.0), BUTTON_BG),
                    ScrollArea,
                ))
                .with_child((row_column(8.0, 6.0), SaveListSolutionRows::default()));
        });
}

/// 容器按内容高度撑开，滚动时不收缩行。
fn row_column(gap: f32, padding: f32) -> Node {
    Node {
        width: percent(100),
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        align_items: AlignItems::Stretch,
        row_gap: px(gap),
        padding: UiRect::all(px(padding)),
        ..default()
    }
}

/// 存档分类使用浅灰标题带与暖色文字。
fn section_heading() -> impl Bundle {
    (
        localized_text("save.title.select_puzzle_list", 14.0, CONTROL_TEXT),
        Node {
            height: px(34),
            padding: UiRect::axes(px(10), px(5)),
            border: UiRect::bottom(px(1)),
            ..row(0.0)
        },
        BackgroundColor(Color::srgb_u8(224, 230, 226)),
        BorderColor::all(Color::srgb_u8(179, 190, 186)),
    )
}

/// 返回与删除靠左，开始按钮靠右，窄屏允许整行折叠。
fn spawn_footer(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(Node {
            min_height: px(40),
            justify_content: JustifyContent::FlexStart,
            ..toolbar(12.0)
        })
        .with_children(|footer| {
            footer.spawn(text_action(Back, "button.back"));
            spawn_list_tool(footer, Delete(SaveTarget::World), UiIcon::Delete);
            footer.spawn(text_action(StartGame, "button.start_game"));
        });
}

/// 新建按钮均分可用宽度，其他操作按文案自适应。
fn text_action(action: SaveListAction, key: &'static str) -> impl Bundle {
    let elastic = matches!(action, NewPuzzle | NewFree);
    let kind = if action == StartGame {
        ButtonKind::Positive
    } else {
        ButtonKind::Standard
    };
    (
        text_button(Node {
            height: px(default_button_size(30.0)),
            margin: if action == StartGame {
                UiRect::left(Val::Auto)
            } else {
                UiRect::ZERO
            },
            flex_grow: if elastic { 1.0 } else { 0.0 },
            flex_basis: if elastic { px(145) } else { Val::Auto },
            max_width: percent(100),
            flex_shrink: 0.0,
            ..default()
        }),
        ButtonSkin { kind, ..default() },
        action,
        children![(
            localized_text(key, if elastic { 12.0 } else { 13.0 }, Color::BLACK),
            TextLayout::no_wrap()
        )],
    )
}

/// 存档操作使用紧凑的独立热区，保留行内按钮各自的动作。
fn spawn_list_tool(parent: &mut ChildSpawnerCommands, action: impl Bundle, image: UiIcon) {
    spawn_icon_button(parent, action, image, default_button_size(30.), 14.);
}

/// 两列行共用选中热区、外观和横向布局；新建方案与普通方案具有相同高度。
fn list_row(action: SaveListAction, completed: bool) -> impl Bundle {
    let row = if matches!(action, SelectPuzzle(_)) {
        Node {
            height: px(34),
            padding: UiRect::new(px(10), px(29), Val::ZERO, Val::ZERO),
            overflow: Overflow::clip(),
            ..row(8.0)
        }
    } else {
        Node {
            min_height: px(40),
            padding: UiRect::horizontal(px(12)),
            ..row(9.0)
        }
    };
    let kind = if completed {
        ButtonKind::CompletedSolution
    } else {
        ButtonKind::List
    };
    (
        styled_button(row, raised_border(), BUTTON_BG),
        ButtonSkin { kind, ..default() },
        action,
    )
}

/// 左侧存档行给类型、收藏和时间保留空间，长名称在中间裁切。
pub fn spawn_save_puzzle_row(parent: &mut ChildSpawnerCommands, storage: String) {
    let action = SelectPuzzle(storage.clone());
    parent.spawn(list_row(action, false)).with_children(|row| {
        row.spawn(row_label(RowField::Kind, 11.0));
        row.spawn(Node {
            flex_grow: 1.0,
            flex_basis: Val::ZERO,
            min_width: Val::ZERO,
            height: percent(100),
            overflow: Overflow::clip(),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_child(row_label(RowField::Name, 13.0));
        row.spawn((row_meta(Color::WHITE), TextLayout::no_wrap()));
        row.spawn((
            text("★", 17.0, Color::srgb(0.45, 0.45, 0.47)),
            PreserveButtonTextColor,
            RowField::Favorite,
            ToggleFavorite(storage),
            Pickable::default(),
            Node {
                position_type: PositionType::Absolute,
                top: px(1),
                right: px(4),
                width: px(20),
                flex_shrink: 0.0,
                ..default()
            },
        ));
    });
}

/// 方案名称与删除工具拦截点击，新建行只保留名称。
pub fn spawn_save_solution_card(
    parent: &mut ChildSpawnerCommands,
    solution: Option<(String, bool)>,
) {
    let Some((name, completed)) = solution else {
        parent.spawn(list_row(NewSolution, false)).with_child((
            row_label(
                LocalizedText {
                    key: "button.new_solution",
                },
                15.0,
            ),
            Pickable::IGNORE,
        ));
        return;
    };
    let action = SelectSolution(name.clone());
    parent
        .spawn(list_row(action, completed))
        .with_children(|row| {
            row.spawn((
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(5),
                    min_height: px(36),
                    min_width: px(115),
                    max_width: percent(60),
                    ..default()
                },
                NameField::Solution(name.clone()),
                SolutionTool(name.clone(), Rename(SaveTarget::Solution)),
                Pickable::default(),
            ))
            .with_children(|field| {
                field.spawn((row_label(RowField::Name, 15.0), Pickable::IGNORE));
                spawn_ui_icon(field, UiIcon::Edit, 16.0);
            });
            if completed {
                row.spawn((
                    localized_text("level.completed", 12.0, Color::srgb_u8(29, 114, 77)),
                    PreserveButtonTextColor,
                    Pickable::IGNORE,
                ));
            }
            row.spawn((row_meta(CONTROL_TEXT), Pickable::IGNORE));
            spawn_list_tool(
                row,
                SolutionTool(name, Delete(SaveTarget::Solution)),
                UiIcon::Delete,
            );
        });
}

/// 两列的相对时间统一靠右显示。
fn row_meta(color: Color) -> impl Bundle {
    (
        text("", 11.0, color),
        RowField::Meta,
        Node {
            margin: UiRect::left(Val::Auto),
            min_width: Val::ZERO,
            ..default()
        },
    )
}

/// 统一行内字段的单行裁切和更新标记。
fn row_label(field: impl Component, font_size: f32) -> impl Bundle {
    (
        text("", font_size, Color::WHITE),
        field,
        TextLayout::no_wrap(),
        Node {
            max_width: percent(100),
            min_width: Val::ZERO,
            flex_shrink: 1.0,
            overflow: Overflow::clip(),
            ..default()
        },
    )
}
