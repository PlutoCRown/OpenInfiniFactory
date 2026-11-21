use super::{Block, BlockKind};

/// 模拟侧方块注册项（仅 Meta + Behavior）
pub struct BlockRegistration {
    pub kind: BlockKind,
    pub block: &'static (dyn Block + Send + Sync),
}

inventory::collect!(BlockRegistration);

/// 各方块 mod.rs 底部一行注册
macro_rules! register_block {
    ($block:expr, $kind:expr $(,)?) => {
        inventory::submit! {
            $crate::blocks::register::BlockRegistration {
                kind: $kind,
                block: &$block,
            }
        }
    };
}
