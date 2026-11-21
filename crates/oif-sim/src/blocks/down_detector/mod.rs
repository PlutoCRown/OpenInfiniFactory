use crate::blocks::BlockKind;
pub struct DownDetectorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: DownDetectorBlock = DownDetectorBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::DownDetector);
