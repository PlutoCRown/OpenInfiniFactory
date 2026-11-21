use crate::blocks::BlockKind;
pub struct RotatorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: RotatorBlock = RotatorBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Rotator);
