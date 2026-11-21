use crate::blocks::BlockKind;
pub struct RollerBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: RollerBlock = RollerBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Roller);
