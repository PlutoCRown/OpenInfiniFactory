use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::roller::{BLOCK, RollerBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

impl crate::game::blocks::traits::BlockRender for RollerBlock {}
mod ui;

impl PlaceableBlock for RollerBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.10, 0.44, 0.60).color()
    }
}

register_block!(BLOCK, BlockKind::Roller, editable: true);
