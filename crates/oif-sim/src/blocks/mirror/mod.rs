use crate::blocks::BlockKind;

// 水平镜子，可在模拟中反射水平激光
pub struct MirrorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: MirrorBlock = MirrorBlock;

mod behavior;
mod meta;

register_block!(BLOCK, BlockKind::Mirror);
