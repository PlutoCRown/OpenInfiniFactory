use crate::blocks::traits::BlockBehavior;
use crate::blocks::BlockKind;

pub struct GoalBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: GoalBlock = GoalBlock;

mod meta;

impl BlockBehavior for GoalBlock {
    fn accepts_material(&self) -> bool {
        true
    }

    fn shows_material_preview(&self) -> bool {
        true
    }
}

register_block!(BLOCK, BlockKind::Goal);
