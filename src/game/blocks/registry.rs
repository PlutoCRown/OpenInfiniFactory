use super::{BlockKind, BlockPresent, presentation};
use oif_sim::blocks::BUILTIN_BLOCKS;
use oif_sim::blocks::{
    FALLBACK_MATERIAL_STRING_ID, FALLBACK_SCENE_STRING_ID, material_catalog, scene_catalog,
    stamp_catalog,
};

/// 枚举地图编辑器中可配置的方块。
pub fn edit_blocks() -> Vec<BlockKind> {
    let mut blocks: Vec<_> = BUILTIN_BLOCKS
        .iter()
        .copied()
        .filter(|kind| kind.is_editable())
        .collect();
    blocks.extend(scene_kinds());
    sort_blocks(&mut blocks);
    blocks
}

/// 枚举所有方块和资源包条目。
pub fn all_blocks() -> Vec<BlockKind> {
    let mut blocks = BUILTIN_BLOCKS.to_vec();
    blocks.extend(scene_kinds());
    blocks.extend(material_kinds());
    sort_blocks(&mut blocks);
    blocks
}

/// 取得除兜底块外的场景方块。
fn scene_kinds() -> Vec<BlockKind> {
    scene_catalog()
        .iter()
        .filter(|(_, def)| def.string_id != FALLBACK_SCENE_STRING_ID)
        .map(|(id, _)| BlockKind::Scene(id))
        .collect()
}

/// 取得除兜底块外的材料和印花。
fn material_kinds() -> Vec<BlockKind> {
    material_catalog()
        .iter()
        .filter(|(_, def)| def.string_id != FALLBACK_MATERIAL_STRING_ID)
        .map(|(id, _)| BlockKind::Material(id))
        .chain(stamp_catalog().iter().map(|(id, _)| BlockKind::Stamp(id)))
        .collect()
}

/// 物品栏的默认顺序，也用于编辑器里的工厂方块排序。
pub const PLAY_BLOCKS: [BlockKind; 20] = {
    use BlockKind::*;
    [
        Platform,
        Welder,
        DownWelder,
        Conveyor,
        ReverseConveyor,
        Detector,
        DownDetector,
        Wire,
        Pusher,
        Lifter,
        Rotator,
        CounterRotator,
        Blocker,
        Drill,
        Laser,
        Mirror,
        VerticalMirror,
        Splitter,
        SuctionCup,
        Sign,
    ]
};

/// 在游戏启动时检查模拟与表现的分层和能力一致。
pub fn assert_registry_consistent() {
    oif_sim::blocks::assert_registry_consistent();
    for &kind in BUILTIN_BLOCKS {
        debug_assert_eq!(
            kind.is_editable() || PLAY_BLOCKS.contains(&kind),
            presentation(kind).is_some()
        );
        if let Some(panel) = kind.ui_panel() {
            debug_assert!(crate::game::block_editing::spec::find(panel).is_some());
        }
    }
}

/// 使用稳定排序保留排序编号相同的条目顺序。
fn sort_blocks(blocks: &mut [BlockKind]) {
    blocks.sort_by_key(|kind| block_order(*kind));
}

/// 分配背包显示编号，保留资源包和虚拟块的顺序。
fn block_order(kind: BlockKind) -> usize {
    match kind {
        BlockKind::Scene(id) => id.0 as usize,
        BlockKind::Generator => 100,
        BlockKind::Goal => 101,
        BlockKind::Stamper => 122,
        BlockKind::Roller => 123,
        BlockKind::Converter => 124,
        BlockKind::Teleport => 125,
        BlockKind::Material(id) => 127 + id.0 as usize,
        BlockKind::Stamp(id) => 200 + id.0 as usize,
        BlockKind::WeldPoint => 300,
        BlockKind::DrillHead => 301,
        BlockKind::PusherHead => 304,
        other => {
            102 + PLAY_BLOCKS
                .iter()
                .position(|kind| *kind == other)
                .expect("play block order")
        }
    }
}
