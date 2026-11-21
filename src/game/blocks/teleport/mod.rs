use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::teleport::{BLOCK, TeleportBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

mod prompt;
impl crate::game::blocks::traits::BlockRender for TeleportBlock {}
mod ui;
pub mod visual;

impl PlaceableBlock for TeleportBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.42, 0.12, 0.72).color()
    }
}

register_block!(BLOCK, BlockKind::Teleport, editable: true);
