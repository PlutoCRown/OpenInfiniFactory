use crate::blocks::BlockKind;
pub struct WelderBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: WelderBlock = WelderBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Welder);
