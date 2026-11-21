use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::wire::{BLOCK, WireBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

mod render;

impl PlaceableBlock for WireBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.88, 0.62, 0.12).color()
    }
}

register_block!(BLOCK, BlockKind::Wire, editable: false, play: true);
