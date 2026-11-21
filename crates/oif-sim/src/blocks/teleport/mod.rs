use crate::blocks::traits::BlockBehavior;
use crate::blocks::{BlockKind, MaterialProcessor};

pub struct TeleportBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: TeleportBlock = TeleportBlock;

mod meta;

impl BlockBehavior for TeleportBlock {
    fn material_processor(&self) -> Option<MaterialProcessor> {
        Some(MaterialProcessor::Teleport)
    }
}

register_block!(BLOCK, BlockKind::Teleport);
