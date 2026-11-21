use crate::blocks::BlockKind;

pub struct SuctionCupBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: SuctionCupBlock = SuctionCupBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::SuctionCup);
