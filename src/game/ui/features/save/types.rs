/// 玩家存档列表的四种显示范围。
#[derive(bevy::prelude::Component, Clone, Copy, Default, Eq, PartialEq)]
pub enum ArchiveFilter {
    #[default]
    All,
    Puzzle,
    Free,
    Favorite,
}

impl ArchiveFilter {
    /// 玩家看到的关卡、自由世界或收藏存档。
    pub fn includes(self, entry: &crate::shared::save::SaveEntry) -> bool {
        use crate::shared::save::SaveKind;
        match self {
            Self::All => true,
            Self::Puzzle => entry.kind == SaveKind::Puzzle,
            Self::Free => entry.kind == SaveKind::Free,
            Self::Favorite => entry.favorite,
        }
    }
}

/// 行内编辑和删除直接针对本行方案。
#[derive(bevy::prelude::Component)]
pub struct SolutionTool(pub String, pub SaveListAction);

use bevy::prelude::*;
use bevy::tasks::Task;

#[derive(Component, Clone, Debug, Eq, PartialEq)]
pub enum SaveListAction {
    NewPuzzle,
    NewFree,
    NewSolution,
    /// 选中左侧顶层世界（Puzzle / Free）
    SelectPuzzle(String),
    /// 选中右下角方案方块
    SelectSolution(String),
    /// 切换左侧存档收藏状态
    ToggleFavorite(String),
    /// 封面标题右侧：编辑当前选中谜题
    EditSelectedPuzzle,
    /// 封面标题右侧：重命名当前选中顶层世界
    RenameSelectedPuzzle,
    /// 封面标题右侧：删除当前选中顶层世界
    DeleteSelectedPuzzle,
    /// 方案栏右侧：重命名当前选中方案
    RenameSelectedSolution,
    /// 方案栏右侧：删除当前选中方案
    DeleteSelectedSolution,
    /// 页脚右：开始游戏（Free 或 Puzzle+方案）
    StartGame,
    Back,
}

#[derive(Component)]
pub struct SaveListCloseButton;

#[derive(Component)]
pub struct SaveListPanel;

/// 左侧谜题列表行容器
#[derive(Component, Clone, Copy)]
pub struct SaveListPuzzleRows;

/// 右下角方案横向网格容器
#[derive(Component, Clone, Copy)]
pub struct SaveListSolutionRows;

/// 方案区（标题和横向方块），Free 选中时隐藏
#[derive(Component)]
pub struct SaveListSolutionSection;

/// Free 选中时显示的中央提示
#[derive(Component)]
pub struct SaveListFreeHint;

/// 封面展示宿主（裁剪区）
#[derive(Component)]
pub struct SaveListCoverHost;

/// 关卡目标和操作提示，在封面区域显示可滚动说明。
#[derive(Component)]
pub struct SaveListLevelDescription;

/// 封面 ImageNode
#[derive(Component)]
pub struct SaveListCoverImage;

/// 封面加载中提示
#[derive(Component)]
pub struct SaveListCoverLoading;

#[derive(Component)]
pub struct SaveListTitleText;

/// 右侧封面上方显示当前存档名称的标题。
#[derive(Component)]
pub struct SaveListPreviewTitle;

/// 存档行主标题（名字）
#[derive(Component)]
pub struct SaveListRowName;

/// 左侧存档列表的纯平背景行
#[derive(Component)]
pub struct SaveListSaveRow;

/// 存档行类型
#[derive(Component)]
pub struct SaveListRowKind;

/// 存档行最近进入时间
#[derive(Component)]
pub struct SaveListRowMeta;

/// 存档行收藏星标
#[derive(Component)]
pub struct SaveListFavoriteStar;

#[derive(Resource, Default)]
pub struct SaveListRenderState {
    pub filter: ArchiveFilter,
    pub puzzle_keys: Vec<String>,
    pub solution_keys: Vec<(String, bool)>,
    /// 行重建后下一帧再刷按钮样式/标签
    pub paint_buttons: bool,
    /// 本帧刚重建过行（样式系统勿清 paint_buttons）
    pub rows_rebuilt: bool,
    /// 当前请求中的封面存档路径（storage_path），无选中时为 ""
    pub cover_key: Option<String>,
    /// 后台读盘/解码封面；(路径, 解码结果)
    pub cover_task: Option<Task<(String, Option<Image>)>>,
}
