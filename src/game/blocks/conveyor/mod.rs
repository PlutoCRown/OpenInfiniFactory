use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::conveyor::{BLOCK, ConveyorBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

impl crate::game::blocks::traits::BlockRender for ConveyorBlock {}

impl PlaceableBlock for ConveyorBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.70, 0.34, 0.08).color()
    }
}

register_block!(BLOCK, BlockKind::Conveyor, editable: false, play: true);
