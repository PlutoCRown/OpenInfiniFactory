pub use oif_sim::blocks::weld_point::{BLOCK, WeldPointBlock};

use crate::game::blocks::BlockKind;

mod render;

register_block!(BLOCK, BlockKind::WeldPoint, editable: false);
