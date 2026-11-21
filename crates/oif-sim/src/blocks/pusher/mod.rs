use crate::blocks::BlockKind;

pub struct PusherBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: PusherBlock = PusherBlock;

mod meta;
mod behavior;

register_block!(BLOCK, BlockKind::Pusher);
