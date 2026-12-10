use super::SaveFormatError;
use oif_sim::BlockKind;

/// 当前材料标签后附带资源名；旧材料标签只使用兜底值。
pub(super) const MATERIAL: u8 = 29;
/// 当前印花标签后附带资源名。
pub(super) const STAMP: u8 = 38;

/// 两个方向共用固定编号，带资源标识和旧编号的种类单独处理。
macro_rules! block_codes {
    ($($kind:ident = $code:literal),* $(,)?) => {
        /// 材料和印花只写标签，资源名由方块编码器追加。
        pub fn encode_kind(kind: BlockKind) -> u8 {
            match kind {
                $(BlockKind::$kind => $code,)*
                BlockKind::Material(_) => MATERIAL,
                BlockKind::Stamp(_) => STAMP,
                BlockKind::Scene(_) => panic!("encode_kind: scene blocks must use the string id section"),
            }
        }

        /// 兼容旧场景、材料和传送出口编号。
        pub fn decode_kind(id: u8) -> Result<BlockKind, SaveFormatError> {
            Ok(match id {
                $($code => BlockKind::$kind,)*
                1..=4 => BlockKind::Scene(oif_sim::blocks::fallback_scene_id()),
                27 => BlockKind::Teleport,
                MATERIAL | 30 | 31 | 35 => BlockKind::Material(oif_sim::blocks::fallback_material_id()),
                STAMP => BlockKind::stamp("red"),
                _ => return Err(SaveFormatError::UnknownBlockKind(id)),
            })
        }
    };
}

block_codes! {
    Platform = 0, Generator = 5, Welder = 6, DownWelder = 7,
    Conveyor = 8, ReverseConveyor = 9, Detector = 10, DownDetector = 11,
    Wire = 12, Pusher = 13, Lifter = 14, Rotator = 15,
    CounterRotator = 16, Blocker = 17, Drill = 18, Laser = 19,
    Mirror = 20, VerticalMirror = 21, Splitter = 22, Stamper = 23,
    Roller = 24, Converter = 25, Teleport = 26, Goal = 28,
    WeldPoint = 32, DrillHead = 33, SuctionCup = 34, Sign = 39,
    PusherHead = 40,
}
