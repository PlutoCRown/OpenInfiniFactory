#[macro_use]
mod catalog_store;
mod behavior;
mod registry;

pub use registry::*;

use glam::IVec3;
use serde::{Deserialize, Serialize};

pub use crate::world::direction::Facing;
use crate::world::grid::BlockSettings;
pub use catalog_store::leak_str;

/// 材料资源目录及缺失时的占位块。
mod material_catalog {
    use super::{ColorSpec, rgb};
    define_global_catalog!(
        material,
        MaterialBlock,
        "material block",
        fallback {
            connectable: [bool; 6] = [true; 6],
            directional: bool = false,
            fragile: bool = false,
            color: ColorSpec = rgb(1.0, 0.0, 1.0),
        }
    );
}

/// 漆面资源目录。
mod paint_catalog {
    define_global_catalog!(paint, PaintMaterial, "paint material", strict | _color | {});
}

/// 场景方块资源目录及缺失时的占位块。
mod scene_catalog {
    use super::{ColorSpec, rgb};
    define_global_catalog!(
        scene,
        SceneBlock,
        "scene block",
        fallback {
            connectable: [bool; 6] = [true; 6],
            directional: bool = false,
            collision: bool = true,
            color: ColorSpec = rgb(1.0, 0.0, 1.0),
        }
    );
}

/// 印花材料目录与四色占位资源。
mod stamp_catalog {
    use super::{ColorSpec, rgb};
    define_global_catalog!(stamp, StampMaterial, "stamp material", strict |color| {
        fragile: bool = false,
        color: ColorSpec = color,
    });

    /// 兜底印花四色种子表（红绿蓝黄）
    pub const FALLBACK_STAMP_SEED_COLORS: [(&str, ColorSpec); 4] = [
        ("red", rgb(242.0 / 255.0, 31.0 / 255.0, 26.0 / 255.0)),
        ("green", rgb(51.0 / 255.0, 209.0 / 255.0, 71.0 / 255.0)),
        ("blue", rgb(46.0 / 255.0, 107.0 / 255.0, 242.0 / 255.0)),
        ("yellow", rgb(255.0 / 255.0, 214.0 / 255.0, 46.0 / 255.0)),
    ];

    /// 按 string id 查种子色；未知则灰
    pub fn stamp_seed_color(string_id: &str) -> ColorSpec {
        FALLBACK_STAMP_SEED_COLORS
            .iter()
            .find(|(id, _)| *id == string_id)
            .map(|(_, c)| *c)
            .unwrap_or(rgb(0.7, 0.7, 0.7))
    }
}

pub use material_catalog::*;
pub use paint_catalog::*;
pub use scene_catalog::*;
pub use stamp_catalog::*;

pub const BLOCK_SIZE: f32 = 1.0;
pub const DEFAULT_GENERATOR_PERIOD: u64 = 3;

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum PersistentLayer {
    Puzzle,
    SolutionFactory,
}

#[derive(Clone, Copy)]
pub struct BlockDefinition {
    pub kind: BlockKind,
    pub name_key: &'static str,
    pub short_name_key: &'static str,
    pub description_key: &'static str,
    color: ColorSpec,
    class: BlockClass,
    shape: BlockShape,
    collision: bool,
    transparent: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockClass {
    Scene,
    Factory,
    Material,
    System,
    Virtual,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum BlockLayer {
    Scene(SceneBlockId),
    Material(MaterialBlock),
    Factory(FactoryBlock),
    System(SystemBlock),
    Virtual(VirtualBlock),
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum MaterialBlock {
    Material(MaterialBlockId),
    Stamp(StampMaterialId),
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum BlockShape {
    Cube,
    Node,
}

#[derive(Clone, Copy)]
pub enum MarkerBehavior {
    WeldPoint { offset: IVec3, facing: Facing },
    DrillHead { offset: IVec3, facing: Facing },
}

#[derive(Clone, Copy)]
pub enum MaterialSource {
    Generator,
}

/// 材料移动规则：传送带 / 升降 / 旋转 / 通电伸缩
#[derive(Clone, Copy)]
pub enum MovementRule {
    Translate {
        source: IVec3,
        offset: IVec3,
    },
    Lift {
        range: i32,
    },
    Rotate {
        clockwise: bool,
    },
    /// 通电伸缩：`extend_when_powered` 为真则通电伸出，为假则通电收回
    PoweredTranslate {
        source: IVec3,
        offset: IVec3,
        extend_when_powered: bool,
    },
}

/// 材料销毁方式：钻头 / 邻接钻头 / 激光
#[derive(Clone, Copy)]
pub enum MaterialDestroyer {
    Drill { target: IVec3 },
    AdjacentDrillHead,
    Laser { direction: IVec3, range: i32 },
}

/// 材料打标方式：印花 / 滚筒
#[derive(Clone, Copy)]
pub enum MaterialLabeler {
    Stamper { target: IVec3 },
    Roller { target: IVec3 },
}

/// 材料处理器：转换器 / 传送块
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialProcessor {
    Converter,
    Teleport,
}

impl MaterialProcessor {
    /// 是否为传送块
    pub fn is_teleport(self) -> bool {
        matches!(self, Self::Teleport)
    }
}

/// 激光光学行为：平面镜 / 垂直镜 / 分光镜
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaserOpticsBehavior {
    Mirror,
    VerticalMirror,
    Splitter,
}

/// 焊接行为：焊点节点
#[derive(Clone, Copy)]
pub enum WeldBehavior {
    Node,
}

/// 用电器/传感器与导线的邻面接线策略
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WireFacePolicy {
    /// 除该面外均可接（活塞等：禁工作面前方）
    BlockOne(IVec3),
    /// 仅该面可接（旋转器：仅底部）
    AllowOnly(IVec3),
}

impl WireFacePolicy {
    pub fn allows(self, offset: IVec3) -> bool {
        match self {
            Self::BlockOne(blocked) => offset != blocked,
            Self::AllowOnly(only) => offset == only,
        }
    }
}

/// 信号行为：导线 / 传感器 / 用电器
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignalBehavior {
    Wire,
    Detector { detection_pos: IVec3 },
    PoweredDevice { wire_face: WireFacePolicy },
}

/// 通电用电器的额外副作用（与运动/激光等阶段效果正交）
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PoweredSideEffect {
    /// 面前工厂/材料结构临时粘连到本结构
    SuctionLink,
}

/// 方块目录用 RGBA 颜色规格（表现层再转 Bevy Color）
#[derive(Clone, Copy, Debug)]
pub struct ColorSpec {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(r: f32, g: f32, b: f32) -> ColorSpec {
    ColorSpec { r, g, b, a: 1.0 }
}

pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> ColorSpec {
    ColorSpec { r, g, b, a }
}

impl BlockDefinition {
    /// 统一创建不同分层的方块定义，持久化规则由所属层决定。
    pub const fn new(
        kind: BlockKind,
        name_key: &'static str,
        short_name_key: &'static str,
        description_key: &'static str,
        color: ColorSpec,
        class: BlockClass,
    ) -> Self {
        Self {
            kind,
            name_key,
            short_name_key,
            description_key,
            color,
            class,
            shape: BlockShape::Cube,
            collision: true,
            transparent: false,
        }
    }

    pub const fn node(mut self) -> Self {
        self.shape = BlockShape::Node;
        self
    }

    pub const fn no_collision(mut self) -> Self {
        self.collision = false;
        self
    }

    pub const fn with_collision(mut self, collision: bool) -> Self {
        self.collision = collision;
        self
    }

    pub const fn transparent(mut self) -> Self {
        self.transparent = true;
        self
    }

    pub fn color(self) -> ColorSpec {
        self.color
    }

    pub fn class(self) -> BlockClass {
        self.class
    }

    pub fn shape(self) -> BlockShape {
        self.shape
    }

    pub fn is_transparent(self) -> bool {
        self.transparent
    }
}

impl BlockLayer {
    pub fn class(self) -> BlockClass {
        match self {
            Self::Scene(_) => BlockClass::Scene,
            Self::Material(_) => BlockClass::Material,
            Self::Factory(_) => BlockClass::Factory,
            Self::System(_) => BlockClass::System,
            Self::Virtual(_) => BlockClass::Virtual,
        }
    }
}

/// 方块实例 ID：放置/加载时分配，移动时保持不变，供动画与场景实体追踪
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
pub struct BlockId(pub u64);

impl BlockId {
    pub const NONE: Self = Self(0);

    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
}

/// 验收结构 ID：Goal 放置相连时分配，供生成器连接模式绑定
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
pub struct AcceptorId(pub u64);

impl AcceptorId {
    pub const NONE: Self = Self(0);

    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BlockData {
    pub kind: BlockKind,
    pub facing: Facing,
    #[serde(default)]
    pub id: BlockId,
}

impl BlockData {
    pub const fn new(kind: BlockKind, facing: Facing) -> Self {
        Self {
            kind,
            facing,
            id: BlockId::NONE,
        }
    }
}

impl BlockKind {
    /// 按资源包字符串 id 解析场景方块（未知 → 兜底）
    pub fn scene(string_id: &str) -> Self {
        Self::Scene(resolve_scene_id(string_id))
    }

    /// 按资源包字符串 id 解析材料方块（未知 → 兜底）
    pub fn material(string_id: &str) -> Self {
        Self::Material(resolve_material_id(string_id))
    }

    /// 按资源包字符串 id 解析印花材料
    pub fn stamp(string_id: &str) -> Self {
        let id = stamp_id_by_string(string_id)
            .unwrap_or_else(|| panic!("unknown stamp material id `{string_id}`"));
        Self::Stamp(id)
    }

    /// 内置块直接查询静态表，资源块共用目录中的本地化键和颜色。
    pub fn definition(self) -> BlockDefinition {
        macro_rules! from_pack {
            ($def:expr, $class:ident) => {{
                let def = $def;
                BlockDefinition::new(
                    self,
                    def.name_key,
                    def.short_name_key,
                    def.description_key,
                    def.color,
                    BlockClass::$class,
                )
            }};
        }
        match self {
            Self::Scene(id) => {
                let scene = scene_def(id);
                from_pack!(&scene, Scene).with_collision(scene.collision)
            }
            Self::Material(id) => from_pack!(material_def(id), Material),
            Self::Stamp(id) => from_pack!(stamp_def(id), Material),
            other => other.builtin_definition(),
        }
    }

    pub fn name_key(self) -> &'static str {
        self.definition().name_key
    }

    pub fn short_name_key(self) -> &'static str {
        self.definition().short_name_key
    }

    pub fn description_key(self) -> &'static str {
        self.definition().description_key
    }

    pub fn shape(self) -> BlockShape {
        self.definition().shape()
    }

    pub fn is_transparent(self) -> bool {
        self.definition().is_transparent()
    }

    pub fn is_directional(self) -> bool {
        match self {
            BlockKind::Scene(id) => scene_def(id).directional,
            BlockKind::Material(id) => material_def(id).directional,
            BlockKind::Stamp(_) => false,
            Self::Platform
            | Self::Wire
            | Self::DownWelder
            | Self::DownDetector
            | Self::Generator
            | Self::Goal
            | Self::Teleport
            | Self::WeldPoint
            | Self::DrillHead
            | Self::PusherHead => false,
            _ => true,
        }
    }

    /// 材料和印花分别从所属目录读取运动碰撞时的易碎标志。
    pub fn is_fragile(self) -> bool {
        match self {
            Self::Material(id) => material_def(id).fragile,
            Self::Stamp(id) => stamp_def(id).fragile,
            _ => false,
        }
    }

    /// 仅 `BlockKind::Material` 返回 catalog id
    pub fn material_id(self) -> Option<MaterialBlockId> {
        match self {
            BlockKind::Material(id) => Some(id),
            _ => None,
        }
    }

    /// 材料世界法线面是否 Connectable
    pub fn material_face_connectable(self, facing: Facing, world_normal: IVec3) -> bool {
        self.material_id()
            .is_some_and(|id| facing.connects(material_def(id).connectable, world_normal))
    }

    /// 工厂可贴面：非 `non_connection_face`；场景读 catalog.connectable
    pub fn face_attachable(self, facing: Facing, world_normal: IVec3) -> bool {
        if let BlockKind::Scene(id) = self {
            return facing.connects(scene_def(id).connectable, world_normal);
        }
        if self.is_factory() {
            return self.non_connection_face(facing) != Some(world_normal);
        }
        false
    }

    pub fn has_collision(self) -> bool {
        self.definition().collision
    }

    pub fn blocks_laser(self) -> bool {
        self.has_collision() && !self.is_material()
    }

    pub fn is_factory(self) -> bool {
        matches!(self.layer(), BlockLayer::Factory(_))
    }

    /// 方块传感器可检测：全部材料，或 Behavior 声明的目标（如 Platform）
    pub fn is_detector_target(self) -> bool {
        self.is_material() || self == Self::Platform
    }

    pub fn is_scene(self) -> bool {
        matches!(self.layer(), BlockLayer::Scene(_))
    }

    pub fn is_material(self) -> bool {
        matches!(self.layer(), BlockLayer::Material(_))
    }

    pub fn is_generated_marker(self) -> bool {
        // PusherHead 是运行时伸缩占位，不随 clear_generated_markers 清掉
        matches!(
            self.layer(),
            BlockLayer::Virtual(VirtualBlock::WeldPoint | VirtualBlock::DrillHead)
        )
    }

    pub fn is_system_block(self) -> bool {
        matches!(self.layer(), BlockLayer::System(_))
    }

    /// 写入 system_blocks：系统方块，或无碰撞虚拟 marker（可与材料同格）
    pub fn is_system_layer(self) -> bool {
        self.is_system_block() || (self.is_generated_marker() && !self.has_collision())
    }
}
