use crate::blocks::BlockKind;
pub struct ConveyorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: ConveyorBlock = ConveyorBlock;

mod behavior;
mod meta;

register_block!(BLOCK, BlockKind::Conveyor);
