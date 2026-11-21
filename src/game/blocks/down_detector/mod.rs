use crate::game::blocks::ColorSpecExt;
pub use oif_sim::blocks::down_detector::{BLOCK, DownDetectorBlock};

use crate::game::blocks::BlockKind;
use crate::game::blocks::rgb;
use crate::game::blocks::traits::PlaceableBlock;
use bevy::prelude::Color;

mod render;

impl PlaceableBlock for DownDetectorBlock {
    fn item_slot_color(&self) -> Color {
        rgb(0.14, 0.40, 0.68).color()
    }
}

register_block!(BLOCK, BlockKind::DownDetector, editable: false, play: true);
