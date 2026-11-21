pub use oif_sim::blocks::drill_head::{BLOCK, DrillHeadBlock};

use crate::game::blocks::BlockKind;

impl crate::game::blocks::traits::BlockRender for DrillHeadBlock {}

register_block!(BLOCK, BlockKind::DrillHead, editable: false);
