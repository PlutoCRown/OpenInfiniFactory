pub use oif_sim::blocks::pusher_head::{BLOCK, PusherHeadBlock};

use crate::game::blocks::BlockKind;

impl crate::game::blocks::traits::BlockRender for PusherHeadBlock {}

register_block!(BLOCK, BlockKind::PusherHead, editable: false);
