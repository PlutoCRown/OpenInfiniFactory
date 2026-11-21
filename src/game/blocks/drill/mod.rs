use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::drill::{BLOCK, DrillBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

impl crate::game::blocks::traits::BlockRender for DrillBlock {}

impl PlaceableBlock for DrillBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.24, 0.26, 0.30).color()
    }
}

register_block!(BLOCK, BlockKind::Drill, editable: false, play: true);
