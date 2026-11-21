use crate::blocks::BlockKind;
pub struct DrillHeadBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: DrillHeadBlock = DrillHeadBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::DrillHead);
