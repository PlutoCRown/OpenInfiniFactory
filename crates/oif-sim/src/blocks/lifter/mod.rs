use crate::blocks::BlockKind;
pub struct LifterBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: LifterBlock = LifterBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Lifter);
