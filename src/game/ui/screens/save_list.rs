use crate::game::ui::core::text_input::NameField;
use bevy::prelude::*;
use bevy::ui::widget::NodeImageMode;
use bevy::ui_widgets::ScrollArea;

use super::super::types::{
    LocalizedText, PanelVisibility, SaveListAction, SaveListCloseButton, SaveListCoverHost,
    SaveListCoverImage, SaveListCoverLoading, SaveListFavoriteStar, SaveListFreeHint,
    SaveListLevelDescription, SaveListPanel, SaveListPreviewTitle, SaveListPuzzleRows,
    SaveListRowKind, SaveListRowMeta, SaveListRowName, SaveListSaveRow, SaveListSolutionRows,
    SaveListSolutionSection, SaveListTitleText,
};
use crate::game::ui::access::ui_icons;
use crate::game::ui::components::{
    BUTTON_BG, ButtonKind, ButtonSkin, PanelOptions, PreserveButtonTextColor, UiIconAssets,
    button_border, default_button_size, raised_border, recessed_surface, spawn_panel_with_title,
    spawn_ui_icon, styled_button, text, text_button,
};
use crate::game::ui::core::StartMenuPage;

/// 列表、封面标题和底部操作区域使用的深灰凹槽底色。
const LIST_BG: Color = Color::srgb_u8(239, 242, 238);
/// 分类标题和封面下方控制台使用较浅的灰色。
const SECTION_BG: Color = Color::srgb_u8(247, 248, 244);
/// 分类标题和区块名称的暖白色。
const HEADING_COLOR: Color = crate::game::ui::components::CONTROL_TEXT;

/// 存档弹窗挂载时预解析的文案与图标。
pub struct SaveListSpawnCtx {
    pub filters: bool,
    pub title: String,
    pub preview_title: String,
    pub puzzle_heading: String,
    pub solution_heading: String,
    pub icons: UiIconAssets,
}

/// 组成左侧列表、右侧封面与方案横排网格，各区保留独立层级。
pub fn spawn_save_list(root: &mut ChildSpawnerCommands, ctx: SaveListSpawnCtx) {
    let SaveListSpawnCtx {
        filters,
        title,
        puzzle_heading,
        solution_heading,
        preview_title,
        icons,
    } = ctx;
    spawn_panel_with_title(
        root,
        PanelOptions::viewport("save.title.play_solution", Val::Percent(100.0))
            .closable()
            .flat_content(),
        (
            SaveListPanel,
            PanelVisibility::StartMenuPage(StartMenuPage::SaveList),
        ),
        title,
        SaveListTitleText,
        (SaveListAction::Back, SaveListCloseButton),
        |content| {
            if filters {
                use crate::game::ui::features::save::types::ArchiveFilter::*;
                content
                    .spawn(crate::game::ui::components::tab_bar())
                    .with_children(|tabs| {
                        for (filter, label) in [
                            (All, "save.filter.all"),
                            (Puzzle, "save.kind.puzzle"),
                            (Free, "save.kind.free"),
                            (Favorite, "save.filter.favorite"),
                        ] {
                            tabs.spawn((
                                crate::game::ui::components::tab_button(Node {
                                    height: Val::Px(38.0),
                                    ..default()
                                }),
                                filter,
                            ))
                            .insert(ButtonSkin {
                                tab: true,
                                selected: filter == All,
                                ..default()
                            })
                            .with_child(
                                crate::game::ui::components::localized_text(
                                    label,
                                    14.0,
                                    HEADING_COLOR,
                                ),
                            );
                        }
                    });
            }
            content
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    min_height: Val::Px(0.0),
                    column_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(|body| {
                    spawn_puzzle_column(body, puzzle_heading);
                    spawn_right_column(body, solution_heading, preview_title, &icons);
                });
            spawn_footer(content, &icons);
        },
    );
}

/// 左侧采用一个整体凹槽：分类标题、连续紧凑行和底部新建操作。
fn spawn_puzzle_column(body: &mut ChildSpawnerCommands, heading: String) {
    body.spawn(recessed_surface(
        Node {
            width: Val::Percent(32.0),
            min_width: Val::Px(164.0),
            max_width: Val::Px(360.0),
            height: Val::Percent(100.0),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            overflow: Overflow::scroll_y(),
            ..default()
        },
        LIST_BG,
    ))
    .insert(ScrollArea)
    .with_children(|column| {
        column.spawn((
            section_heading(heading),
            LocalizedText {
                key: "save.title.select_puzzle_list",
            },
        ));
        column
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    min_height: Val::Px(42.0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollArea,
                ImageNode {
                    image: ui_icons().rules,
                    image_mode: NodeImageMode::Tiled {
                        tile_x: false,
                        tile_y: true,
                        stretch_value: 1.0,
                    },
                    ..default()
                },
            ))
            .with_children(|viewport| {
                viewport.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        flex_shrink: 0.0,
                        ..default()
                    },
                    SaveListPuzzleRows,
                ));
            });
        column
            .spawn(Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(6.0)),
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(6.0),
                flex_wrap: FlexWrap::Wrap,
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|actions| {
                spawn_text_action(actions, SaveListAction::NewPuzzle, ButtonKind::Standard);
                spawn_text_action(actions, SaveListAction::NewFree, ButtonKind::Standard);
            });
    });
}

/// 封面标题同行放存档操作，底部整条区域留给横向方案卡片。
fn spawn_right_column(
    body: &mut ChildSpawnerCommands,
    heading: String,
    preview_title: String,
    icons: &UiIconAssets,
) {
    body.spawn(recessed_surface(
        Node {
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            overflow: Overflow::scroll_y(),
            ..default()
        },
        SECTION_BG,
    ))
    .insert(ScrollArea)
    .with_children(|detail| {
        spawn_preview_header(detail, preview_title, icons);
        detail
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    min_height: Val::Px(100.0),
                    overflow: Overflow::clip(),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    position_type: PositionType::Relative,
                    ..default()
                },
                BackgroundColor(LIST_BG),
                SaveListCoverHost,
            ))
            .with_children(|host| {
                host.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        ..default()
                    },
                    ImageNode::default(),
                    SaveListCoverImage,
                    Pickable::IGNORE,
                ));
                host.spawn((
                    text("…", 16.0, HEADING_COLOR),
                    LocalizedText {
                        key: "save.cover_loading",
                    },
                    SaveListCoverLoading,
                    Visibility::Hidden,
                    Pickable::IGNORE,
                ));
                host.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        overflow: Overflow::scroll_y(),
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                    ScrollArea,
                ))
                .with_children(|description| {
                    description.spawn((
                        text("", 14.0, HEADING_COLOR),
                        Node {
                            display: Display::None,
                            width: Val::Percent(100.0),
                            padding: UiRect::all(Val::Px(12.0)),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.97, 0.98, 0.96, 0.94)),
                        SaveListLevelDescription,
                    ));
                });
            });
        spawn_solution_strip(detail, heading);
        detail.spawn((
            text("", 13.0, HEADING_COLOR),
            LocalizedText {
                key: "save.title.free_mode",
            },
            SaveListFreeHint,
            Visibility::Hidden,
            Node {
                display: Display::None,
                padding: UiRect::all(Val::Px(12.0)),
                flex_shrink: 0.0,
                ..default()
            },
        ));
    });
}

/// 当前存档名称弹性占宽，编辑、重命名与红色删除按钮靠右排列。
fn spawn_preview_header(detail: &mut ChildSpawnerCommands, title: String, icons: &UiIconAssets) {
    detail
        .spawn((
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(48.0),
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(6.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                column_gap: Val::Px(8.0),
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(LIST_BG),
        ))
        .with_children(|header| {
            header
                .spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: Val::Px(120.0),
                    min_width: Val::ZERO,
                    min_height: Val::Px(36.0),
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    overflow: Overflow::clip(),
                    ..default()
                })
                .insert((
                    NameField::Puzzle,
                    SaveListAction::RenameSelectedPuzzle,
                    Pickable::default(),
                ))
                .with_children(|field| {
                    field.spawn((
                        Pickable::IGNORE,
                        text(title, 14.0, HEADING_COLOR),
                        TextLayout::no_wrap(),
                        SaveListPreviewTitle,
                    ));
                    spawn_icon_action(
                        field,
                        SaveListAction::RenameSelectedPuzzle,
                        icons.edit.clone(),
                    );
                });
            header
                .spawn(Node {
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(4.0),
                    flex_wrap: FlexWrap::Wrap,
                    max_width: Val::Percent(100.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|actions| {
                    spawn_text_action(
                        actions,
                        SaveListAction::EditSelectedPuzzle,
                        ButtonKind::Standard,
                    );
                });
        });
}

/// 封面下方的方案列表可纵向滚动。
fn spawn_solution_strip(detail: &mut ChildSpawnerCommands, heading: String) {
    detail
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(270.0),
                max_height: Val::Vh(40.0),
                min_height: Val::Px(170.0),
                flex_shrink: 1.0,
                overflow: Overflow::clip(),
                padding: UiRect::all(Val::Px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            SaveListSolutionSection,
        ))
        .with_children(|solutions| {
            solutions
                .spawn(Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(default_button_size(30.0)),
                    flex_shrink: 0.0,
                    column_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|header| {
                    header.spawn((
                        text(heading, 14.0, HEADING_COLOR),
                        LocalizedText {
                            key: "save.title.select_solution",
                        },
                        Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    ));
                });
            solutions
                .spawn((
                    recessed_surface(
                        Node {
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            min_height: Val::Px(0.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        LIST_BG,
                    ),
                    ScrollArea,
                ))
                .with_children(|viewport| {
                    viewport.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Stretch,
                            row_gap: Val::Px(8.0),
                            padding: UiRect::all(Val::Px(6.0)),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        SaveListSolutionRows,
                    ));
                });
        });
}

/// 存档分类使用浅灰标题带与暖色文字。
fn section_heading(value: impl Into<String>) -> impl Bundle {
    (
        text(value, 14.0, HEADING_COLOR),
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(34.0),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            border: UiRect::bottom(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(Color::srgb_u8(224, 230, 226)),
        BorderColor::all(Color::srgb_u8(179, 190, 186)),
    )
}

/// 底栏以灰色返回、纯色留白和绿色开始组成，与内容凹槽保持独立。
fn spawn_footer(panel: &mut ChildSpawnerCommands, icons: &UiIconAssets) {
    panel
        .spawn(Node {
            width: Val::Percent(100.0),
            min_height: Val::Px(40.0),
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(6.0),
            flex_shrink: 0.0,
            column_gap: Val::Px(12.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexStart,
            ..default()
        })
        .with_children(|footer| {
            spawn_text_action(footer, SaveListAction::Back, ButtonKind::Standard);
            spawn_icon_action(
                footer,
                SaveListAction::DeleteSelectedPuzzle,
                icons.delete.clone(),
            );
            footer.spawn((
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            spawn_text_action(footer, SaveListAction::StartGame, ButtonKind::Positive);
        });
}

/// 操作按钮由公共状态样式管理；宽度未指定时按文案自适应。
fn spawn_text_action(parent: &mut ChildSpawnerCommands, action: SaveListAction, kind: ButtonKind) {
    let elastic = matches!(action, SaveListAction::NewPuzzle | SaveListAction::NewFree);
    parent
        .spawn((
            text_button(
                Node {
                    height: Val::Px(default_button_size(30.0)),
                    flex_grow: if elastic { 1.0 } else { 0.0 },
                    flex_basis: if elastic { Val::Px(145.0) } else { Val::Auto },
                    max_width: Val::Percent(100.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                raised_border(),
                BUTTON_BG,
            ),
            ButtonSkin { kind, ..default() },
            action,
        ))
        .with_children(|button| {
            button.spawn((
                text("", if elastic { 12.0 } else { 13.0 }, Color::BLACK),
                TextLayout::no_wrap(),
            ));
        });
}

/// 小型图标按钮供存档和方案的重命名、删除操作复用。
fn spawn_icon_action(
    parent: &mut ChildSpawnerCommands,
    action: SaveListAction,
    image: Handle<Image>,
) {
    let kind = if matches!(
        action,
        SaveListAction::DeleteSelectedPuzzle | SaveListAction::DeleteSelectedSolution
    ) {
        ButtonKind::Destructive
    } else {
        ButtonKind::Standard
    };
    spawn_icon_button(parent, action, kind, image);
}

/// 通过独立热区响应行内操作，点击不会触发行的双击进入。
fn spawn_icon_button(
    parent: &mut ChildSpawnerCommands,
    action: impl Bundle,
    kind: ButtonKind,
    image: Handle<Image>,
) {
    parent
        .spawn((
            styled_button(
                Node {
                    width: Val::Px(default_button_size(30.0)),
                    height: Val::Px(default_button_size(30.0)),
                    border: button_border(),
                    flex_shrink: 0.0,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                raised_border(),
                BUTTON_BG,
            ),
            ButtonSkin { kind, ..default() },
            action,
        ))
        .with_children(|button| {
            spawn_ui_icon(button, image, 14.0);
        });
}

/// 左侧存档采用连续深色行，选中与悬停使用参考图的金色底和黑字。
pub fn spawn_save_puzzle_row(parent: &mut ChildSpawnerCommands, storage: String) {
    let favorite_storage = storage.clone();
    parent
        .spawn((
            styled_button(
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(34.0),
                    padding: UiRect {
                        left: Val::Px(10.0),
                        right: Val::Px(29.0),
                        ..default()
                    },
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    flex_shrink: 0.0,
                    border: UiRect::axes(Val::Px(0.0), Val::Px(1.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                raised_border(),
                LIST_BG,
            ),
            ButtonSkin {
                kind: ButtonKind::List,
                ..default()
            },
            SaveListSaveRow,
            SaveListAction::SelectPuzzle(storage),
        ))
        .with_children(|button| {
            button.spawn((save_row_label("", 11.0), SaveListRowKind));
            spawn_row_name(button);
            button.spawn((
                text("", 11.0, Color::WHITE),
                TextLayout::no_wrap(),
                SaveListRowMeta,
                Node {
                    margin: UiRect::left(Val::Auto),
                    flex_shrink: 1.0,
                    min_width: Val::Px(0.0),
                    ..default()
                },
            ));
            button.spawn((
                text("★", 17.0, Color::srgb(0.45, 0.45, 0.47)),
                PreserveButtonTextColor,
                SaveListFavoriteStar,
                SaveListAction::ToggleFavorite(favorite_storage),
                Pickable {
                    should_block_lower: true,
                    is_hoverable: true,
                },
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(1.0),
                    right: Val::Px(4.0),
                    width: Val::Px(20.0),
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
        });
}

/// 整行支持选中和双击进入，通关状态紧跟名称。
pub fn spawn_save_solution_card(
    parent: &mut ChildSpawnerCommands,
    solution: Option<(String, bool)>,
) {
    let completed = solution.as_ref().is_some_and(|(_, completed)| *completed);
    use crate::game::ui::features::save::types::SolutionTool;
    let tools = solution
        .as_ref()
        .map(|(name, _)| (name.clone(), ui_icons()));
    let action = solution
        .map(|(name, _)| SaveListAction::SelectSolution(name))
        .unwrap_or(SaveListAction::NewSolution);
    let mut entity = parent.spawn((
        styled_button(
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(40.0),
                padding: UiRect::horizontal(Val::Px(12.0)),
                column_gap: Val::Px(9.0),
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            raised_border(),
            BUTTON_BG,
        ),
        ButtonSkin {
            kind: if completed {
                ButtonKind::CompletedSolution
            } else {
                ButtonKind::List
            },
            ..default()
        },
        action,
    ));
    entity.with_children(|row| {
        if let Some((name, icons)) = &tools {
            row.spawn((
                Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(5.0),
                    min_height: Val::Px(36.0),
                    min_width: Val::Px(115.0),
                    max_width: Val::Percent(60.0),
                    ..default()
                },
                NameField::Solution(name.clone()),
                SolutionTool(name.clone(), SaveListAction::RenameSelectedSolution),
                Pickable::default(),
            ))
            .with_children(|field| {
                field.spawn((save_row_label("", 15.0), SaveListRowName, Pickable::IGNORE));
                spawn_ui_icon(field, icons.edit.clone(), 16.0);
            });
        } else {
            row.spawn((save_row_label("", 15.0), SaveListRowName, Pickable::IGNORE));
        }
        if completed {
            row.spawn((
                text("", 12.0, Color::srgb_u8(29, 114, 77)),
                SaveListRowKind,
                PreserveButtonTextColor,
                Pickable::IGNORE,
            ));
        }
        if let Some((name, icons)) = tools {
            row.spawn((
                text("", 11.0, HEADING_COLOR),
                SaveListRowMeta,
                Node {
                    margin: UiRect::left(Val::Auto),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            spawn_icon_button(
                row,
                SolutionTool(name, SaveListAction::DeleteSelectedSolution),
                ButtonKind::Destructive,
                icons.delete,
            );
        }
    });
}

/// 列表文字保持单行，超出时裁切而不撑开父级。
fn save_row_label(value: impl Into<String>, font_size: f32) -> impl Bundle {
    (
        text(value, font_size, Color::WHITE),
        TextLayout::no_wrap(),
        Node {
            max_width: Val::Percent(100.0),
            min_width: Val::Px(0.0),
            flex_shrink: 1.0,
            overflow: Overflow::clip(),
            ..default()
        },
    )
}

/// 为长存档名称提供独立裁切区域，给收藏和时间保留固定空间。
fn spawn_row_name(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(Node {
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            height: Val::Percent(100.0),
            overflow: Overflow::clip(),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|label| {
            label.spawn((save_row_label("", 13.0), SaveListRowName));
        });
}
