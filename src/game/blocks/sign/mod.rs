use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::sign::SignBlock;

use crate::game::blocks::BlockKind;
use crate::game::blocks::adapter::BlockImpl;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

pub static BLOCK: BlockImpl<SignBlock> = BlockImpl(SignBlock);

mod render;
mod ui;
pub(crate) mod visual;

impl PlaceableBlock for SignBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.72, 0.58, 0.32).color()
    }
}

register_block!(BLOCK, BlockKind::Sign, editable: true, play: true);
