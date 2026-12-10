use glam::IVec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub fn rotate(self) -> Self {
        match self {
            Facing::North => Facing::East,
            Facing::East => Facing::South,
            Facing::South => Facing::West,
            Facing::West => Facing::North,
        }
    }

    pub fn rotate_counter(self) -> Self {
        match self {
            Facing::North => Facing::West,
            Facing::West => Facing::South,
            Facing::South => Facing::East,
            Facing::East => Facing::North,
        }
    }

    pub fn yaw(self) -> f32 {
        match self {
            Facing::North => 0.0,
            Facing::East => -std::f32::consts::FRAC_PI_2,
            Facing::South => std::f32::consts::PI,
            Facing::West => std::f32::consts::FRAC_PI_2,
        }
    }

    pub fn forward_ivec3(self) -> IVec3 {
        match self {
            Facing::North => IVec3::new(0, 0, -1),
            Facing::East => IVec3::new(1, 0, 0),
            Facing::South => IVec3::new(0, 0, 1),
            Facing::West => IVec3::new(-1, 0, 0),
        }
    }

    /// 将世界法线还原为资源包的局部面，非单位轴不允许连接。
    pub(crate) fn connects(self, faces: [bool; 6], normal: IVec3) -> bool {
        let local = self.inverse_rotate_offset(normal);
        FACE_NORMALS
            .iter()
            .position(|&n| n == local)
            .is_some_and(|i| faces[i])
    }

    pub fn inverse_rotate_offset(self, offset: IVec3) -> IVec3 {
        match self {
            Facing::North => offset,
            Facing::East => IVec3::new(offset.z, offset.y, -offset.x),
            Facing::South => IVec3::new(-offset.x, offset.y, -offset.z),
            Facing::West => IVec3::new(-offset.z, offset.y, offset.x),
        }
    }
}

/// 材料连接面、信号邻居与渲染连接器统一使用正负 X、Y、Z 的顺序。
pub const FACE_NORMALS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];
