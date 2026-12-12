//! 模拟世界方块网格状态

mod raycast;
mod settings;

pub use raycast::{
    EditSelectionMode, FAR_FACE_PRIORITY_PENALTY, TargetHit, grid_to_world, raycast_blocks,
    raycast_edit_drag_grid, raycast_infinite_plane, world_to_grid,
};
pub use settings::{
    BlockSettings, ConverterMode, ConverterSettings, GeneratorMode, GeneratorSettings,
    GoalSettings, RollerSettings, SignDisplay, SignSettings, StamperSettings, TeleportSettings,
};

use glam::IVec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::blocks::{AcceptorId, BlockData, BlockId, BlockKind, MaterialBlockId, PaintMaterialId};
use crate::world::Facing;

/// 编辑瞄准最远距离（世界单位）
pub const REACH: f32 = 12.0;

/// 模拟世界方块网格：材料/系统层与拓扑附属数据
#[derive(bevy_ecs::prelude::Resource, Default, Clone)]
pub struct WorldBlocks {
    pub(crate) blocks: HashMap<IVec3, BlockData>,
    pub(crate) system_blocks: HashMap<IVec3, BlockData>,
    /// 快照共享焊缝集合，修改时分离，便于识别纯位移。
    pub(crate) material_welds: Arc<HashSet<MaterialWeld>>,
    /// 材料面装饰漆：按 BlockId+法线键控，移动无需改写
    pub(crate) material_paints: HashMap<MaterialFace, PaintMaterialId>,
    /// 印花面附着：父材料面 → 印花材料，不占用网格格子
    pub(crate) material_stamps: HashMap<MaterialFace, crate::blocks::StampMaterialId>,
    /// 告示等工厂占格附着：子工厂 BlockId → (父 BlockId, 父面法线)
    pub(crate) factory_attachments: HashMap<BlockId, MaterialAttachment>,
    /// 电线面灯面板：隔断该面信号连通，不占邻格
    pub(crate) wire_face_panels: HashSet<MaterialFace>,
    /// 系统层方块设置：按格子键控（系统块无 BlockId、不参与模拟移动）
    pub(crate) block_settings: HashMap<IVec3, BlockSettings>,
    /// 编辑态维护的验收结构（含持久 ID）
    pub(crate) acceptor_structures: Vec<StoredAcceptorStructure>,
    pub(crate) topology_revision: u64,
    /// 信号接线身份：快照共享，接线变化后分离，避免跨世界版本号碰撞
    pub(crate) signal_topology: Arc<()>,
    /// 材料成员与焊接变化身份；结构提交位姿时同步消费这次变化
    pub(crate) material_topology: Arc<()>,
    /// 下一个可分配的方块实例 ID（0 表示未分配）
    pub(crate) next_block_id: u64,
    /// 下一个可分配的验收结构 ID
    pub(crate) next_acceptor_id: u64,
    /// 刚传送到达某格的材料 BlockId：同 id 留着则不传；空/换 id 则清标记再尝试
    pub(crate) teleport_arrivals: HashMap<IVec3, BlockId>,
    /// 旋转器工作面刚转过的材料 BlockId：同 id 留着则不转；空/换 id 则清；通电也可清
    pub(crate) rotator_arrivals: HashMap<IVec3, BlockId>,
    /// blocks 层场景方块数量（随 insert/remove 增量维护，供 UI/调试 O(1) 读取）
    pub(crate) scene_count: usize,
    /// blocks 层工厂方块数量
    pub(crate) factory_count: usize,
    /// blocks 层材料方块数量
    pub(crate) material_count: usize,
    /// 会生成静态 marker 的方块数量（包含 blocks 与 system_blocks）
    pub(crate) marker_source_count: usize,
    /// 当前静态生成 marker 数量（包含 blocks 与 system_blocks）
    pub(crate) generated_marker_count: usize,
}

/// 告示等占格附着：子工厂挂在父方块的某一面上
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct MaterialAttachment {
    pub parent: BlockId,
    /// 从父指向子的世界法线（子占父+normal 格）
    pub parent_face_normal: IVec3,
}

/// 编辑态派生的验收结构（无验收计数，不写入存档）
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredAcceptorStructure {
    pub id: AcceptorId,
    pub positions: Vec<IVec3>,
}

/// 面附着键：按方块实例 ID + 世界法线（漆 / 灯面板等复用）
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct MaterialFace {
    pub block: BlockId,
    pub normal: IVec3,
}

impl MaterialFace {
    pub fn new(block: BlockId, normal: IVec3) -> Self {
        Self { block, normal }
    }
}

/// 材料焊接：两端按 BlockId 排序存储，移动时无需改写
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct MaterialWeld {
    pub a: BlockId,
    pub b: BlockId,
}

impl MaterialWeld {
    pub fn new(a: BlockId, b: BlockId) -> Self {
        if a.0 <= b.0 {
            Self { a, b }
        } else {
            Self { a: b, b: a }
        }
    }

    pub fn other(self, id: BlockId) -> Option<BlockId> {
        if self.a == id {
            Some(self.b)
        } else if self.b == id {
            Some(self.a)
        } else {
            None
        }
    }

    pub fn contains(self, id: BlockId) -> bool {
        self.a == id || self.b == id
    }
}

impl WorldBlocks {
    /// 返回主层实体方块只读映射。
    pub fn blocks(&self) -> &HashMap<IVec3, BlockData> {
        &self.blocks
    }

    /// 返回系统层方块只读映射。
    pub fn system_blocks(&self) -> &HashMap<IVec3, BlockData> {
        &self.system_blocks
    }

    /// 返回材料焊接关系集合。
    pub fn material_welds(&self) -> &HashSet<MaterialWeld> {
        &self.material_welds
    }

    /// 共享当前焊缝快照，供渲染增量比较结构变化。
    pub fn material_weld_snapshot(&self) -> &Arc<HashSet<MaterialWeld>> {
        &self.material_welds
    }

    /// 返回材料表面漆面映射。
    pub fn material_paints(&self) -> &HashMap<MaterialFace, PaintMaterialId> {
        &self.material_paints
    }

    /// 返回材料表面印花映射。
    pub fn material_stamps(&self) -> &HashMap<MaterialFace, crate::blocks::StampMaterialId> {
        &self.material_stamps
    }

    /// 返回工厂表面附着物映射。
    pub fn factory_attachments(&self) -> &HashMap<BlockId, MaterialAttachment> {
        &self.factory_attachments
    }

    /// 返回电线面灯面板集合。
    pub fn wire_face_panels(&self) -> &HashSet<MaterialFace> {
        &self.wire_face_panels
    }

    /// 返回逐位置方块配置映射。
    pub fn block_settings(&self) -> &HashMap<IVec3, BlockSettings> {
        &self.block_settings
    }

    /// 返回编辑态验收结构的只读切片。
    pub fn stored_acceptor_structures(&self) -> &[StoredAcceptorStructure] {
        &self.acceptor_structures
    }

    /// 当前世界拓扑版本，仅用于视图缓存失效判断
    pub fn topology_revision(&self) -> u64 {
        self.topology_revision
    }

    /// 场景、工厂和材料方块的增量计数
    pub fn block_counts(&self) -> (usize, usize, usize) {
        (self.scene_count, self.factory_count, self.material_count)
    }

    /// 接线变更时更换身份，供信号索引判断是否需要重建
    pub(crate) fn invalidate_signal_topology(&mut self) {
        self.signal_topology = Arc::new(());
    }

    /// 材料成员或焊接改变后，使结构派生数据失效
    pub(crate) fn invalidate_material_topology(&mut self) {
        self.material_topology = Arc::new(());
    }

    pub(crate) fn assign_block_id(&mut self, block: &mut BlockData) {
        if !(block.kind.is_factory() || block.kind.is_material()) {
            block.id = crate::blocks::BlockId::NONE;
            return;
        }
        if block.id.is_none() {
            self.next_block_id = self.next_block_id.max(1);
            block.id = crate::blocks::BlockId(self.next_block_id);
            self.next_block_id += 1;
        } else {
            self.next_block_id = self.next_block_id.max(block.id.0.saturating_add(1));
        }
    }

    /// 按方块类型增减 blocks 层分层计数（系统层不计入）
    fn adjust_block_count(&mut self, kind: BlockKind, delta: i32) {
        let slot = if kind.is_scene() {
            &mut self.scene_count
        } else if kind.is_factory() {
            &mut self.factory_count
        } else if kind.is_material() {
            &mut self.material_count
        } else {
            return;
        };
        *slot = slot.saturating_add_signed(delta as isize);
    }

    /// 同步静态标记源和生成物的增量计数。
    fn adjust_marker_count(&mut self, block: BlockData, delta: i32) {
        if block.kind.marker_behavior(block.facing).is_some() {
            self.marker_source_count = self
                .marker_source_count
                .saturating_add_signed(delta as isize);
        }
        if block.kind.is_generated_marker() {
            self.generated_marker_count = self
                .generated_marker_count
                .saturating_add_signed(delta as isize);
        }
    }

    /// 从 blocks 全表重建分层计数（retain 等批量路径用）
    pub(crate) fn recount_block_counts(&mut self) {
        let mut scene = 0usize;
        let mut factory = 0usize;
        let mut material = 0usize;
        let mut marker_sources = 0usize;
        let mut generated_markers = 0usize;
        for block in self.blocks.values() {
            if block.kind.is_scene() {
                scene += 1;
            } else if block.kind.is_factory() {
                factory += 1;
            } else if block.kind.is_material() {
                material += 1;
            }
            marker_sources += usize::from(block.kind.marker_behavior(block.facing).is_some());
            generated_markers += usize::from(block.kind.is_generated_marker());
        }
        for block in self.system_blocks.values() {
            marker_sources += usize::from(block.kind.marker_behavior(block.facing).is_some());
            generated_markers += usize::from(block.kind.is_generated_marker());
        }
        self.scene_count = scene;
        self.factory_count = factory;
        self.material_count = material;
        self.marker_source_count = marker_sources;
        self.generated_marker_count = generated_markers;
    }

    pub fn insert(&mut self, pos: IVec3, mut block: BlockData) -> Option<BlockData> {
        self.assign_block_id(&mut block);
        let kind = block.kind;
        let previous = if block.kind.is_system_layer() {
            self.system_blocks.insert(pos, block)
        } else {
            self.blocks.insert(pos, block)
        };
        if let Some(ref prev) = previous {
            if !prev.kind.is_system_layer() {
                self.adjust_block_count(prev.kind, -1);
            }
            self.adjust_marker_count(*prev, -1);
        }
        if !kind.is_system_layer() {
            self.adjust_block_count(kind, 1);
        }
        self.adjust_marker_count(block, 1);
        if !self.block_settings.contains_key(&pos) {
            if let Some(mut settings) = kind.default_settings(pos) {
                if let BlockSettings::Teleport(teleport_settings) = &mut settings {
                    teleport_settings.name = self.next_teleport_name();
                }
                self.block_settings.insert(pos, settings);
            }
        }
        if previous != Some(block) {
            self.topology_revision = self.topology_revision.wrapping_add(1);
            if block.kind.is_material() || previous.is_some_and(|old| old.kind.is_material()) {
                self.invalidate_material_topology();
            }
            if block.kind.signal_behavior(block.facing).is_some()
                || previous.is_some_and(|old| old.kind.signal_behavior(old.facing).is_some())
            {
                self.invalidate_signal_topology();
            }
        }
        if kind.accepts_material() {
            self.resync_acceptor_structures();
        }
        previous
    }

    pub fn remove(&mut self, pos: &IVec3) -> Option<BlockData> {
        let removed = self.blocks.remove(pos);
        if let Some(ref block) = removed {
            if block.kind.is_material() {
                self.invalidate_material_topology();
            }
            if block.kind.signal_behavior(block.facing).is_some() {
                self.invalidate_signal_topology();
            }
            self.adjust_block_count(block.kind, -1);
            self.adjust_marker_count(*block, -1);
            let id = block.id;
            // 材料可与系统块同格；有系统宿主时保留其 settings（如传送门配对）
            if !self.system_blocks.contains_key(pos) {
                self.block_settings.remove(pos);
            }
            if !id.is_none() {
                if block.kind.is_material() {
                    self.detach_material(id);
                }
                self.material_paints.retain(|face, _| face.block != id);
                self.material_stamps.retain(|face, _| face.block != id);
                self.wire_face_panels.retain(|face| face.block != id);
                self.factory_attachments.remove(&id);
                let factory_children: Vec<BlockId> = self
                    .factory_attachments
                    .iter()
                    .filter(|(_, att)| att.parent == id)
                    .map(|(child, _)| *child)
                    .collect();
                for child_id in factory_children {
                    self.factory_attachments.remove(&child_id);
                    if let Some(child_pos) = self
                        .blocks
                        .iter()
                        .find(|(_, b)| b.id == child_id)
                        .map(|(p, _)| *p)
                    {
                        if let Some(child) = self.blocks.remove(&child_pos) {
                            self.adjust_block_count(child.kind, -1);
                            self.adjust_marker_count(child, -1);
                            self.block_settings.remove(&child_pos);
                        }
                    }
                }
            }
            self.topology_revision = self.topology_revision.wrapping_add(1);
        }
        removed
    }

    pub fn remove_system(&mut self, pos: &IVec3) -> Option<BlockData> {
        let removed = self.system_blocks.remove(pos);
        if let Some(block) = removed {
            self.adjust_marker_count(block, -1);
            let was_acceptor = block.kind.accepts_material();
            self.block_settings.remove(pos);
            for settings in self.block_settings.values_mut() {
                if let BlockSettings::Teleport(settings) = settings {
                    if settings.pair == Some(*pos) {
                        settings.pair = None;
                    }
                }
            }
            self.topology_revision = self.topology_revision.wrapping_add(1);
            if was_acceptor {
                self.resync_acceptor_structures();
            }
            return Some(block);
        }
        None
    }

    /// 批量编辑与撤销按层恢复单格，并统一维护附着、计数、设置和拓扑身份
    pub fn restore_cell(
        &mut self,
        pos: IVec3,
        system_layer: bool,
        block: Option<BlockData>,
        settings: Option<BlockSettings>,
    ) {
        if system_layer {
            self.remove_system(&pos);
        } else {
            self.remove(&pos);
        }
        let Some(block) = block else {
            return;
        };
        debug_assert_eq!(system_layer, block.kind.is_system_layer());
        self.insert(pos, block);
        match settings {
            Some(settings) => self.set_block_settings(pos, settings),
            None => {
                if block.kind.default_settings(pos).is_none() {
                    self.block_settings.remove(&pos);
                }
            }
        }
    }

    /// 撤销与批量编辑恢复设置，并统一推进世界拓扑版本
    pub fn restore_block_settings(&mut self, pos: IVec3, settings: Option<BlockSettings>) {
        match settings {
            Some(settings) => {
                self.block_settings.insert(pos, settings.normalized());
            }
            None => {
                self.block_settings.remove(&pos);
            }
        }
        self.topology_revision = self.topology_revision.wrapping_add(1);
    }

    /// 仅移除系统层的虚拟标记，保留同格工厂方块的配置和引用。
    pub(crate) fn remove_generated_marker_at(&mut self, pos: IVec3) {
        if self
            .system_blocks
            .get(&pos)
            .is_some_and(|block| block.kind.is_generated_marker())
            && let Some(block) = self.system_blocks.remove(&pos)
        {
            self.adjust_marker_count(block, -1);
            self.topology_revision = self.topology_revision.wrapping_add(1);
        }
    }

    /// 移除宿主的所有焊缝，未参与焊接时保留共享快照。
    pub(crate) fn detach_material(&mut self, id: BlockId) {
        if self.material_welds.iter().any(|weld| weld.contains(id)) {
            Arc::make_mut(&mut self.material_welds).retain(|weld| !weld.contains(id));
            self.invalidate_material_topology();
        }
    }

    /// 批量应用材料焊缝差异并统一使材料结构缓存失效
    pub fn apply_material_weld_changes(
        &mut self,
        add: impl IntoIterator<Item = MaterialWeld>,
        remove: impl IntoIterator<Item = MaterialWeld>,
    ) {
        let mut changed = false;
        for weld in remove {
            changed |= Arc::make_mut(&mut self.material_welds).remove(&weld);
        }
        for weld in add {
            changed |= Arc::make_mut(&mut self.material_welds).insert(weld);
        }
        if changed {
            self.invalidate_material_topology();
            self.topology_revision = self.topology_revision.wrapping_add(1);
        }
    }

    pub fn clear(&mut self) {
        self.invalidate_signal_topology();
        self.invalidate_material_topology();
        if !self.blocks.is_empty()
            || !self.system_blocks.is_empty()
            || !self.acceptor_structures.is_empty()
            || !self.material_paints.is_empty()
            || !self.material_stamps.is_empty()
            || !self.factory_attachments.is_empty()
            || !self.wire_face_panels.is_empty()
            || !self.teleport_arrivals.is_empty()
            || !self.rotator_arrivals.is_empty()
        {
            *self = Self {
                next_block_id: self.next_block_id,
                topology_revision: self.topology_revision.wrapping_add(1),
                ..Default::default()
            };
        }
    }

    /// 按条件批量保留方块并刷新受影响的计数与索引。
    pub fn retain(&mut self, mut keep: impl FnMut(&IVec3, &BlockData) -> bool) {
        let before = self.blocks.len();
        let mut removed_signal = false;
        let mut removed_material = false;
        self.blocks.retain(|pos, block| {
            let retained = keep(pos, block);
            removed_material |= !retained && block.kind.is_material();
            removed_signal |= !retained && block.kind.signal_behavior(block.facing).is_some();
            retained
        });
        if removed_signal {
            self.invalidate_signal_topology();
        }
        if removed_material {
            self.invalidate_material_topology();
        }
        if self.blocks.len() != before {
            let alive: HashSet<BlockId> = self.blocks.values().map(|block| block.id).collect();
            Arc::make_mut(&mut self.material_welds)
                .retain(|weld| alive.contains(&weld.a) && alive.contains(&weld.b));
            self.material_paints
                .retain(|face, _| alive.contains(&face.block));
            self.wire_face_panels
                .retain(|face| alive.contains(&face.block));
            self.material_stamps
                .retain(|face, _| alive.contains(&face.block));
            self.factory_attachments
                .retain(|child, att| alive.contains(child) && alive.contains(&att.parent));
            self.block_settings.retain(|pos, _| {
                self.blocks.contains_key(pos) || self.system_blocks.contains_key(pos)
            });
            self.recount_block_counts();
            self.topology_revision = self.topology_revision.wrapping_add(1);
        }
    }

    pub fn clear_generated_markers(&mut self) {
        let blocks_before = self.blocks.len();
        self.blocks
            .retain(|_, block| !block.kind.is_generated_marker());
        let system_before = self.system_blocks.len();
        self.system_blocks
            .retain(|_, block| !block.kind.is_generated_marker());
        if self.blocks.len() != blocks_before || self.system_blocks.len() != system_before {
            if self.blocks.len() != blocks_before {
                self.recount_block_counts();
            }
            self.generated_marker_count = 0;
            self.topology_revision = self.topology_revision.wrapping_add(1);
        }
    }
}

/// 区分主层与系统层的占用、放置和到达锁。
impl WorldBlocks {
    /// 模拟占用：与玩家碰撞 `has_collision` 分离；blocks 层有块即占格
    pub fn is_occupied(&self, pos: IVec3) -> bool {
        self.system_blocks
            .get(&pos)
            .is_some_and(|block| block.kind.has_collision())
            || self.blocks.contains_key(&pos)
    }

    /// 平台/工厂放置占用（blocks 层有块即占）
    pub fn is_platform_occupied(&self, pos: IVec3) -> bool {
        self.blocks.contains_key(&pos)
    }

    /// 检查平台层是否空闲。
    pub fn can_place_platform_at(&self, pos: IVec3) -> bool {
        !self.is_platform_occupied(pos)
    }

    /// 检查系统层是否有实体系统块。
    pub fn has_system_block_at(&self, pos: IVec3) -> bool {
        self.system_blocks
            .get(&pos)
            .is_some_and(|block| block.kind.is_system_block())
    }

    /// 检查两层是否有生成标记。
    pub fn has_generated_marker_at(&self, pos: IVec3) -> bool {
        self.system_blocks
            .get(&pos)
            .into_iter()
            .chain(self.blocks.get(&pos))
            .any(|b| b.kind.is_generated_marker())
    }

    /// 判断工厂或场景块是否占用主层。
    pub fn blocks_factory_or_scene_at(&self, pos: IVec3) -> bool {
        self.blocks
            .get(&pos)
            .is_some_and(|block| block.kind.is_factory() || block.kind.is_scene())
    }

    /// 校验主层的高度与跨层重叠规则。
    pub fn can_place_blocks_layer_at(&self, pos: IVec3, kind: BlockKind) -> bool {
        pos.y >= 0
            && !self.is_platform_occupied(pos)
            && (kind.is_material()
                || ((kind.is_factory() || kind.is_scene())
                    && !self.has_system_block_at(pos)
                    && !self.has_generated_marker_at(pos)))
    }

    /// 系统块允许与材料重叠。
    pub fn can_place_system_block_at(&self, pos: IVec3) -> bool {
        pos.y >= 0 && !self.has_system_block_at(pos) && !self.blocks_factory_or_scene_at(pos)
    }

    /// 虚拟标记需要空闲的系统层。
    pub fn can_place_virtual_block_at(&self, pos: IVec3) -> bool {
        !self.system_blocks.contains_key(&pos)
    }

    /// 按方块所属层选择放置规则。
    pub fn can_place_block_kind_at(&self, pos: IVec3, kind: BlockKind) -> bool {
        if kind.is_system_block() {
            self.can_place_system_block_at(pos)
        } else if kind.is_generated_marker() {
            self.can_place_virtual_block_at(pos)
        } else {
            self.can_place_blocks_layer_at(pos, kind)
        }
    }

    /// 判断目标格是否完全空闲。
    pub fn can_move_into(&self, pos: IVec3) -> bool {
        !self.is_occupied(pos)
    }

    /// 格上是否为脆弱材料（运动冲突时让出并碎裂）
    pub fn is_fragile_material_at(&self, pos: IVec3) -> bool {
        self.kind_at(pos).is_some_and(BlockKind::is_fragile)
    }

    /// 运动规划时该格是否可让出（空或脆弱材料）
    pub fn can_move_into_yielding_fragile(&self, pos: IVec3) -> bool {
        self.can_move_into(pos) || self.is_fragile_material_at(pos)
    }

    /// 读取主层方块类别，不受同格系统块影响。
    fn kind_at(&self, pos: IVec3) -> Option<BlockKind> {
        self.blocks.get(&pos).map(|b| b.kind)
    }

    /// 判断主层是否存在材料。
    pub fn is_material_at(&self, pos: IVec3) -> bool {
        self.kind_at(pos).is_some_and(BlockKind::is_material)
    }

    /// 查询系统层传送口。
    pub fn is_teleport_at(&self, pos: IVec3) -> bool {
        self.system_blocks.get(&pos).is_some_and(|block| {
            block
                .kind
                .material_processor()
                .is_some_and(|processor| processor.is_teleport())
        })
    }

    /// 标记材料刚传送到达（同 id 留在口内时下回合不传；换 id / 变空则清标记）
    pub fn mark_teleport_arrival(&mut self, pos: IVec3, id: BlockId) {
        self.teleport_arrivals.insert(pos, id);
    }

    /// 材料是否仍是本口记录的「刚到达」方块
    pub fn is_teleport_arrival(&self, pos: IVec3, id: BlockId) -> bool {
        self.teleport_arrivals.get(&pos) == Some(&id)
    }

    /// 同步到达标记：空则清除；仍是原 id 则保留；已换成别的 id 则清除以便尝试传送
    pub fn sync_teleport_arrivals(&mut self) {
        self.teleport_arrivals.retain(|pos, id| {
            self.blocks
                .get(pos)
                .is_some_and(|block| block.kind.is_material() && block.id == *id)
        });
    }

    /// 标记旋转器刚转过工作面上的材料（同 id 留着则不连转）
    pub fn mark_rotator_arrival(&mut self, rotator_pos: IVec3, id: BlockId) {
        self.rotator_arrivals.insert(rotator_pos, id);
    }

    /// 工作面材料是否仍是该旋转器记录的「刚转过」方块
    pub fn is_rotator_arrival(&self, rotator_pos: IVec3, id: BlockId) -> bool {
        self.rotator_arrivals.get(&rotator_pos) == Some(&id)
    }

    /// 同步旋转锁：工作面（rotator+Y）空/换 id 则清
    pub fn sync_rotator_arrivals(&mut self) {
        self.rotator_arrivals.retain(|rotator_pos, id| {
            self.blocks
                .get(&(*rotator_pos + IVec3::Y))
                .is_some_and(|block| {
                    (block.kind.is_material() || block.kind.is_factory()) && block.id == *id
                })
        });
    }

    /// 查询主层工厂块。
    pub fn is_factory_at(&self, pos: IVec3) -> bool {
        self.kind_at(pos).is_some_and(BlockKind::is_factory)
    }

    /// 查询探测器能识别的目标。
    pub fn is_detectable_by_detector_at(&self, pos: IVec3) -> bool {
        self.kind_at(pos).is_some_and(BlockKind::is_detector_target)
    }

    /// 查询主层场景块。
    pub fn is_scene_at(&self, pos: IVec3) -> bool {
        self.kind_at(pos).is_some_and(BlockKind::is_scene)
    }
}

/// 维护面板、附着关系和焊缝。
impl WorldBlocks {
    /// 切换电线隔断面板并使接线缓存失效。
    pub fn set_wire_face_panel(&mut self, face: MaterialFace, present: bool) -> bool {
        let changed = if present {
            self.wire_face_panels.insert(face)
        } else {
            self.wire_face_panels.remove(&face)
        };
        if changed {
            self.topology_revision = self.topology_revision.wrapping_add(1);
            self.invalidate_signal_topology();
        }
        changed
    }

    /// 批量搬迁方块：保留 BlockId，不改焊接/面附着；信号相关方块移动时只 bump 一次 topology
    pub fn relocate_blocks(&mut self, moves: Vec<(IVec3, IVec3, BlockData)>) {
        if moves.is_empty() {
            return;
        }
        if moves.iter().any(|(_, _, block)| block.kind.is_material()) {
            self.invalidate_material_topology();
        }
        let touches_signals = moves
            .iter()
            .any(|(_, _, block)| block.kind.signal_behavior(block.facing).is_some());
        // 仅搬迁 blocks 层自有 settings（如告示）；同格系统块（传送门）的 settings 不动
        let mut moved_settings = Vec::new();
        for (from, to, _) in &moves {
            self.blocks.remove(from);
            if self.system_blocks.contains_key(from) {
                continue;
            }
            if let Some(settings) = self.block_settings.remove(from) {
                moved_settings.push((*to, settings));
            }
        }
        for (_, to, block) in moves {
            self.blocks.insert(to, block);
        }
        for (to, settings) in moved_settings {
            if self.system_blocks.contains_key(&to) {
                continue;
            }
            self.block_settings.insert(to, settings);
        }
        if touches_signals {
            self.topology_revision = self.topology_revision.wrapping_add(1);
            self.invalidate_signal_topology();
        }
    }

    /// 宿主面是否允许贴告示：场景任意面；工厂非 non_connection；材料 Connectable
    pub fn host_face_accepts_sign(host: &BlockData, face_normal: IVec3) -> bool {
        if host.kind.is_scene() {
            return true;
        }
        if host.kind.is_factory() {
            return host.kind.face_attachable(host.facing, face_normal);
        }
        if host.kind.is_material() {
            return host
                .kind
                .material_face_connectable(host.facing, face_normal);
        }
        false
    }

    /// 在 host 面邻格放置告示是否合法（格空 + 面门禁）
    pub fn can_place_sign_on_face(&self, host_pos: IVec3, face_normal: IVec3) -> bool {
        if face_normal == IVec3::ZERO || face_normal.abs().element_sum() != 1 {
            return false;
        }
        let Some(host) = self.blocks.get(&host_pos) else {
            return false;
        };
        if !Self::host_face_accepts_sign(host, face_normal) {
            return false;
        }
        let place_at = host_pos + face_normal;
        place_at.y >= 0 && self.can_place_block_kind_at(place_at, BlockKind::Sign)
    }

    /// 写入告示工厂附着（父须有 BlockId；场景宿主不记附着）
    pub fn attach_factory_child(
        &mut self,
        child_id: BlockId,
        parent_id: BlockId,
        parent_face_normal: IVec3,
    ) {
        if child_id.is_none() || parent_id.is_none() {
            return;
        }
        self.factory_attachments.insert(
            child_id,
            MaterialAttachment {
                parent: parent_id,
                parent_face_normal,
            },
        );
    }

    /// 按几何重建告示附着（加载后调用）
    pub fn rebuild_factory_attachments(&mut self) {
        self.factory_attachments.clear();
        let signs: Vec<(IVec3, BlockData)> = self
            .blocks
            .iter()
            .filter(|(_, block)| block.kind == BlockKind::Sign && !block.id.is_none())
            .map(|(pos, block)| (*pos, *block))
            .collect();
        for (pos, sign) in signs {
            let candidates = [
                pos - sign.facing.forward_ivec3(),
                pos + IVec3::NEG_Y,
                pos + IVec3::X,
                pos + IVec3::NEG_X,
                pos + IVec3::Z,
                pos + IVec3::NEG_Z,
                pos + IVec3::Y,
            ];
            for host_pos in candidates {
                let Some(host) = self.blocks.get(&host_pos).copied() else {
                    continue;
                };
                if host.id.is_none() {
                    continue;
                }
                let normal = pos - host_pos;
                if normal.abs().element_sum() != 1 {
                    continue;
                }
                if !Self::host_face_accepts_sign(&host, normal) {
                    continue;
                }
                self.attach_factory_child(sign.id, host.id, normal);
                break;
            }
        }
    }

    /// 校验两侧连接面并登记材料焊缝。
    pub fn weld_materials(&mut self, a: IVec3, b: IVec3) -> bool {
        let material = |pos: &IVec3, normal| {
            self.blocks.get(pos).filter(|b| {
                !b.id.is_none()
                    && b.kind.is_material()
                    && b.kind.material_face_connectable(b.facing, normal)
            })
        };
        let offset = b - a;
        let (Some(block_a), Some(block_b)) = (material(&a, offset), material(&b, -offset)) else {
            return false;
        };
        if block_a.id == block_b.id {
            return false;
        }
        let weld = MaterialWeld::new(block_a.id, block_b.id);
        if !self.material_welds.contains(&weld)
            && Arc::make_mut(&mut self.material_welds).insert(weld)
        {
            self.topology_revision = self.topology_revision.wrapping_add(1);
            self.invalidate_material_topology();
            true
        } else {
            false
        }
    }
}

/// 管理验收器连通分量及匹配条件。
impl WorldBlocks {
    /// 按验收格查询所属结构编号。
    pub fn acceptor_id_at(&self, pos: IVec3) -> Option<AcceptorId> {
        self.acceptor_structures
            .iter()
            .find(|structure| structure.positions.iter().any(|p| *p == pos))
            .map(|structure| structure.id)
    }

    /// 按当前 Goal 连通重算验收结构，尽量保留代表格所在块的旧 ID
    pub fn resync_acceptor_structures(&mut self) {
        let goal = |pos: &IVec3| {
            self.system_blocks
                .get(pos)
                .is_some_and(|b| b.kind.accepts_material())
        };
        let old_reps: Vec<_> = self
            .acceptor_structures
            .iter()
            .filter_map(|s| {
                let rep = s
                    .positions
                    .iter()
                    .copied()
                    .filter(goal)
                    .min_by_key(|p| (p.x, p.y, p.z))?;
                Some((s.id, rep))
            })
            .collect();

        let mut handled = HashSet::new();
        let mut starts: Vec<IVec3> = self
            .system_blocks
            .iter()
            .filter_map(|(pos, block)| block.kind.accepts_material().then_some(*pos))
            .collect();
        starts.sort_by_key(|pos| (pos.x, pos.y, pos.z));

        let mut next = Vec::new();

        for start in starts {
            if handled.contains(&start) {
                continue;
            }
            let positions = crate::world::connected([start], |p, visit| {
                for neighbor in crate::world::direction::FACE_NORMALS.map(|d| p + d) {
                    if goal(&neighbor) {
                        visit(neighbor);
                    }
                }
            });
            handled.extend(positions.iter().copied());
            let id = old_reps
                .iter()
                .filter(|(_, p)| positions.contains(p))
                .map(|&(id, _)| id)
                .min()
                .unwrap_or_else(|| {
                    self.next_acceptor_id = self.next_acceptor_id.max(1);
                    let id = AcceptorId(self.next_acceptor_id);
                    self.next_acceptor_id += 1;
                    id
                });
            let mut positions: Vec<_> = positions.into_iter().collect();
            positions.sort_by_key(|p| (p.x, p.y, p.z));
            next.push(StoredAcceptorStructure { id, positions });
        }
        self.acceptor_structures = next;
        for settings in self.block_settings.values_mut() {
            if let BlockSettings::Generator(GeneratorSettings {
                mode: GeneratorMode::Link { anchor },
                ..
            }) = settings
                && anchor.is_some_and(|p| !handled.contains(&p))
            {
                *anchor = None;
            }
        }
    }

    /// 验收：材料种类/朝向匹配，且印花与漆的附着多重集合精确匹配设定
    pub fn accepts_material_id_at(
        &self,
        pos: IVec3,
        material: MaterialBlockId,
        facing: Facing,
        block_id: BlockId,
    ) -> bool {
        self.system_blocks.get(&pos).is_some_and(|block| {
            if !block.kind.accepts_material() {
                return false;
            }
            let settings = self.goal_settings(pos);
            if settings.material != Some(material) {
                return false;
            }
            if BlockKind::Material(material).is_directional() && settings.facing != facing {
                return false;
            }
            self.goal_attachments_match(block_id, &settings)
        })
    }

    /// 目标设定与方块实际印花/漆附着是否精确一致（空槽不计入要求）
    fn goal_attachments_match(&self, block_id: BlockId, settings: &GoalSettings) -> bool {
        // 附件允许重复，排序后比较完整的多重集合。
        fn matches<T: Ord + Copy>(
            id: BlockId,
            required: &[Option<T>],
            actual: &HashMap<MaterialFace, T>,
        ) -> bool {
            let mut expected: Vec<_> = required.iter().flatten().copied().collect();
            let mut found: Vec<_> = actual
                .iter()
                .filter_map(|(f, &v)| (f.block == id).then_some(v))
                .collect();
            expected.sort_unstable();
            found.sort_unstable();
            expected == found
        }
        matches(block_id, &settings.stamps, &self.material_stamps)
            && matches(block_id, &settings.paints, &self.material_paints)
    }
}
