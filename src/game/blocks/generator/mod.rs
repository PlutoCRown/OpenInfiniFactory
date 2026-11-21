pub use oif_sim::blocks::generator::{BLOCK, GeneratorBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::ColorSpecExt;
use crate::game::blocks::rgba;
use crate::game::blocks::traits::{BlockRender, PlaceableBlock};
use bevy::prelude::Color;

mod ui;

impl PlaceableBlock for GeneratorBlock {
    fn item_slot_color(&self) -> Color {
        rgba(0.32, 0.48, 0.82, 0.46).color()
    }
}

impl BlockRender for GeneratorBlock {}

register_block!(BLOCK, BlockKind::Generator, editable: true);
