use crate::blocks::BlockKind;
pub struct ReverseConveyorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: ReverseConveyorBlock = ReverseConveyorBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::ReverseConveyor);
