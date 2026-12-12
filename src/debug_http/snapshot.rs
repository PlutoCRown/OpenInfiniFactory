use super::protocol::{BlockQuery, BlocksQuery};
use bevy::prelude::*;
use oif_sim::simulation::structure_state::{Structure, StructureId, StructureState};
use serde::Serialize;
use serde_json::{Value, json};

use crate::game::blocks::BlockKind;
use crate::game::simulation::stats::SimulationStepStats;
use crate::game::state::{
    BuilderMode, PlacementState, SimulationState, SolutionState, WorldEntryMode,
};
use crate::game::systems::perf::{PerfScope, PerfStats};
use crate::game::world::direction::Facing;
use crate::game::world::grid::{TargetHit, WorldBlocks};
use crate::shared::save::{SaveKind, SaveState};
use oif_sim::SimulationControl;
use oif_sim::blocks::BlockData;
use oif_sim::world::grid::{BlockSettings, ConverterMode, GeneratorMode, SignDisplay};
use std::cell::OnceCell;

/// 坐标在调试协议里始终使用对象，避免引擎向量被序列化为数组。
#[derive(Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Position<T> {
    x: T,
    y: T,
    z: T,
}

/// 从向量分量生成协议坐标。
pub(super) fn position<T>([x, y, z]: [T; 3]) -> Position<T> {
    Position { x, y, z }
}

/// 网格坐标使用整数。
fn cell(p: IVec3) -> Position<i32> {
    position(p.to_array())
}

/// 将批量网格坐标直接转换为协议列表。
pub(super) fn cells<'a>(items: impl IntoIterator<Item = &'a IVec3>) -> Vec<Position<i32>> {
    items.into_iter().copied().map(cell).collect()
}

/// 查询重叠层时优先返回实体方块。
fn block_at(world: &WorldBlocks, pos: IVec3) -> Option<&BlockData> {
    world
        .blocks()
        .get(&pos)
        .or_else(|| world.system_blocks().get(&pos))
}

/// 序列化已校验的调试视图。
fn view(data: impl Serialize) -> Value {
    serde_json::to_value(data).expect("debug views contain JSON-compatible fields")
}

/// 结构摘要在单块和结构详情中按同样格式返回。
#[derive(Serialize)]
struct Summary {
    id: u64,
    kind: String,
    anchored: bool,
    size: usize,
}

/// 从实时结构提取只读摘要。
fn summary(s: &Structure) -> Summary {
    Summary {
        id: s.id.0,
        kind: format!("{:?}", s.kind),
        anchored: s.is_anchored(),
        size: s.positions.len(),
    }
}

/// 坐标和重叠方块共用的身份信息。
#[derive(Serialize)]
struct BlockInfo {
    kind: Option<String>,
    id: Option<u64>,
    facing: Option<Facing>,
}

/// 被推杆头占据的虚拟坐标可能没有真实方块，仍保留空字段。
fn info(block: Option<&BlockData>) -> BlockInfo {
    BlockInfo {
        kind: block.map(|b| format!("{:?}", b.kind)),
        id: block.map(|b| b.id.0),
        facing: block.map(|b| b.facing),
    }
}

/// 按指定层读取单个方块。
pub fn block_json(world: &WorldBlocks, pos: IVec3) -> Value {
    block_json_with_structure(world, None, pos)
}

/// 查询方块详情，附着物只从实体层反查，系统块可与实体重叠。
pub fn block_json_with_structure(
    world: &WorldBlocks,
    structures: Option<&StructureState>,
    pos: IVec3,
) -> Value {
    block_detail(world, structures, pos, &Catalogs::default())
}

/// 批量查询共享本次请求的资源目录，单块读取也走同一条路径。
fn block_detail(
    world: &WorldBlocks,
    structures: Option<&StructureState>,
    pos: IVec3,
    names: &Catalogs,
) -> Value {
    let solid = world.blocks().get(&pos);
    let system = world.system_blocks().get(&pos);
    let Some(block) = solid.or(system) else {
        return Value::Null;
    };
    let id = block.id;
    let locate = |id| {
        world
            .blocks()
            .iter()
            .find(|(_, b)| b.id == id)
            .map(|(p, _)| cell(*p))
    };
    let paints: Vec<_> = world
        .material_paints()
        .iter()
        .filter(|(face, _)| face.block == id)
        .map(|(face, paint)| json!({ "normal": cell(face.normal), "paint": names.paint(*paint) }))
        .collect();
    let attached_stamps: Vec<_> = world
        .material_stamps()
        .iter()
        .filter(|(face, _)| face.block == id)
        .map(|(face, stamp)| {
            json!({
                "pos": cell(pos + face.normal), "stamp": names.stamp(*stamp),
                "parent_face_normal": cell(face.normal),
            })
        })
        .collect();
    let attachment = world.factory_attachments().get(&id).map(|att| {
        json!({
            "parent_id": att.parent.0, "parent_pos": locate(att.parent),
            "parent_face_normal": cell(att.parent_face_normal),
        })
    });
    // 调试协议沿用 welds 字段，按当前组归属列出贴面的成员。
    let welds: Vec<_> = world
        .material_groups()
        .get(&id)
        .into_iter()
        .flat_map(|group| {
            oif_sim::world::direction::FACE_NORMALS
                .into_iter()
                .filter_map(move |offset| {
                    let neighbor = pos + offset;
                    let other = world.blocks().get(&neighbor)?.id;
                    (world.material_groups().get(&other) == Some(group))
                        .then(|| json!({ "other_id": other.0, "other_pos": cell(neighbor) }))
                })
        })
        .collect();
    let wire_panels: Vec<_> = world
        .wire_face_panels()
        .iter()
        .filter(|face| face.block == id)
        .map(|face| json!({ "normal": cell(face.normal) }))
        .collect();
    let acceptor_id = world.acceptor_id_at(pos);
    let count = structures
        .and_then(|s| {
            s.acceptor_structures()
                .iter()
                .find(|a| Some(a.id) == acceptor_id)
        })
        .map(|a| a.count);
    let structure = structures.and_then(|s| s.get(s.id_at(pos)?)).map(summary);
    json!({
        "layer": if solid.is_some() { block_layer(block.kind) } else { "system" },
        "kind": format!("{:?}", block.kind), "kind_detail": names.kind_detail(block.kind),
        "facing": block.facing, "yaw": block.facing.yaw(), "id": id.0,
        "directional": block.kind.is_directional(),
        "paints": paints, "attached_stamps": attached_stamps, "attachment": attachment,
        "welds": welds, "wire_panels": wire_panels,
        "settings": world.block_settings().get(&pos).map(|s| settings_view(names, s)),
        "acceptor_id": acceptor_id.map(|a| a.0), "acceptor_count": count,
        "structure": structure, "system_overlap": solid.and(system).map(|sys| info(Some(sys))),
    })
}

/// 结构成员的坐标和可缺省的方块标识。
#[derive(Serialize)]
struct Member {
    pos: Position<i32>,
    #[serde(flatten)]
    block: BlockInfo,
}

/// 直接按整数坐标排序，序列化时再展开摘要和成员。
pub fn structure_json(
    world: &WorldBlocks,
    structures: &StructureState,
    id: StructureId,
) -> Option<Value> {
    let s = structures.get(id)?;
    let mut blocks: Vec<_> = s
        .positions
        .iter()
        .map(|p| Member {
            pos: cell(*p),
            block: info(block_at(world, *p)),
        })
        .collect();
    blocks.sort_by_key(|b| b.pos);
    let mut data = view(summary(s));
    data["blocks"] = view(blocks);
    data["head_of"] = view(
        s.head_of
            .iter()
            .map(|(body, head)| json!({ "body": body.0, "head": head }))
            .collect::<Vec<_>>(),
    );
    data["deform_groups"] = view(s.deform_groups.iter().map(|group| json!({
        "actions": group.actions.iter().map(|(id, forward)| json!({ "body": id.0, "forward": forward })).collect::<Vec<_>>(),
        "nodes": group.nodes.as_ref(),
    })).collect::<Vec<_>>());
    Some(data)
}

/// 按坐标 / 方块 ID / 结构 ID 解析结构查询
pub fn resolve_structure_query(
    world: &WorldBlocks,
    structures: &mut StructureState,
    query: BlockQuery,
    structure_id: Option<u64>,
) -> Result<Value, String> {
    if structures.is_empty() && !world.blocks().is_empty() {
        structures.rebuild_factory_for_debug(world);
    }

    let id = if let Some(structure_id) = structure_id {
        StructureId(structure_id)
    } else if let Some(block_id) = query.id {
        let pos = query.resolve(world)?;
        structures.id_at(pos).ok_or_else(|| {
            format!(
                "block id={block_id} at ({}, {}, {}) has no structure",
                pos.x, pos.y, pos.z
            )
        })?
    } else if let [Some(x), Some(y), Some(z)] = query.coords {
        let pos = IVec3::new(x, y, z);
        structures
            .id_at(pos)
            .ok_or_else(|| format!("no structure at ({x}, {y}, {z})"))?
    } else {
        return Err("getStructure requires ?id= or ?blockId= or ?x=&y=&z=".into());
    };

    structure_json(world, structures, id).ok_or_else(|| format!("structure id={} not found", id.0))
}

impl BlockQuery {
    /// 方块编号优先，跨实体层与系统层查找。
    pub(super) fn resolve(&self, world: &WorldBlocks) -> Result<IVec3, String> {
        if let Some(id) = self.id {
            return world
                .blocks()
                .iter()
                .chain(world.system_blocks())
                .find_map(|(pos, block)| (block.id.0 == id).then_some(*pos))
                .ok_or_else(|| format!("no block with id={id}"));
        }
        match self.coords {
            [Some(x), Some(y), Some(z)] => Ok(IVec3::new(x, y, z)),
            _ => Err("requires ?x=&y=&z= or ?id=".into()),
        }
    }
}

/// 校验方块种类和范围，并生成符合条件的实例列表。
pub(super) fn filtered_blocks(
    world: &WorldBlocks,
    structures: &StructureState,
    query: BlocksQuery,
) -> Result<Value, String> {
    let kind = query
        .kind
        .as_deref()
        .map(super::world_ops::required_kind)
        .transpose()?;
    let radius = query.radius;
    let center = match query.start {
        [Some(x), Some(y), Some(z)] => Some(IVec3::new(x, y, z)),
        [None, None, None] => None,
        _ => return Err("blocks query requires x, y and z together".into()),
    };
    let range = match (center, query.end) {
        (Some(start), [Some(x1), Some(y1), Some(z1)]) => {
            let end = IVec3::new(x1, y1, z1);
            Some((start.min(end), start.max(end)))
        }
        (_, [None, None, None]) => None,
        _ => return Err("blocks range requires x1, y1 and z1 together with x, y and z".into()),
    };
    let radius_squared = match radius {
        Some(value) if value < 0 => return Err("blocks radius cannot be negative".into()),
        Some(value) => Some(i128::from(value).pow(2)),
        None => None,
    };
    if radius_squared.is_some() && center.is_none() {
        return Err("blocks radius requires x, y and z".into());
    }
    let limit = query.limit.clamp(1, 1000);

    let mut matches = world
        .blocks()
        .iter()
        .chain(world.system_blocks().iter())
        .filter_map(|(pos, block)| {
            if kind.is_some_and(|wanted| wanted != block.kind) {
                return None;
            }
            if range.is_some_and(|(min, max)| pos.cmplt(min).any() || pos.cmpgt(max).any()) {
                return None;
            }
            let distance_squared = center.map(|origin| {
                pos.to_array()
                    .into_iter()
                    .zip(origin.to_array())
                    .map(|(a, b)| (i128::from(a) - i128::from(b)).pow(2))
                    .sum::<i128>()
            });
            if radius_squared
                .zip(distance_squared)
                .is_some_and(|(max, d)| d > max)
            {
                return None;
            }
            Some((*pos, distance_squared, block.id.0))
        })
        .collect::<Vec<_>>();

    matches.sort_by_key(|(pos, distance, id)| (*distance, pos.to_array(), *id));
    let matched = matches.len();
    let names = Catalogs::default();
    let blocks = matches
        .into_iter()
        .take(limit)
        .map(|(pos, distance_squared, _)| {
            let mut block = block_detail(world, Some(structures), pos, &names);
            block["pos"] = pos_json(pos);
            if let Some(distance) = distance_squared {
                block["distance"] = ((distance as f64).sqrt()).into();
            }
            block
        })
        .collect::<Vec<_>>();

    Ok(json!({
        "kind": kind.map(|value| format!("{value:?}")),
        "center": center.map(pos_json),
        "radius": radius,
        "range": range.map(|(min, max)| json!({ "min": pos_json(min), "max": pos_json(max) })),
        "matched": matched,
        "limit": limit,
        "truncated": matched > limit,
        "blocks": blocks,
    }))
}

/// 电力网络不存在时，分量为空且两类成员均为空列表。
#[derive(Serialize)]
struct PowerView {
    pos: Position<i32>,
    component_id: Option<usize>,
    powered: bool,
    wires: Vec<Position<i32>>,
    devices: Vec<Position<i32>>,
}

/// 直接转换信号缓存中的连通分量。
pub fn power_query_json(
    cache: &mut oif_sim::simulation::signals::SignalNetworkCache,
    world: &WorldBlocks,
    pos: IVec3,
) -> Value {
    let query = cache.query_power_at(world, pos);
    view(PowerView {
        pos: cell(pos),
        component_id: query.as_ref().map(|q| q.component.0),
        powered: query.as_ref().is_some_and(|q| q.powered),
        wires: cells(query.iter().flat_map(|q| &q.wires)),
        devices: cells(query.iter().flat_map(|q| &q.devices)),
    })
}

/// 验收结构在模拟前后共用同一协议。
#[derive(Serialize)]
struct AcceptorView {
    id: u64,
    positions: Vec<Position<i32>>,
    count: u32,
}

/// 模拟中按稳定顺序输出实时进度，否则保持存档中的原始顺序。
pub fn acceptors_json(world: &WorldBlocks, structures: &StructureState) -> Value {
    let live = structures.acceptor_structures();
    if live.is_empty() {
        return view(
            world
                .stored_acceptor_structures()
                .iter()
                .map(|a| AcceptorView {
                    id: a.id.0,
                    positions: cells(&a.positions),
                    count: 0,
                })
                .collect::<Vec<_>>(),
        );
    }
    let mut items: Vec<_> = live
        .iter()
        .map(|a| {
            let mut positions: Vec<_> = cells(&a.positions);
            positions.sort_unstable();
            AcceptorView {
                id: a.id.0,
                positions,
                count: a.count,
            }
        })
        .collect();
    items.sort_by_key(|a| a.id);
    view(items)
}

/// 玩家条目使用世界坐标及准星目标。
pub fn player_entry_json(pos: Vec3, look_target: Value) -> Value {
    json!({ "position": position(pos.to_array()), "look_target": look_target })
}

/// 声明调试端可读取的计时项，既不暴露内部标记也不逐项手写映射。
macro_rules! timing_view {
    (simulation { $($stage:ident),+ } render { $($render:ident),+ }) => { paste::paste! {
        /// 单回合公开耗时快照，保留原协议中的毫秒后缀。
        #[derive(Serialize)]
        struct TurnTimings { total_ms: f64, $([<$stage _ms>]: f64,)+ $($render: f64),+ }

        /// 无样本时保留空值，区别于耗时为零的回合。
        pub fn sim_turn_stats_json(stats: &SimulationStepStats) -> Value {
            view(stats.has_sample.then(|| TurnTimings {
                total_ms: stats.total_ms, $([<$stage _ms>]: stats.[<$stage _ms>],)+ $($render: stats.$render),+
            }))
        }

        /// 批量运行只累计阶段耗时，分位数另存每轮的总耗时。
        #[derive(Default, Serialize)]
        pub(super) struct StageTimings { $($stage: f64),+ }

        impl StageTimings {
            /// 每轮模拟完成后就地累加。
            pub(super) fn add(&mut self, stats: &SimulationStepStats) {
                $(self.$stage += stats.[<$stage _ms>];)+
            }
            /// 按实际执行轮数计算各阶段的平均耗时。
            pub(super) fn means(self, count: f64) -> Self {
                Self { $($stage: self.$stage / count),+ }
            }
        }
    }};
}

timing_view! {
    simulation { prep, gravity, deform_prepare, signal, marker_before_move, movement_mark,
                 movement_execute, marker_after_move, behavior, signal_refresh }
    render { render_rebuild_ms, render_anim_ms, render_teleport_ms, render_collect_ms,
             render_refresh_ms, render_scene_ms, render_fill_ms, render_fx_ms }
}

/// 无头 /perf：load_ms + 最近回合，无帧计时
pub fn headless_perf_json(
    load_ms: Option<f64>,
    stats: &oif_sim::simulation::stats::SimulationStepStats,
) -> Value {
    json!({
        "load_ms": load_ms,
        "sim_turn": sim_turn_stats_json(stats),
        "frame": null,
    })
}

/// 目录接口返回整份快照，每次查询按需读取各类目录一次，仅在当前请求内共享以便下次看到新安装的资源包。
#[derive(Default)]
struct Catalogs {
    material: OnceCell<oif_sim::blocks::MaterialBlockCatalog>,
    stamp: OnceCell<oif_sim::blocks::StampMaterialCatalog>,
    paint: OnceCell<oif_sim::blocks::PaintMaterialCatalog>,
    scene: OnceCell<oif_sim::blocks::SceneBlockCatalog>,
}

impl Catalogs {
    /// 返回材料方块的稳定资源标识，缺失时保留协议问号占位。
    fn material(&self, id: oif_sim::blocks::MaterialBlockId) -> &str {
        self.material
            .get_or_init(oif_sim::blocks::material_catalog)
            .string_id(id)
            .unwrap_or("?")
    }

    /// 返回印花材料的稳定资源标识，缺失时保留协议问号占位。
    fn stamp(&self, id: oif_sim::blocks::StampMaterialId) -> &str {
        self.stamp
            .get_or_init(oif_sim::blocks::stamp_catalog)
            .string_id(id)
            .unwrap_or("?")
    }

    /// 返回涂料的稳定资源标识，缺失时保留协议问号占位。
    fn paint(&self, id: oif_sim::blocks::PaintMaterialId) -> &str {
        self.paint
            .get_or_init(oif_sim::blocks::paint_catalog)
            .string_id(id)
            .unwrap_or("?")
    }

    /// 返回场景方块的稳定资源标识，缺失时保留协议问号占位。
    fn scene(&self, id: oif_sim::blocks::SceneBlockId) -> &str {
        self.scene
            .get_or_init(oif_sim::blocks::scene_catalog)
            .string_id(id)
            .unwrap_or("?")
    }
}

/// 无资源标识的普通块只输出类型。
#[derive(Serialize)]
#[serde(tag = "type", content = "string_id", rename_all = "snake_case")]
enum KindDetail<'a> {
    Material(&'a str),
    Stamp(&'a str),
    Scene(&'a str),
    Block,
}

impl Catalogs {
    /// 将资源方块的内部数字句柄转换为调试标识。
    fn kind_detail(&self, kind: BlockKind) -> KindDetail<'_> {
        match kind {
            BlockKind::Material(id) => KindDetail::Material(self.material(id)),
            BlockKind::Stamp(id) => KindDetail::Stamp(self.stamp(id)),
            BlockKind::Scene(id) => KindDetail::Scene(self.scene(id)),
            _ => KindDetail::Block,
        }
    }
}

/// 周期和联动发生器只返回对应模式的字段。
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Trigger {
    Period { period: u64, offset: u64 },
    Link { anchor: Option<Position<i32>> },
}

/// 告示牌图标以类别和资源名编码。
#[derive(Serialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
enum Icon<'a> {
    Material(&'a str),
    Stamp(&'a str),
}

/// 每种设置只声明一次字段类型和来源，坐标、资源名统一转换后再序列化。
macro_rules! settings_view {
    ($names:ident; $($kind:ident($s:ident) { $($name:ident: $ty:ty = $value:expr),+ $(,)? }),+ $(,)?) => {
        /// 设置详情借用原始文本，避免构造中间 JSON 对象。
        #[derive(Serialize)]
        #[serde(tag = "type", rename_all = "snake_case")]
        enum SettingsView<'a> { $($kind { $($name: $ty),+ }),+ }

        /// 按设置种类转换为调试协议视图。
        fn settings_view<'a>($names: &'a Catalogs, settings: &'a BlockSettings) -> SettingsView<'a> {
            match settings {
                $(BlockSettings::$kind($s) => SettingsView::$kind { $($name: $value),+ }),+
            }
        }
    };
}

settings_view! { names;
    Generator(s) {
        mode: Trigger = match s.mode {
            GeneratorMode::Period { period, offset } => Trigger::Period { period, offset },
            GeneratorMode::Link { anchor } => Trigger::Link { anchor: anchor.map(cell) },
        },
        material: Option<&'a str> = s.material.map(|id| names.material(id)),
        facing: Facing = s.facing, yaw: f32 = s.facing.yaw(),
    },
    Goal(s) {
        material: Option<&'a str> = s.material.map(|id| names.material(id)),
        facing: Facing = s.facing, yaw: f32 = s.facing.yaw(),
        stamps: [Option<&'a str>; 4] = s.stamps.map(|slot| slot.map(|id| names.stamp(id))),
        paints: [Option<&'a str>; 4] = s.paints.map(|slot| slot.map(|id| names.paint(id))),
    },
    Stamper(s) { stamp: &'a str = names.stamp(s.stamp) },
    Roller(s) { paint: &'a str = names.paint(s.paint) },
    Converter(s) {
        mode: &'static str = match s.mode {
            ConverterMode::AnyInput => "any_input",
            ConverterMode::SpecificInput => "specific_input",
        },
        input: &'a str = names.material(s.input), output: &'a str = names.material(s.output),
    },
    Teleport(s) { name: &'a str = &s.name, pair: Option<Position<i32>> = s.pair.map(cell) },
    Sign(s) {
        text: Option<&'a str> = s.text.as_deref(),
        display: Option<Icon<'a>> = s.display.map(|icon| match icon {
            SignDisplay::Material(id) => Icon::Material(names.material(id)),
            SignDisplay::Stamp(id) => Icon::Stamp(names.stamp(id)),
        }),
    },
}

/// 返回方块所在的调试查询层。
pub fn block_layer(kind: BlockKind) -> &'static str {
    if kind.is_scene() {
        "scene"
    } else if kind.is_factory() {
        "factory"
    } else if kind.is_material() {
        "material"
    } else if kind.is_system_layer() && kind.is_system_block() {
        "system"
    } else {
        "virtual"
    }
}

pub fn pos_json(pos: IVec3) -> Value {
    view(cell(pos))
}

pub fn target_hit_json(world: &WorldBlocks, hit: &TargetHit) -> Value {
    json!({
        "pos": pos_json(hit.pos),
        "normal": pos_json(hit.normal),
        "block": block_json(world, hit.pos),
        "place_at": pos_json(hit.pos + hit.normal),
    })
}

pub fn cursor_target_json(placement: &PlacementState, world: &WorldBlocks) -> Value {
    match placement.target.as_ref() {
        Some(hit) => target_hit_json(world, hit),
        None => Value::Null,
    }
}

/// 模拟阶段：未开局 / 连续跑且无动画 / 回合间（含动画或停在回合边界）
pub fn sim_phase_label(simulation: &SimulationState, animating: bool) -> &'static str {
    if !simulation.is_active() {
        "idle"
    } else if simulation.running && !animating {
        "running"
    } else {
        "between_turns"
    }
}

/// 控制面采用相同的状态语义，宿主特有的字段只在相应端出现。
#[derive(Serialize)]
struct SimulationView {
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    builder_mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accumulator: Option<f32>,
    active: bool,
    running: bool,
    step_requested: bool,
    turn: u64,
    speed: f32,
    sim_phase: &'static str,
}

/// 对外保持已有建造模式拼写。
pub(super) fn builder_label(mode: BuilderMode) -> &'static str {
    match mode {
        BuilderMode::Edit => "Edit",
        BuilderMode::Play => "Play",
    }
}

/// 两个入口复用控制面，只有客户端需要动画和插值信息。
fn control_view(c: &SimulationControl, builder: Option<BuilderMode>, animating: bool) -> Value {
    view(SimulationView {
        mode: builder.is_none().then_some("headless"),
        builder_mode: builder.map(builder_label),
        accumulator: builder.map(|_| c.accumulator),
        active: c.is_active(),
        running: c.running,
        step_requested: c.step_requested,
        turn: c.turn,
        speed: c.speed,
        sim_phase: sim_phase_label(c, animating),
    })
}

/// 返回客户端当前模拟状态。
pub fn simulation_status_json(
    simulation: &SimulationState,
    builder_mode: BuilderMode,
    animating: bool,
) -> Value {
    control_view(simulation, Some(builder_mode), animating)
}

/// 与存档入口和会话状态共用稳定协议名。
pub(super) fn entry_label(entry: WorldEntryMode) -> &'static str {
    match entry {
        WorldEntryMode::EditPuzzle => "edit_puzzle",
        WorldEntryMode::PlaySolution => "play_solution",
        WorldEntryMode::Free => "free",
    }
}

/// 当前存档及其退出保存要求。
pub fn save_status_json(save_state: &SaveState, solution_state: &SolutionState) -> Value {
    let Some(slot) = save_state.current.as_ref() else {
        return Value::Null;
    };
    let kind = save_state.current_kind.unwrap_or_else(|| slot.kind());
    json!({
        "path": slot.storage_path(),
        "kind": match kind {
            SaveKind::Puzzle => "puzzle",
            SaveKind::Free => "free",
            SaveKind::Solution => "solution",
        },
        "entry": entry_label(solution_state.entry),
        "puzzle_id": solution_state.puzzle_id,
        "dirty": solution_state.has_unsaved_changes(),
        "exit_requires_save": solution_state.has_unsaved_changes(),
    })
}

/// 无头会话 /status
pub fn headless_status_json(
    control: &SimulationControl,
    current_save: Option<&str>,
    dirty: bool,
) -> Value {
    json!({
        "ok": true,
        "mode": "headless",
        "in_world": true,
        "game_mode": "headless",
        "builder_mode": null,
        "world_entry": null,
        "paused": false,
        "inventory_open": false,
        "active_play": true,
        "ui_blocks_gameplay": false,
        "render_ready": true,
        "save": current_save.map(|name| json!({
            "name": name,
            "kind": null,
            "path": name,
            "dirty": dirty,
            "exit_requires_save": dirty,
        })),
        "simulation": session_status_json(control),
        "cursor": null,
    })
}

/// 返回无头会话当前模拟状态。
pub fn session_status_json(control: &SimulationControl) -> Value {
    control_view(control, None, false)
}

/// 记录帧耗时和窗口状态，供嵌入式性能查询使用。
pub fn perf_stats_json(
    fps: f64,
    perf: &PerfStats,
    sim_stats: &SimulationStepStats,
    builder_mode: BuilderMode,
    simulation: &SimulationState,
    block_count: usize,
    entity_count: usize,
    player: Option<Vec3>,
    window: Option<&Window>,
) -> Value {
    let render_remainder_ms = (perf.render_other_ms() - perf.render_gap_ms()).max(0.0);
    let scopes: Vec<Value> = PerfScope::ORDER
        .iter()
        .map(|scope| {
            let ms = perf.scope_ms(*scope);
            json!({
                "name": scope.label(),
                "ms": ms,
                "us": ms * 1000.0,
            })
        })
        .collect();
    json!({
        "load_ms": null,
        "sim_turn": sim_turn_stats_json(sim_stats),
        "frame": {
            "fps": fps,
            "frame_ms": perf.frame_ms(),
            "main_ms": perf.main_ms(),
            "main_other_us": perf.main_other_ms() * 1000.0,
            "render_ms": perf.render_other_ms(),
            "render_gap_ms": perf.render_gap_ms(),
            "render_remainder_ms": render_remainder_ms,
            "scopes": scopes,
            "blocks": block_count,
            "entities": entity_count,
            "builder_mode": builder_label(builder_mode),
            "simulation_active": simulation.is_active(),
            "window": window.map(|window| json!({
                "focused": window.focused,
                "present_mode": format!("{:?}", window.present_mode),
                "window_level": format!("{:?}", window.window_level),
                "desired_maximum_frame_latency": window.desired_maximum_frame_latency.map(|latency| latency.get()),
                "physical_width": window.physical_width(),
                "physical_height": window.physical_height(),
                "scale_factor": window.scale_factor(),
            })),
            "player": player.map(|p| position(p.to_array())),
        },
    })
}
