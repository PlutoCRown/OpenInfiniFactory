//! 按实际编辑范围记录两层格子、配置、焊缝和线面板。

use crate::game::blocks::BlockData;
use crate::game::world::grid::{BlockSettings, MaterialFace, MaterialWeld, WorldBlocks};
use bevy::prelude::*;
use std::collections::HashSet;

/// 面板邻接和宿主附着都只涉及六个相邻格。
fn neighbors(pos: IVec3) -> impl Iterator<Item = IVec3> {
    [IVec3::X, IVec3::Y, IVec3::Z]
        .into_iter()
        .flat_map(move |axis| [pos + axis, pos - axis])
}

/// 同格可能同时有材料与系统方块，两个层分别比较和恢复。
#[derive(Clone, Debug, PartialEq)]
struct Cell {
    pos: IVec3,
    layers: [Option<BlockData>; 2],
    settings: Option<BlockSettings>,
}

/// 仅保留涉及当前编辑区域的关联数据。
#[derive(Clone, Debug, Default, PartialEq)]
struct Snapshot {
    cells: Vec<Cell>,
    welds: HashSet<MaterialWeld>,
    panels: HashSet<MaterialFace>,
}

impl Snapshot {
    /// 从已经去重的格子直接收集实例 ID，避免遍历整张地图建立反向索引。
    fn capture(world: &WorldBlocks, positions: &[IVec3]) -> Self {
        let mut ids = HashSet::new();
        let mut snapshot = Self::default();
        snapshot.cells.reserve(positions.len());
        for &pos in positions {
            let block = world.blocks().get(&pos).copied();
            if let Some(b) = block.filter(|b| !b.id.is_none()) {
                ids.insert(b.id);
            }
            snapshot.cells.push(Cell {
                pos,
                layers: [block, world.system_blocks().get(&pos).copied()],
                settings: world.block_settings().get(&pos).cloned(),
            });
        }
        if !ids.is_empty() {
            snapshot.welds.extend(
                world
                    .material_welds()
                    .iter()
                    .filter(|w| ids.contains(&w.a) || ids.contains(&w.b)),
            );
            snapshot.panels.extend(
                world
                    .wire_face_panels()
                    .iter()
                    .filter(|f| ids.contains(&f.block)),
            );
        }
        snapshot
    }
}

/// 正向、反向操作共用同一组编辑前后快照。
#[derive(Clone, Debug, Default)]
pub struct WorldPatch {
    before: Snapshot,
    after: Snapshot,
}

impl WorldPatch {
    /// 先确定受影响的格子，再执行一次修改并采集结果。
    pub(super) fn edit(
        world: &mut WorldBlocks,
        positions: impl IntoIterator<Item = IVec3>,
        mutate: impl FnOnce(&mut WorldBlocks),
    ) -> Self {
        let mut seen = HashSet::new();
        let mut positions: Vec<_> = positions.into_iter().filter(|p| seen.insert(*p)).collect();
        // 删除宿主会连带删除子方块，传送门删除也会清空另一端的配对。
        for i in 0..positions.len() {
            let pos = positions[i];
            if let Some(partner) = world.teleport_partner(pos).filter(|p| seen.insert(*p)) {
                positions.push(partner);
            }
            let links = world.factory_attachments();
            if !links.is_empty()
                && let Some(host) = world.blocks().get(&pos)
            {
                positions.extend(neighbors(pos).filter(|child| {
                    world
                        .blocks()
                        .get(child)
                        .and_then(|b| links.get(&b.id))
                        .is_some_and(|link| link.parent == host.id)
                        && seen.insert(*child)
                }));
            }
        }
        let before = Snapshot::capture(world, &positions);
        mutate(world);
        let after = Snapshot::capture(world, &positions);
        Self { before, after }
    }

    /// 配置编辑只记录实际变化的端点，不拷贝无关的场景和连接信息。
    pub(super) fn settings(
        world: &WorldBlocks,
        previous: impl IntoIterator<Item = (IVec3, Option<BlockSettings>)>,
    ) -> Self {
        let mut patch = Self::default();
        for (pos, settings) in previous {
            let next = world.block_settings().get(&pos);
            if settings.as_ref() != next {
                let cell = |settings| Cell {
                    pos,
                    layers: [None; 2],
                    settings,
                };
                patch.before.cells.push(cell(settings));
                patch.after.cells.push(cell(next.cloned()));
            }
        }
        patch
    }

    /// 选区本身也可撤销，此时没有世界差异。
    pub fn is_empty(&self) -> bool {
        self.before == self.after
    }

    /// 连续旋转同一格时沿用第一次操作的原始状态。
    pub(super) fn merge_rotation(&mut self, next: Self) {
        self.after = next.after;
    }

    /// 获取实际刷新范围，面板变化也影响毗邻方块。
    pub(super) fn affected_positions(&self) -> HashSet<IVec3> {
        let mut changed: HashSet<_> = self.before.cells.iter().map(|c| c.pos).collect();
        let wires: HashSet<_> = self
            .before
            .panels
            .symmetric_difference(&self.after.panels)
            .map(|f| f.block)
            .collect();
        if !wires.is_empty() {
            for cell in self.before.cells.iter().chain(&self.after.cells) {
                if cell.layers[0].is_some_and(|b| wires.contains(&b.id)) {
                    changed.extend(neighbors(cell.pos));
                }
            }
        }
        changed
    }

    /// 只有方块实例或朝向变化才需要重新推断告示宿主。
    fn layers_changed(&self) -> bool {
        self.before
            .cells
            .iter()
            .zip(&self.after.cells)
            .any(|(a, b)| a.layers != b.layers)
    }

    /// 验收器与生成器的方块和设置变化都可能影响验收结构。
    fn touches_goal_or_generator(&self) -> bool {
        self.before
            .cells
            .iter()
            .chain(&self.after.cells)
            .any(|cell| {
                cell.layers
                    .iter()
                    .flatten()
                    .any(|block| block.kind.shows_material_preview())
                    || matches!(
                        cell.settings,
                        Some(BlockSettings::Goal(_) | BlockSettings::Generator(_))
                    )
            })
    }

    /// 方块变化以及验收器和生成器的设置变化都要求重建派生标记。
    pub(super) fn refresh_markers(&self) -> bool {
        self.layers_changed() || self.touches_goal_or_generator()
    }

    /// 先清空被替换的实例，再安装新实例，避免重叠选区移位时误删刚恢复的块。
    pub(super) fn apply(&self, world: &mut WorldBlocks, forward: bool) {
        let (from, to) = if forward {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        };
        for (old, new) in from.cells.iter().zip(&to.cells) {
            for layer in [0, 1] {
                if let Some(b) = old.layers[layer]
                    && !new.layers[layer].is_some_and(|next| next.id == b.id)
                {
                    world.restore_cell(old.pos, layer == 1, None, None);
                }
            }
        }
        for cell in &to.cells {
            for block in cell.layers.into_iter().flatten() {
                let layer = if block.kind.is_system_layer() {
                    world.system_blocks()
                } else {
                    world.blocks()
                };
                if layer.get(&cell.pos) != Some(&block) {
                    world.insert(cell.pos, block);
                }
            }
        }
        for cell in &to.cells {
            if world.block_settings().get(&cell.pos) != cell.settings.as_ref() {
                world.restore_block_settings(cell.pos, cell.settings.clone());
            }
        }
        // 恢复方块时可能移除了未改变的焊缝与灯面，目标快照须完整回放。
        world.apply_material_weld_changes(
            to.welds.iter().copied(),
            from.welds.difference(&to.welds).copied(),
        );
        for &face in from.panels.difference(&to.panels) {
            world.set_wire_face_panel(face, false);
        }
        for &face in &to.panels {
            world.set_wire_face_panel(face, true);
        }
        if self.touches_goal_or_generator() {
            world.resync_acceptor_structures();
        }
        if self.layers_changed() {
            world.rebuild_factory_attachments();
        }
    }
}
