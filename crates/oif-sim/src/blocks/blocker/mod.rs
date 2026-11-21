use crate::blocks::BlockKind;
pub struct BlockerBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: BlockerBlock = BlockerBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Blocker);
