use crate::blocks::traits::BlockBehavior;
use crate::blocks::BlockKind;

pub struct PlatformBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: PlatformBlock = PlatformBlock;

mod meta;

impl BlockBehavior for PlatformBlock {
    fn is_detector_target(&self) -> bool {
        true
    }
}

register_block!(BLOCK, BlockKind::Platform);
