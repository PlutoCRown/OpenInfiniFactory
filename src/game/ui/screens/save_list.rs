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
    BUTTON_BG, ButtonKind, ButtonSkin, HorizontalWheelScroll, PanelOptions,
    PreserveButtonTextColor, UiIconAssets, button_border, default_button_size, raised_border,
    recessed_surface, spawn_panel_with_title, spawn_ui_icon, styled_button, text, text_button,
};
use crate::game::ui::core::StartMenuPage;

/// 外框与窗口之间保留窄边距，主体采用参考图的左右嵌套布局。
const SAVE_LIST_MARGIN: f32 = 12.0;
/// 列表、封面标题和底部操作区域使用的深灰凹槽底色。
const LIST_BG: Color = Color::srgb_u8(32, 30, 32);
/// 分类标题和封面下方控制台使用较浅的灰色。
const SECTION_BG: Color = Color::srgb_u8(62, 61, 62);
/// 分类标题和区块名称的暖白色。
const HEADING_COLOR: Color = Color::srgb(1.0, 0.902, 0.753);

/// 存档弹窗挂载时预解析的文案与图标。
pub struct SaveListSpawnCtx {
    pub title: String,
    pub preview_title: String,
    pub puzzle_heading: String,
    pub solution_heading: String,
    pub icons: UiIconAssets,
}

/// 存档窗口保留固定逻辑边距，尺寸跟随窗口和 UI 缩放。
pub fn save_list_panel_size(window_w: f32, window_h: f32, ui_scale: f32) -> (f32, f32) {
    let scale = ui_scale.max(0.01);
    (
        (window_w / scale - SAVE_LIST_MARGIN * 2.0).max(480.0),
        (window_h / scale - SAVE_LIST_MARGIN * 2.0).max(320.0),
    )
}

/// 组成左侧列表、右侧封面与方案横排网格，各区保留独立层级。
pub fn spawn_save_list(
    root: &mut ChildSpawnerCommands,
    panel_w: f32,
    panel_h: f32,
    ctx: SaveListSpawnCtx,
) {
    let SaveListSpawnCtx {
        title,
        puzzle_heading,
        solution_heading,
        preview_title,
        icons,
    } = ctx;
    spawn_panel_with_title(
        root,
        PanelOptions::new(panel_w, "save.title.play_solution")
            .with_height(panel_h)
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
            spawn_footer(content);
        },
    );
}

/// 左侧采用一个整体凹槽：分类标题、连续紧凑行和底部新建操作。
fn spawn_puzzle_column(body: &mut ChildSpawnerCommands, heading: String) {
    body.spawn(recessed_surface(
        Node {
            width: Val::Percent(24.0),
            max_width: Val::Px(360.0),
            min_width: Val::Px(220.0),
            height: Val::Percent(100.0),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            overflow: Overflow::clip(),
            ..default()
        },
        LIST_BG,
    ))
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
                    min_height: Val::Px(0.0),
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
                spawn_text_action(
                    actions,
                    SaveListAction::NewPuzzle,
                    Val::Auto,
                    ButtonKind::Standard,
                );
                spawn_text_action(
                    actions,
                    SaveListAction::NewFree,
                    Val::Auto,
                    ButtonKind::Standard,
                );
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
            overflow: Overflow::clip(),
            ..default()
        },
        SECTION_BG,
    ))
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
                        BackgroundColor(Color::srgba(0.12, 0.11, 0.12, 0.94)),
                        SaveListLevelDescription,
                    ));
                });
            });
        spawn_solution_strip(detail, heading, icons);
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
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                column_gap: Val::Px(8.0),
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(LIST_BG),
        ))
        .with_children(|header| {
            header.spawn((
                text(title, 14.0, HEADING_COLOR),
                TextLayout::no_wrap(),
                SaveListPreviewTitle,
                Node {
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    min_width: Val::Px(0.0),
                    overflow: Overflow::clip(),
                    ..default()
                },
            ));
            spawn_text_action(
                header,
                SaveListAction::EditSelectedPuzzle,
                Val::Auto,
                ButtonKind::Standard,
            );
            spawn_icon_action(
                header,
                SaveListAction::RenameSelectedPuzzle,
                icons.edit.clone(),
            );
            spawn_icon_action(
                header,
                SaveListAction::DeleteSelectedPuzzle,
                icons.delete.clone(),
            );
        });
}

/// 方案卡片在封面下方单行横排，空间不足时可横向滚动。
fn spawn_solution_strip(detail: &mut ChildSpawnerCommands, heading: String, icons: &UiIconAssets) {
    detail
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(270.0),
                max_height: Val::Vh(40.0),
                min_height: Val::ZERO,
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
                    spawn_icon_action(
                        header,
                        SaveListAction::RenameSelectedSolution,
                        icons.edit.clone(),
                    );
                    spawn_icon_action(
                        header,
                        SaveListAction::DeleteSelectedSolution,
                        icons.delete.clone(),
                    );
                });
            solutions
                .spawn((
                    recessed_surface(
                        Node {
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            min_height: Val::Px(0.0),
                            overflow: Overflow::scroll_x(),
                            ..default()
                        },
                        LIST_BG,
                    ),
                    ScrollArea,
                    HorizontalWheelScroll,
                ))
                .with_children(|viewport| {
                    viewport.spawn((
                        Node {
                            height: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Stretch,
                            column_gap: Val::Px(8.0),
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
        BackgroundColor(Color::srgb_u8(58, 58, 58)),
        BorderColor::all(Color::srgb(0.08, 0.075, 0.08)),
    )
}

/// 底栏以灰色返回、纯色留白和绿色开始组成，与内容凹槽保持独立。
fn spawn_footer(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Px(40.0),
            flex_shrink: 0.0,
            column_gap: Val::Px(12.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|footer| {
            spawn_text_action(
                footer,
                SaveListAction::Back,
                Val::Px(120.0),
                ButtonKind::Standard,
            );
            footer.spawn((
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            spawn_text_action(
                footer,
                SaveListAction::StartGame,
                Val::Px(300.0),
                ButtonKind::Positive,
            );
        });
}

/// 操作按钮由公共状态样式管理；宽度未指定时按文案自适应。
fn spawn_text_action(
    parent: &mut ChildSpawnerCommands,
    action: SaveListAction,
    width: Val,
    kind: ButtonKind,
) {
    let elastic = matches!(action, SaveListAction::NewPuzzle | SaveListAction::NewFree);
    parent
        .spawn((
            text_button(
                Node {
                    width,
                    height: Val::Px(default_button_size(30.0)),
                    flex_grow: if elastic { 1.0 } else { 0.0 },
                    flex_basis: if elastic { Val::Px(0.0) } else { Val::Auto },
                    flex_shrink: 0.0,
                    min_width: Val::Px(if elastic { 130.0 } else { 0.0 }),
                    ..default()
                },
                raised_border(),
                BUTTON_BG,
            ),
            ButtonSkin { kind, ..default() },
            action,
        ))
        .with_children(|button| {
            button.spawn(text("", if elastic { 12.0 } else { 13.0 }, Color::BLACK));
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
                    padding: UiRect::horizontal(Val::Px(10.0)),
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
                    width: Val::Px(20.0),
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
        });
}

/// 方案卡片以上部图案区分状态，下部显示名称与最近游玩时间。
pub fn spawn_save_solution_card(
    parent: &mut ChildSpawnerCommands,
    solution: Option<(String, bool)>,
) {
    let completed = solution.as_ref().is_some_and(|(_, completed)| *completed);
    let new_card = solution.is_none();
    let action = solution
        .map(|(name, _)| SaveListAction::SelectSolution(name))
        .unwrap_or(SaveListAction::NewSolution);
    parent
        .spawn((
            styled_button(
                Node {
                    width: Val::Px(234.0),
                    padding: UiRect::all(Val::Px(10.0)),
                    border: button_border(),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(5.0),
                    flex_shrink: 0.0,
                    overflow: Overflow::clip(),
                    ..default()
                },
                raised_border(),
                BUTTON_BG,
            ),
            ButtonSkin {
                kind: if completed {
                    ButtonKind::CompletedSolution
                } else {
                    ButtonKind::Standard
                },
                ..default()
            },
            action,
        ))
        .with_children(|card| {
            card.spawn((
                Node {
                    flex_grow: 1.0,
                    min_height: Val::ZERO,
                    overflow: Overflow::clip(),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    ..default()
                },
                BackgroundColor(if completed {
                    Color::srgb_u8(32, 73, 53)
                } else {
                    LIST_BG
                }),
                Pickable::IGNORE,
            ))
            .with_children(|face| {
                spawn_solution_symbol(face, new_card, completed);
                if completed {
                    face.spawn((
                        text("", 10.0, Color::srgb_u8(205, 245, 212)),
                        SaveListRowKind,
                        PreserveButtonTextColor,
                        Pickable::IGNORE,
                    ));
                }
            });
            card.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(55.0),
                    flex_shrink: 0.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|caption| {
                caption.spawn((save_row_label("", 16.0), SaveListRowName, Pickable::IGNORE));
                if !new_card {
                    caption.spawn((save_row_label("", 10.0), SaveListRowMeta, Pickable::IGNORE));
                }
            });
        });
}

/// 用界面线段绘制勾号、加号或图纸，让卡片图标与字体无关。
fn spawn_solution_symbol(parent: &mut ChildSpawnerCommands, new_card: bool, completed: bool) {
    let ink = if completed {
        Color::srgb_u8(174, 238, 182)
    } else {
        HEADING_COLOR
    };
    parent
        .spawn((
            Node {
                width: Val::Px(40.0),
                height: Val::Px(36.0),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|icon| {
            let mut stroke = |left, top, width, height, angle| {
                icon.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(left),
                        top: Val::Px(top),
                        width: Val::Px(width),
                        height: Val::Px(height),
                        ..default()
                    },
                    UiTransform::from_rotation(Rot2::degrees(angle)),
                    BackgroundColor(ink),
                    Pickable::IGNORE,
                ));
            };
            if completed {
                stroke(2.0, 20.0, 15.0, 5.0, 45.0);
                stroke(10.0, 15.0, 29.0, 5.0, -45.0);
            } else if new_card {
                stroke(5.0, 16.0, 30.0, 4.0, 0.0);
                stroke(18.0, 3.0, 4.0, 30.0, 0.0);
            } else {
                stroke(6.0, 2.0, 28.0, 2.0, 0.0);
                stroke(6.0, 32.0, 28.0, 2.0, 0.0);
                stroke(6.0, 4.0, 2.0, 28.0, 0.0);
                stroke(32.0, 4.0, 2.0, 28.0, 0.0);
                stroke(12.0, 12.0, 16.0, 2.0, 0.0);
                stroke(12.0, 20.0, 10.0, 2.0, 0.0);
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
