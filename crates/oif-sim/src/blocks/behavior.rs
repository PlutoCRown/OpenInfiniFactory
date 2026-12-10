//! 按方块类型分派的静态规则。

use super::*;
use crate::world::grid::TeleportSettings;

/// 以类型直接分派规则，热路径无需遍历动态注册表。
impl BlockKind {
    /// 验收器会接收材料。
    pub fn accepts_material(self) -> bool {
        self == Self::Goal
    }
    /// 生成器与验收器显示材料预览。
    pub fn shows_material_preview(self) -> bool {
        matches!(self, Self::Goal | Self::Generator)
    }
    /// 告示牌附着在工厂面上。
    pub fn attaches_to_factory_face(self) -> bool {
        self == Self::Sign
    }
    /// 切换传送带时保持搬运方向。
    pub fn alternate_flip_facing(self) -> bool {
        matches!(self, Self::Conveyor | Self::ReverseConveyor)
    }

    /// 返回成对切换的另一种方块。
    pub fn alternate(self) -> Option<Self> {
        use BlockKind::*;
        for (a, b) in [
            (Conveyor, ReverseConveyor),
            (Welder, DownWelder),
            (Detector, DownDetector),
            (Pusher, Blocker),
            (Rotator, CounterRotator),
            (Mirror, VerticalMirror),
            (Drill, Laser),
        ] {
            if self == a {
                return Some(b);
            }
            if self == b {
                return Some(a);
            }
        }
        None
    }

    /// 返回方块不能连接结构的工作面。
    pub fn non_connection_face(self, facing: Facing) -> Option<IVec3> {
        use BlockKind::*;
        Some(match self {
            Welder | Drill | Detector | SuctionCup => facing.forward_ivec3(),
            DownWelder | DownDetector | ReverseConveyor => IVec3::NEG_Y,
            Conveyor | Rotator | CounterRotator | Lifter => IVec3::Y,
            _ => return None,
        })
    }

    /// 计算静态焊点和钻头位置。
    pub fn marker_behavior(self, facing: Facing) -> Option<MarkerBehavior> {
        let offset = facing.forward_ivec3();
        Some(match self {
            Self::Welder => MarkerBehavior::WeldPoint { offset, facing },
            Self::DownWelder => MarkerBehavior::WeldPoint {
                offset: IVec3::NEG_Y,
                facing: Facing::North,
            },
            Self::Drill => MarkerBehavior::DrillHead { offset, facing },
            _ => return None,
        })
    }

    /// 生成器是材料来源。
    pub fn material_source(self, _facing: Facing) -> Option<MaterialSource> {
        (self == Self::Generator).then_some(MaterialSource::Generator)
    }

    /// 依据分层确定持久化位置。
    pub fn persistent_layer(self) -> Option<PersistentLayer> {
        match self.layer() {
            BlockLayer::Scene(_) | BlockLayer::System(_) => Some(PersistentLayer::Puzzle),
            BlockLayer::Factory(_) => Some(PersistentLayer::SolutionFactory),
            _ => None,
        }
    }

    /// 构建带面板方块的初始配置。
    pub fn default_settings(self, pos: IVec3) -> Option<BlockSettings> {
        Some(match self {
            Self::Generator => BlockSettings::Generator(Default::default()),
            Self::Goal => BlockSettings::Goal(Default::default()),
            Self::Converter => BlockSettings::Converter(Default::default()),
            Self::Teleport => BlockSettings::Teleport(TeleportSettings::unnamed(pos)),
            Self::Roller => BlockSettings::Roller(Default::default()),
            Self::Stamper => BlockSettings::Stamper(Default::default()),
            Self::Sign => BlockSettings::Sign(Default::default()),
            _ => return None,
        })
    }

    /// 计算运动方向、旋转方向及通电伸缩规则。
    pub fn movement_rule(self, facing: Facing) -> Option<MovementRule> {
        use BlockKind::*;
        let offset = facing.forward_ivec3();
        Some(match self {
            Conveyor => MovementRule::Translate {
                source: IVec3::Y,
                offset,
            },
            ReverseConveyor => MovementRule::Translate {
                source: IVec3::NEG_Y,
                offset: -offset,
            },
            Pusher | Blocker => MovementRule::PoweredTranslate {
                source: offset,
                offset,
                extend_when_powered: self == Pusher,
            },
            Rotator | CounterRotator => MovementRule::Rotate {
                clockwise: self == Rotator,
            },
            Lifter => MovementRule::Lift { range: 5 },
            _ => return None,
        })
    }

    /// 计算钻头和激光的作用范围。
    pub fn material_destroyer(self, facing: Facing) -> Option<MaterialDestroyer> {
        Some(match self {
            Self::Drill => MaterialDestroyer::Drill {
                target: facing.forward_ivec3(),
            },
            Self::DrillHead => MaterialDestroyer::AdjacentDrillHead,
            Self::Laser => MaterialDestroyer::Laser {
                direction: facing.forward_ivec3(),
                range: 30,
            },
            _ => return None,
        })
    }

    /// 计算印花和喷漆的目标。
    pub fn material_labeler(self, facing: Facing) -> Option<MaterialLabeler> {
        let target = facing.forward_ivec3();
        Some(match self {
            Self::Stamper => MaterialLabeler::Stamper { target },
            Self::Roller => MaterialLabeler::Roller { target },
            _ => return None,
        })
    }

    /// 返回材料处理器类型。
    pub fn material_processor(self) -> Option<MaterialProcessor> {
        match self {
            Self::Teleport => Some(MaterialProcessor::Teleport),
            Self::Converter => Some(MaterialProcessor::Converter),
            _ => None,
        }
    }

    /// 返回镜面反射或分光规则。
    pub fn laser_optics(self) -> Option<LaserOpticsBehavior> {
        match self {
            Self::Mirror => Some(LaserOpticsBehavior::Mirror),
            Self::VerticalMirror => Some(LaserOpticsBehavior::VerticalMirror),
            Self::Splitter => Some(LaserOpticsBehavior::Splitter),
            _ => None,
        }
    }

    /// 只有焊点参与焊接。
    pub fn weld_behavior(self) -> Option<WeldBehavior> {
        (self == Self::WeldPoint).then_some(WeldBehavior::Node)
    }

    /// 统一定义传感范围与设备接线面。
    pub fn signal_behavior(self, facing: Facing) -> Option<SignalBehavior> {
        use BlockKind::*;
        let wire_face = match self {
            Wire => return Some(SignalBehavior::Wire),
            Detector | DownDetector => {
                return Some(SignalBehavior::Detector {
                    detection_pos: self.non_connection_face(facing)?,
                });
            }
            Rotator | CounterRotator | Lifter => WireFacePolicy::AllowOnly(IVec3::NEG_Y),
            Blocker | Pusher | SuctionCup | Laser => {
                WireFacePolicy::BlockOne(facing.forward_ivec3())
            }
            _ => return None,
        };
        Some(SignalBehavior::PoweredDevice { wire_face })
    }

    /// 吸盘通电时建立临时粘连。
    pub fn powered_side_effect(self) -> Option<PoweredSideEffect> {
        (self == Self::SuctionCup).then_some(PoweredSideEffect::SuctionLink)
    }
}
