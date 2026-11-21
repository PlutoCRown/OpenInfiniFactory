use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::converter::{BLOCK, ConverterBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

impl crate::game::blocks::traits::BlockRender for ConverterBlock {}
mod ui;

impl PlaceableBlock for ConverterBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.36, 0.24, 0.62).color()
    }
}

register_block!(BLOCK, BlockKind::Converter, editable: true);
