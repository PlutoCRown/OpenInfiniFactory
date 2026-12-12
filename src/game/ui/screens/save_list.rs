use crate::game::ui::core::text_input::NameField;
use crate::game::ui::features::save::sidebar::{SaveSidebar, spawn_divider};
use bevy::prelude::*;
use bevy::ui_widgets::ScrollArea;

use crate::game::ui::components::{
    BUTTON_BG, ButtonKind, ButtonSkin, CONTROL_TEXT, PanelOptions, PreserveButtonTextColor, UiIcon,
    button_glyph, centered_node, default_button_size, form::spawn_compact_tab, localized_text,
    overlay_node, raised_border, recessed_surface, scroll_viewport, spawn_icon_button,
    spawn_panel_with_title, styled_button, tab_bar, text, text_button,
};
use crate::game::ui::core::StartMenuPage;
use crate::game::ui::features::save::{save_list_title, types::*};
use crate::game::ui::types::{LocalizedText, PanelVisibility};
use crate::shared::{
    i18n::I18n,
    save::{SaveCollection, SaveKind},
};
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
                    ..default()
                })
                .with_children(|body| {
                    spawn_puzzle_column(body);
                    spawn_divider(body);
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

/// 左栏直接展示存档行，下方保留新建操作。
fn spawn_puzzle_column(body: &mut ChildSpawnerCommands) {
    body.spawn((
        SaveSidebar,
        scroll_column(
            Node {
                width: percent(32),
                min_width: Val::ZERO,
                flex_shrink: 0.0,
                ..default()
            },
            BUTTON_BG,
        ),
    ))
    .with_children(|column| {
        column
            .spawn((scroll_viewport(60.0), ScrollArea))
            .with_child((row_column(6.0, 8.0), SaveListPuzzleRows::default()));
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
            header
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: px(8),
                    margin: UiRect::left(Val::Auto),
                    flex_shrink: 0.,
                    ..default()
                })
                .with_children(|tools| {
                    tools.spawn(text_action(EditSelectedPuzzle, "button.edit_puzzle"));
                    spawn_list_tool(tools, Delete(SaveTarget::World), UiIcon::Delete);
                });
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

/// 页脚只保留靠右的开始操作，返回由标题栏关闭按钮处理。
fn spawn_footer(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(Node {
            min_height: px(40),
            justify_content: JustifyContent::FlexEnd,
            ..row(0.0)
        })
        .with_children(|footer| {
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
    spawn_icon_button(parent, action, image, default_button_size(30.));
}

/// 两列行共用选中热区、外观和横向布局；新建方案与普通方案具有相同高度。
fn list_row(action: SaveListAction, completed: bool) -> impl Bundle {
    let row = if matches!(action, SelectPuzzle(_)) {
        Node {
            height: px(48),
            padding: UiRect::axes(px(12), px(6)),
            overflow: Overflow::clip(),
            ..row(8.0)
        }
    } else {
        Node {
            min_height: px(52),
            padding: UiRect::axes(px(12), px(6)),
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

/// 用低饱和底色和深色文字区分存档类型，选中行时保留标签配色。
fn save_kind_tag(kind: SaveKind, collection: SaveCollection) -> impl Bundle {
    let (key, fill, ink) = match kind {
        SaveKind::Puzzle if collection == SaveCollection::Levels => (
            "save.kind.level",
            Color::srgb_u8(238, 231, 249),
            Color::srgb_u8(93, 66, 134),
        ),
        SaveKind::Puzzle => (
            "save.kind.puzzle",
            Color::srgb_u8(220, 235, 249),
            Color::srgb_u8(41, 86, 128),
        ),
        SaveKind::Free => (
            "save.kind.free",
            Color::srgb_u8(218, 241, 228),
            Color::srgb_u8(32, 103, 75),
        ),
        SaveKind::Solution => (
            "save.kind.solution",
            Color::srgb_u8(250, 237, 212),
            Color::srgb_u8(127, 83, 30),
        ),
    };
    (
        Node {
            padding: UiRect::axes(px(7), px(3)),
            border_radius: BorderRadius::all(px(5)),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(fill),
        Pickable::IGNORE,
        children![(
            localized_text(key, 10.5, ink),
            TextLayout::no_wrap(),
            PreserveButtonTextColor,
            Pickable::IGNORE
        )],
    )
}

/// 左侧存档行给类型、收藏和时间保留空间，长名称在中间裁切。
pub fn spawn_save_puzzle_row(
    parent: &mut ChildSpawnerCommands,
    (storage, kind, collection): (String, SaveKind, SaveCollection),
) {
    let action = SelectPuzzle(storage.clone());
    parent.spawn(list_row(action, false)).with_children(|row| {
        row.spawn(save_kind_tag(kind, collection));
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
        row.spawn(row_meta(CONTROL_TEXT));
        row.spawn((
            text("★", 17.0, Color::srgb(0.45, 0.45, 0.47)),
            PreserveButtonTextColor,
            RowField::Favorite,
            ToggleFavorite(storage),
            Pickable::default(),
            Node {
                width: px(26),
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
            // 空白处留给方案选中和双击启动，只有实际名称和图标触发改名。
            row.spawn(Node {
                flex_basis: px(105),
                flex_grow: 1.,
                min_width: Val::ZERO,
                ..default()
            })
            .with_children(|space| {
                space
                    .spawn((
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: px(5),
                            min_height: px(36),
                            min_width: Val::ZERO,
                            max_width: percent(100),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        NameField::Solution(name.clone()),
                        SolutionTool(name.clone(), Rename(SaveTarget::Solution)),
                        Pickable::default(),
                    ))
                    .with_children(|field| {
                        field.spawn((row_label(RowField::Name, 15.0), Pickable::IGNORE));
                        field.spawn(button_glyph(UiIcon::Edit, 32.));
                    });
            });
            if completed {
                row.spawn((
                    localized_text("level.completed", 12.0, Color::srgb_u8(29, 114, 77)),
                    PreserveButtonTextColor,
                    TextLayout::no_wrap(),
                    Node {
                        flex_shrink: 0.,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            row.spawn(Node {
                margin: UiRect::left(Val::Auto),
                flex_shrink: 0.,
                column_gap: px(10),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|tools| {
                tools.spawn((row_meta(CONTROL_TEXT), Pickable::IGNORE));
                spawn_list_tool(
                    tools,
                    SolutionTool(name, Delete(SaveTarget::Solution)),
                    UiIcon::Delete,
                );
            });
        });
}

/// 两列的相对时间统一靠右显示。
fn row_meta(color: Color) -> impl Bundle {
    (
        text("", 11.0, color),
        RowField::Meta,
        TextLayout::no_wrap(),
        Node {
            margin: UiRect::left(Val::Auto),
            flex_shrink: 0.,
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
