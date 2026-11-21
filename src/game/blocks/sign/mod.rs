use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::sign::{BLOCK, SignBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

impl crate::game::blocks::traits::BlockRender for SignBlock {}
mod ui;
pub(crate) mod visual;

impl PlaceableBlock for SignBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.72, 0.58, 0.32).color()
    }
}

register_block!(BLOCK, BlockKind::Sign, editable: true);
