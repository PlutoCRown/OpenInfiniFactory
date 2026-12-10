//! 表现层直接扩展模拟方块类型，面板与物品栏共用一份声明。

pub(crate) mod converter;
pub mod generator;
pub mod goal;
mod registry;
pub mod render_types;
pub mod sign;
pub mod teleport;

/// 根据槽位颜色与可编辑标记注册游戏端方块，连接器直接沿用模拟规则。
macro_rules! define_render_blocks {
    ($($kind:ident, $color:expr, $editable:tt;)+) => {
        /// 内置物品栏颜色和编辑面板，虚拟方块没有槽位。
        fn presentation(kind: BlockKind) -> Option<(ColorSpec, Option<UiPanelId>)> {
            match kind {
                $(BlockKind::$kind => Some(($color, define_render_blocks!(@panel $kind $editable))),)+
                _ => None,
            }
        }
    };
    (@panel $kind:ident true) => { Some(UiPanelId::$kind) };
    (@panel $kind:ident false) => { None };
}

define_render_blocks! {
    Platform, rgb(0.28, 0.38, 0.48), false;
    Welder, rgb(0.08, 0.26, 0.58), false;
    DownWelder, rgb(0.08, 0.26, 0.58), false;
    Conveyor, rgb(0.70, 0.34, 0.08), false;
    ReverseConveyor, rgb(0.70, 0.34, 0.08), false;
    Detector, rgb(0.12, 0.34, 0.62), false;
    DownDetector, rgb(0.14, 0.40, 0.68), false;
    Wire, rgb(0.88, 0.62, 0.12), false;
    Pusher, rgb(0.42, 0.44, 0.42), false;
    Lifter, rgb(0.18, 0.48, 0.62), false;
    Rotator, rgb(0.42, 0.26, 0.64), false;
    CounterRotator, rgb(0.54, 0.22, 0.68), false;
    Blocker, rgb(0.42, 0.44, 0.42), false;
    Drill, rgb(0.24, 0.26, 0.30), false;
    Laser, rgb(0.72, 0.12, 0.26), false;
    Mirror, rgb(1.0, 1.0, 1.0), false;
    VerticalMirror, rgb(1.0, 1.0, 1.0), false;
    Splitter, rgb(1.0, 1.0, 1.0), false;
    SuctionCup, rgb(0.82, 0.84, 0.82), false;
    Sign, rgb(0.72, 0.58, 0.32), true;
    Roller, rgb(0.10, 0.44, 0.60), true;
    Stamper, rgb(0.64, 0.14, 0.42), true;
    Generator, rgba(0.32, 0.48, 0.82, 0.46), true;
    Goal, rgba(0.24, 0.56, 0.30, 0.46), true;
    Converter, rgb(0.36, 0.24, 0.62), true;
    Teleport, rgb(0.42, 0.12, 0.72), true;
}

mod model_spawn;

use bevy::prelude::*;

pub use self::model_spawn::{spawn_factory_wire_arm, spawn_factory_wire_core, spawn_model_parts};
pub use self::registry::{PLAY_BLOCKS, all_blocks, assert_registry_consistent, edit_blocks};
pub use self::render_types::{
    RenderBehavior, SignMesh, WeldConnectorBehavior, WireConnectorBehavior,
};
use crate::game::state::UiPanelId;
pub use oif_sim::blocks::{
    AcceptorId, BLOCK_SIZE, BlockClass, BlockData, BlockDefinition, BlockId, BlockKind, BlockLayer,
    BlockShape, ColorSpec, DEFAULT_GENERATOR_PERIOD, FALLBACK_MATERIAL_STRING_ID,
    FALLBACK_SCENE_STRING_ID, FALLBACK_STAMP_SEED_COLORS, Facing, FactoryBlock,
    LaserOpticsBehavior, MarkerBehavior, MaterialBlock, MaterialBlockCatalog, MaterialBlockDef,
    MaterialBlockId, MaterialDestroyer, MaterialLabeler, MaterialProcessor, MaterialSource,
    MovementRule, PaintMaterialCatalog, PaintMaterialDef, PaintMaterialId, PersistentLayer,
    PoweredSideEffect, SceneBlockCatalog, SceneBlockDef, SceneBlockId, SignalBehavior,
    StampMaterialCatalog, StampMaterialDef, StampMaterialId, SystemBlock, VirtualBlock,
    WeldBehavior, WireFacePolicy, ensure_fallback_material_catalog, ensure_fallback_paint_catalog,
    ensure_fallback_scene_catalog, ensure_fallback_stamp_catalog, fallback_material_id,
    fallback_scene_id, install_material_catalog, install_paint_catalog, install_scene_catalog,
    install_stamp_catalog, leak_str, material_catalog, material_def, paint_catalog, paint_def,
    paint_id_by_string, resolve_material_id, resolve_scene_id, rgb, rgba, save_stores_facing,
    scene_catalog, scene_def, stamp_catalog, stamp_def, stamp_id_by_string, stamp_seed_color,
};

/// ColorSpec → Bevy Color
pub trait ColorSpecExt {
    fn color(self) -> Color;
}

impl ColorSpecExt for ColorSpec {
    fn color(self) -> Color {
        Color::srgba(self.r, self.g, self.b, self.a)
    }
}

/// 表现层扩展：在 `oif_sim::BlockKind` 上查询 Render / Ui / Placeable
pub trait BlockPresent: Sized {
    fn material(self) -> Color;
    fn item_slot_color(self) -> Color;
    fn is_editable(self) -> bool;
    fn ui_panel(self) -> Option<UiPanelId>;
    fn render_behavior(self, facing: Facing) -> RenderBehavior;
    fn block_texture(self) -> Option<Image>;
}

impl BlockPresent for BlockKind {
    fn material(self) -> Color {
        self.definition().color().color()
    }

    /// 资源包方块直接使用元数据颜色。
    fn item_slot_color(self) -> Color {
        presentation(self).map_or_else(|| self.material(), |(color, _)| color.color())
    }

    /// 场景块和带属性面板的内置方块可供编辑。
    fn is_editable(self) -> bool {
        self.is_scene() || self.ui_panel().is_some()
    }

    /// 查询方块的配置面板。
    fn ui_panel(self) -> Option<UiPanelId> {
        presentation(self)?.1
    }

    /// 以模拟的接线面和焊点偏移生成连接器，避免维护第二套朝向表。
    fn render_behavior(self, facing: Facing) -> RenderBehavior {
        use WireConnectorBehavior as Wire;
        let kind = self;
        let wire_connector = match kind.signal_behavior(facing) {
            Some(SignalBehavior::Wire) => Some(Wire::Wire),
            Some(SignalBehavior::Detector { detection_pos }) => Some(Wire::Device {
                blocked_offset: detection_pos,
            }),
            Some(SignalBehavior::PoweredDevice { wire_face }) => Some(match wire_face {
                WireFacePolicy::BlockOne(blocked_offset) => Wire::Device { blocked_offset },
                WireFacePolicy::AllowOnly(offset) => Wire::AllowOnly { offset },
            }),
            None => None,
        };
        let weld_connector = match kind.marker_behavior(facing) {
            Some(MarkerBehavior::WeldPoint { offset, .. }) => {
                Some(WeldConnectorBehavior::Offset(offset))
            }
            _ if kind == BlockKind::WeldPoint => Some(WeldConnectorBehavior::AllSides),
            _ => None,
        };
        RenderBehavior {
            wire_connector,
            weld_connector,
        }
    }

    /// 平台预生成程序化纹理，其余方块由模型提供。
    fn block_texture(self) -> Option<Image> {
        use crate::game::world::procedural_textures::{from_fn, platform_pixel};
        (self == BlockKind::Platform).then(|| from_fn(platform_pixel))
    }
}
