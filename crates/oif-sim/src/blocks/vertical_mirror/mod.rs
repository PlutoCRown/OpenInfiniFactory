use crate::blocks::BlockKind;

// 垂直镜子，可在模拟中反射竖直/水平激光
pub struct VerticalMirrorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: VerticalMirrorBlock = VerticalMirrorBlock;

mod behavior;
mod meta;

register_block!(BLOCK, BlockKind::VerticalMirror);
