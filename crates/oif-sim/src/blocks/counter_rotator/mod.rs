use crate::blocks::BlockKind;
pub struct CounterRotatorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: CounterRotatorBlock = CounterRotatorBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::CounterRotator);
