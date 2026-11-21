use crate::blocks::BlockKind;
pub struct DownWelderBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: DownWelderBlock = DownWelderBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::DownWelder);
