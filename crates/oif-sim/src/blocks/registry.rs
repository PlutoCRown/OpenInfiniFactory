//! 内置方块目录与静态分派。序列化顺序独立于分层及物品栏顺序。

use super::*;

/// 由各层的声明生成内置目录、分层枚举和静态元数据。
macro_rules! define_blocks {
    (order: [$($ordered:ident),+ $(,)?];
     $($layer:ident $enum:ident {
        $($kind:ident: $color:expr $(, $flag:ident)*;)+
     })+) => {
        /// 存档和模拟共用的方块类型，保留旧枚举顺序。
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
        pub enum BlockKind {
            Scene(SceneBlockId), $($ordered,)+ Material(MaterialBlockId), Stamp(StampMaterialId),
            WeldPoint, DrillHead, PusherHead,
        }

        $(
            /// 同层内置方块的类型。
            #[derive(Clone, Copy, Eq, PartialEq)]
            pub enum $enum { $($kind,)+ }

        )+

        /// 表现层与模拟共用的内置方块清单。
        pub const BUILTIN_BLOCKS: &[BlockKind] = &[$($(BlockKind::$kind,)+)+];

        impl BlockKind {
            /// 查询模拟层，资源方块保留目录句柄。
            pub fn layer(self) -> BlockLayer {
                match self {
                    Self::Scene(id) => BlockLayer::Scene(id),
                    Self::Material(id) => BlockLayer::Material(MaterialBlock::Material(id)),
                    Self::Stamp(id) => BlockLayer::Material(MaterialBlock::Stamp(id)),
                    $($(Self::$kind => BlockLayer::$layer($enum::$kind),)+)+
                }
            }

            /// 由方块名派生本地化键并应用形状及碰撞修饰。
            pub(super) fn builtin_definition(self) -> BlockDefinition {
                paste::paste! {
                    match self {
                        $($(Self::$kind => BlockDefinition::new(
                            self, concat!("block.", stringify!([<$kind:snake>])),
                            concat!("short.", stringify!([<$kind:snake>])),
                            concat!("desc.", stringify!([<$kind:snake>])), $color, BlockClass::$layer,
                        )$(.$flag())*,)+)+
                        _ => unreachable!("catalog blocks use their pack definition"),
                    }
                }
            }
        }

        /// 验证每种内置方块的元数据与所属层一致。
        pub fn assert_registry_consistent() {
            for &kind in BUILTIN_BLOCKS {
                let def = kind.definition();
                debug_assert_eq!(def.kind, kind);
                debug_assert_eq!(def.class(), kind.layer().class());
            }
        }
    };
}

define_blocks! {
    order: [
        Platform, Generator, Welder, DownWelder, Conveyor, ReverseConveyor,
        Detector, DownDetector, Wire, Pusher, Lifter, Rotator,
        CounterRotator, Blocker, Drill, Laser, Mirror, VerticalMirror,
        Splitter, SuctionCup, Sign, Stamper, Roller, Converter,
        Teleport, Goal,
    ];
    Factory FactoryBlock {
        Platform: rgb(0.36, 0.47, 0.58);
        Welder: rgb(0.14, 0.38, 0.74);
        DownWelder: rgb(0.14, 0.38, 0.74);
        Conveyor: rgb(0.86, 0.46, 0.14);
        ReverseConveyor: rgb(0.86, 0.46, 0.14);
        Detector: rgb(0.15, 0.45, 0.72);
        DownDetector: rgb(0.18, 0.52, 0.78);
        Wire: rgb(0.95, 0.72, 0.18), node;
        Pusher: rgb(0.54, 0.56, 0.54);
        Lifter: rgb(0.25, 0.58, 0.72);
        Rotator: rgb(0.48, 0.32, 0.72);
        CounterRotator: rgb(0.62, 0.28, 0.78);
        Blocker: rgb(0.54, 0.56, 0.54);
        Drill: rgb(0.32, 0.36, 0.40);
        Laser: rgb(0.85, 0.20, 0.34);
        Mirror: rgb(0.45, 0.88, 1.0), transparent;
        VerticalMirror: rgb(0.45, 0.88, 1.0), transparent;
        Splitter: rgb(0.45, 0.88, 1.0), transparent;
        SuctionCup: rgb(0.82, 0.84, 0.82);
        Sign: rgb(0.72, 0.58, 0.32), no_collision;
        Roller: rgb(0.18, 0.62, 0.78);
        Stamper: rgb(0.82, 0.26, 0.58);
    }
    System SystemBlock {
        Generator: rgba(0.42, 0.62, 1.0, 0.30), no_collision, transparent;
        Goal: rgba(0.35, 0.72, 0.42, 0.30), no_collision, transparent;
        Converter: rgb(0.50, 0.36, 0.78), no_collision;
        Teleport: rgb(0.55, 0.18, 0.92), no_collision;
    }
    Virtual VirtualBlock {
        WeldPoint: rgba(1.0, 0.28, 0.18, 0.45), node, transparent, no_collision;
        DrillHead: rgb(0.12, 0.14, 0.16), node, transparent, no_collision;
        PusherHead: rgb(0.45, 0.48, 0.52), node;
    }
}

/// 存档只为有朝向的方块写入朝向。
pub fn save_stores_facing(kind: BlockKind) -> bool {
    kind.is_directional()
}
