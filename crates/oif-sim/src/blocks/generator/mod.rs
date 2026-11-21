use crate::blocks::BlockKind;
pub struct GeneratorBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: GeneratorBlock = GeneratorBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Generator);
