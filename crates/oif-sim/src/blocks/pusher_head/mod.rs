//! 活塞/拦截器伸出头：真实占格（有碰撞），视觉仍在本体模型动画上

use crate::blocks::BlockKind;

pub struct PusherHeadBlock;

/// 注册到模拟目录的方块实例。
pub static BLOCK: PusherHeadBlock = PusherHeadBlock;

mod behavior;
mod meta;

register_block!(BLOCK, BlockKind::PusherHead);
