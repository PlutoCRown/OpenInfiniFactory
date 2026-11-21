use crate::blocks::BlockKind;
pub struct DrillBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: DrillBlock = DrillBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Drill);
