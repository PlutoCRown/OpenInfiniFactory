use crate::shared::save::{SaveCollection, SaveEntry, SaveKind, SaveSlot, SaveState};
use bevy::prelude::*;
use bevy::tasks::Task;

/// 玩家存档列表的四种显示范围。
#[derive(Component, Clone, Copy, Default, Eq, PartialEq)]
pub enum ArchiveFilter {
    #[default]
    All,
    Puzzle,
    Free,
    Favorite,
}

impl ArchiveFilter {
    /// 玩家看到的关卡、自由世界或收藏存档。
    pub fn worlds(self, state: &SaveState) -> impl Iterator<Item = &SaveEntry> {
        state.top_level_worlds().filter(move |entry| match self {
            Self::All => true,
            Self::Puzzle => entry.kind == SaveKind::Puzzle,
            Self::Free => entry.kind == SaveKind::Free,
            Self::Favorite => entry.favorite,
        })
    }
}

/// 行内编辑和删除直接针对本行方案。
#[derive(Component)]
pub struct SolutionTool(pub String, pub SaveListAction);

/// 存档列表中可选择的两类条目。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveTarget {
    World,
    Solution,
}

/// 由列表热区发出的动作，编辑和删除共用同一种目标。
#[derive(Message, Component, Clone, Debug, Eq, PartialEq)]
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
    Rename(SaveTarget),
    Delete(SaveTarget),
    /// 页脚右：开始游戏（Free 或 Puzzle+方案）
    StartGame,
    Back,
}

/// 每个列表宿主保存自己上次渲染的行键，卸载时随节点释放。
#[derive(Component, Default)]
pub struct SaveRows<K: Send + Sync + 'static>(pub Vec<K>);

/// 左侧列表按存档目录和类型缓存对应的行与标签。
pub type SaveListPuzzleRows = SaveRows<(String, SaveKind, SaveCollection)>;
/// 方案完成状态改变时更新标记，末尾空项表示新建按钮。
pub type SaveListSolutionRows = SaveRows<Option<(String, bool)>>;

/// 选中自由世界时用提示替换方案区。
#[derive(Component, PartialEq)]
pub enum SaveSection {
    Solutions,
    FreeHint,
}

/// 随选中项或语言变化的存档页文本。
#[derive(Component)]
pub enum SaveLabel {
    Title,
    Preview,
    Description,
}

/// 在预览区本身裁剪封面，透明占位不会改变子节点布局。
#[derive(Component)]
#[require(ImageNode)]
pub struct SaveListCoverHost;

/// 封面加载中提示
#[derive(Component)]
pub struct SaveListCoverLoading;

/// 单个文本绑定只更新它在存档行中负责的字段。
#[derive(Component)]
pub enum RowField {
    Name,
    Meta,
    Favorite,
}

/// 存档页挂载期间保留筛选和封面加载状态。
#[derive(Resource, Default)]
pub struct SaveListRenderState {
    pub filter: ArchiveFilter,
    /// 首次挂载或筛选切换时刷新行内容。
    pub paint_buttons: bool,
    /// 预览和进入世界时共用同一槽位及其已解码图片。
    pub cover_slot: Option<SaveSlot>,
    pub cover_image: Option<Handle<Image>>,
    /// 始终只保留当前选中的解码任务。
    pub cover_task: Option<Task<Option<Image>>>,
}
