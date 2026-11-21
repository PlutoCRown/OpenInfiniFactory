use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::blocker::{BLOCK, BlockerBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

mod render;

impl PlaceableBlock for BlockerBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.42, 0.44, 0.42).color()
    }
}

register_block!(BLOCK, BlockKind::Blocker, editable: false, play: true);
