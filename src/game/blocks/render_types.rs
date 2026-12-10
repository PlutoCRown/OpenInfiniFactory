//! 方块表现侧类型（模拟核心不依赖）

use bevy::prelude::IVec3;

/// 渲染侧连接器提示
#[derive(Clone, Copy, Default)]
pub struct RenderBehavior {
    pub weld_connector: Option<WeldConnectorBehavior>,
    pub wire_connector: Option<WireConnectorBehavior>,
}

/// 焊接连接器渲染
#[derive(Clone, Copy)]
pub enum WeldConnectorBehavior {
    AllSides,
    Offset(IVec3),
}

/// 导线连接器渲染
#[derive(Clone, Copy)]
pub enum WireConnectorBehavior {
    Wire,
    /// 除该面外可接
    Device {
        blocked_offset: IVec3,
    },
    /// 仅该面可接
    AllowOnly {
        offset: IVec3,
    },
}

/// 告示牌零件网格
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum SignMesh {
    Board,
    Pole,
}
