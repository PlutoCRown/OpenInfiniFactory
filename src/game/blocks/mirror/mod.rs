use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::mirror::{BLOCK, MirrorBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

impl crate::game::blocks::traits::BlockRender for MirrorBlock {}

impl PlaceableBlock for MirrorBlock {
    fn item_slot_color(&self) -> Color {
        rgb(1.0, 1.0, 1.0).color()
    }
}

register_block!(BLOCK, BlockKind::Mirror, editable: false, play: true);
