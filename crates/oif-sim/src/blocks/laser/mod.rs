use crate::blocks::BlockKind;
pub struct LaserBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: LaserBlock = LaserBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Laser);
