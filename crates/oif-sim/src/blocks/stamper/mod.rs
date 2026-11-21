use crate::blocks::BlockKind;
pub struct StamperBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: StamperBlock = StamperBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Stamper);
