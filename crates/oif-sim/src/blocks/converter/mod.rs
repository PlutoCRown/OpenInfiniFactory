use crate::blocks::traits::BlockBehavior;
use crate::blocks::{BlockKind, MaterialProcessor};

pub struct ConverterBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: ConverterBlock = ConverterBlock;

mod meta;

impl BlockBehavior for ConverterBlock {
    fn is_directional(&self) -> bool {
        true
    }

    fn material_processor(&self) -> Option<MaterialProcessor> {
        Some(MaterialProcessor::Converter)
    }
}

register_block!(BLOCK, BlockKind::Converter);
