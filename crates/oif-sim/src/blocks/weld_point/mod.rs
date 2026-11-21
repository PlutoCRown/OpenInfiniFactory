use crate::blocks::BlockKind;
pub struct WeldPointBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: WeldPointBlock = WeldPointBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::WeldPoint);
