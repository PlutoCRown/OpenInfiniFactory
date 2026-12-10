//! 预烘焙方块图标路径（工厂/编辑系统块）；与 bake_scene_icons --factory 共用

use std::path::PathBuf;

use crate::game::blocks::BlockKind;
use crate::shared::platform;

/// 选区工具图标（非 BlockKind）
pub const SELECTION_ICON_RELPATH: &str = "factory_blocks/selection/icon.png";

/// 灯面板物品图标（非 BlockKind）
pub const LIGHT_PANEL_ICON_RELPATH: &str = "factory_blocks/light_panel/icon.png";

/// 统一维护烘焙筛选标识和路径，特殊变体可以共用模型目录。
fn icon_spec(kind: BlockKind) -> Option<(&'static str, &'static str)> {
    use BlockKind::*;
    Some(match kind {
        Platform => ("platform", "factory_blocks/platform/icon.png"),
        Welder => ("welder", "factory_blocks/welder/icon.png"),
        DownWelder => ("down_welder", "factory_blocks/welder/icon_down.png"),
        Conveyor => ("conveyor", "factory_blocks/conveyor/icon.png"),
        ReverseConveyor => (
            "reverse_conveyor",
            "factory_blocks/conveyor/icon_reverse.png",
        ),
        Detector => ("detector", "factory_blocks/detector/icon.png"),
        DownDetector => ("down_detector", "factory_blocks/detector/icon_down.png"),
        Wire => ("wire", "factory_blocks/wire/icon.png"),
        Pusher => ("pusher", "factory_blocks/pusher/icon.png"),
        Lifter => ("lifter", "factory_blocks/lifter/icon.png"),
        Rotator => ("rotator", "factory_blocks/rotator/icon.png"),
        CounterRotator => ("counter_rotator", "factory_blocks/counter_rotator/icon.png"),
        Blocker => ("blocker", "factory_blocks/blocker/icon.png"),
        Drill => ("drill", "factory_blocks/drill/icon.png"),
        Laser => ("laser", "factory_blocks/laser/icon.png"),
        Mirror => ("mirror", "factory_blocks/mirror/icon.png"),
        VerticalMirror => ("vertical_mirror", "factory_blocks/vertical_mirror/icon.png"),
        Splitter => ("splitter", "factory_blocks/splitter/icon.png"),
        SuctionCup => ("suction_cup", "factory_blocks/suction_cup/icon.png"),
        Sign => ("sign", "block_icons/sign.png"),
        Generator => ("generator", "block_icons/generator.png"),
        Goal => ("goal", "block_icons/goal.png"),
        Converter => ("converter", "factory_blocks/converter/icon.png"),
        Stamper => ("stamper", "factory_blocks/stamper/icon.png"),
        Roller => ("roller", "factory_blocks/roller/icon.png"),
        Teleport => ("teleport", "block_icons/teleport.png"),
        Scene(_) | Material(_) | Stamp(_) | WeldPoint | DrillHead | PusherHead => return None,
    })
}

/// 预烘焙图标相对资源目录的路径。
pub fn baked_block_icon_relpath(kind: BlockKind) -> Option<&'static str> {
    icon_spec(kind).map(|(_, path)| path)
}

/// 烘焙工具按短标识筛选方块。
pub fn baked_block_icon_only_id(kind: BlockKind) -> Option<&'static str> {
    icon_spec(kind).map(|(id, _)| id)
}

/// 预烘焙图标绝对路径
pub fn baked_block_icon_path(kind: BlockKind) -> Option<PathBuf> {
    baked_block_icon_relpath(kind).map(|rel| PathBuf::from(platform::asset_path()).join(rel))
}

/// 选区工具图标绝对路径
pub fn selection_icon_path() -> PathBuf {
    PathBuf::from(platform::asset_path()).join(SELECTION_ICON_RELPATH)
}

/// 灯面板物品图标绝对路径
pub fn light_panel_icon_path() -> PathBuf {
    PathBuf::from(platform::asset_path()).join(LIGHT_PANEL_ICON_RELPATH)
}

/// 需要预烘焙图标的工厂/系统方块（热键栏用）
pub fn bakeable_block_icon_kinds() -> Vec<BlockKind> {
    use crate::game::blocks::{PLAY_BLOCKS, edit_blocks};

    let mut kinds = Vec::new();
    for kind in edit_blocks().into_iter().chain(PLAY_BLOCKS) {
        if baked_block_icon_relpath(kind).is_none() {
            continue;
        }
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}
