use crate::blocks::BlockKind;

// 分光镜，同时具有水平与垂直镜面的反射能力
pub struct SplitterBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: SplitterBlock = SplitterBlock;

mod behavior;
mod meta;

register_block!(BLOCK, BlockKind::Splitter);
