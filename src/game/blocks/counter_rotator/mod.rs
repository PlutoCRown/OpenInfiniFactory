use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::counter_rotator::{BLOCK, CounterRotatorBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

mod render;

impl PlaceableBlock for CounterRotatorBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.54, 0.22, 0.68).color()
    }
}

register_block!(BLOCK, BlockKind::CounterRotator, editable: false, play: true);
