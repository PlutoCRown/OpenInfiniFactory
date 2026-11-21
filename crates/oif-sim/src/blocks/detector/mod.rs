use crate::blocks::BlockKind;
pub struct DetectorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: DetectorBlock = DetectorBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Detector);
