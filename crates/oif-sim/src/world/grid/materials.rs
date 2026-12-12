//! 材料只保存组归属，接触面仅在两个组首次合并时参与判定。

use super::{Arc, BlockId, HashMap, HashSet, IVec3, WorldBlocks};
use crate::world::direction::FACE_NORMALS;

/// 批量焊接时沿临时父指针查找组代表，同时压缩路径。
fn root(parents: &mut HashMap<BlockId, BlockId>, mut id: BlockId) -> BlockId {
    while let Some(&parent) = parents.get(&id) {
        let next = parents.get(&parent).copied().unwrap_or(parent);
        parents.insert(id, next);
        id = next;
    }
    id
}

impl WorldBlocks {
    /// 共享成员归属快照，供渲染和编辑历史比较。
    pub fn material_groups(&self) -> &Arc<HashMap<BlockId, BlockId>> {
        &self.material_groups
    }

    /// 撤销或重做后恢复整组归属，包括编辑区域以外的分支。
    pub fn restore_material_groups(&mut self, groups: Arc<HashMap<BlockId, BlockId>>) {
        if !Arc::ptr_eq(&self.material_groups, &groups) {
            self.material_groups = groups;
            self.invalidate_material_topology();
        }
    }

    /// 未合并过的单格以自身身份为组号，无需额外登记。
    pub(crate) fn material_group(&self, id: BlockId) -> BlockId {
        self.material_groups.get(&id).copied().unwrap_or(id)
    }

    /// 只沿原组内部六面相邻的材料遍历，选区复制时可限制成员范围。
    fn component(&self, start: IVec3, include: impl Fn(IVec3) -> bool) -> HashSet<IVec3> {
        let Some(block) = self
            .blocks
            .get(&start)
            .filter(|b| b.kind.is_material() && !b.id.is_none())
        else {
            return HashSet::new();
        };
        let Some(&group) = self.material_groups.get(&block.id) else {
            return HashSet::from([start]);
        };
        crate::world::connected([start], |pos, visit| {
            for next in FACE_NORMALS.map(|d| pos + d) {
                if self
                    .blocks
                    .get(&next)
                    .is_some_and(|b| self.material_groups.get(&b.id) == Some(&group))
                    && include(next)
                {
                    visit(next);
                }
            }
        })
    }

    /// 从指定材料格获取同组连通成员。
    pub(crate) fn material_component(&self, start: IVec3) -> HashSet<IVec3> {
        self.component(start, |_| true)
    }

    /// 按选区内部的连通性记录需要随复制或移动保留的组。
    pub fn selected_material_groups(&self, selected: &HashSet<IVec3>) -> Vec<HashSet<IVec3>> {
        let mut seen = HashSet::new();
        let mut groups = Vec::new();
        for &pos in selected {
            if seen.contains(&pos)
                || !self
                    .blocks
                    .get(&pos)
                    .is_some_and(|b| self.material_groups.contains_key(&b.id))
            {
                continue;
            }
            let group = self.component(pos, |next| selected.contains(&next));
            seen.extend(group.iter().copied());
            if group.len() > 1 {
                groups.push(group);
            }
        }
        groups
    }

    /// 为一个连通分量分配统一代表，单格恢复为独立材料。
    fn assign_component(&mut self, positions: &HashSet<IVec3>) {
        let members = positions.iter().map(|pos| self.blocks[pos].id);
        let Some(rep) = members.clone().min() else {
            return;
        };
        let groups = Arc::make_mut(&mut self.material_groups);
        if positions.len() == 1 {
            groups.remove(&rep);
        } else {
            groups.extend(members.map(|id| (id, rep)));
        }
    }

    /// 复制或移动落地后仅恢复选区内的组，不与目标位置旁的材料合并。
    pub fn place_material_groups(&mut self, groups: &[HashSet<IVec3>]) {
        for group in groups {
            self.assign_component(group);
        }
        if !groups.is_empty() {
            self.invalidate_material_topology();
        }
    }

    /// 批量移除成员后从缺口六面出发，每个剩余分量只访问一次。
    pub fn detach_materials(&mut self, removed: impl IntoIterator<Item = (IVec3, BlockId)>) {
        let mut starts = HashSet::new();
        let mut changed = false;
        for (pos, id) in removed {
            let Some(&group) = self.material_groups.get(&id) else {
                continue;
            };
            changed = true;
            Arc::make_mut(&mut self.material_groups).remove(&id);
            for next in FACE_NORMALS.map(|d| pos + d) {
                if self
                    .blocks
                    .get(&next)
                    .is_some_and(|b| self.material_groups.get(&b.id) == Some(&group))
                {
                    starts.insert(next);
                }
            }
        }
        if !changed {
            return;
        }
        let mut visited = HashSet::new();
        for start in starts {
            if visited.contains(&start)
                || !self
                    .blocks
                    .get(&start)
                    .is_some_and(|b| self.material_groups.contains_key(&b.id))
            {
                continue;
            }
            let component = self.material_component(start);
            visited.extend(component.iter().copied());
            self.assign_component(&component);
        }
        self.invalidate_material_topology();
    }

    /// 同批接触先合并组号，再一次性更新成员，返回实际发生合并的接触位置。
    pub(crate) fn weld_pairs(
        &mut self,
        pairs: impl IntoIterator<Item = (IVec3, IVec3)>,
    ) -> Vec<(IVec3, IVec3)> {
        let mut parents = HashMap::new();
        let mut merged = Vec::new();
        for (a, b) in pairs {
            let (Some(left), Some(right)) = (self.blocks.get(&a), self.blocks.get(&b)) else {
                continue;
            };
            if left.id.is_none() || right.id.is_none() {
                continue;
            }
            let x = root(&mut parents, self.material_group(left.id));
            let y = root(&mut parents, self.material_group(right.id));
            if x == y
                || !left.kind.material_face_connectable(left.facing, b - a)
                || !right.kind.material_face_connectable(right.facing, a - b)
            {
                continue;
            }
            parents.insert(x.max(y), x.min(y));
            merged.push((a, b));
        }
        if !merged.is_empty() {
            let groups = Arc::make_mut(&mut self.material_groups);
            for rep in groups.values_mut() {
                *rep = root(&mut parents, *rep);
            }
            for &(a, b) in &merged {
                for pos in [a, b] {
                    let id = self.blocks[&pos].id;
                    groups.entry(id).or_insert_with(|| root(&mut parents, id));
                }
            }
            self.topology_revision = self.topology_revision.wrapping_add(1);
            self.invalidate_material_topology();
        }
        merged
    }

    /// 单对材料沿用批量合并的接触面规则。
    pub fn weld_materials(&mut self, a: IVec3, b: IVec3) -> bool {
        !self.weld_pairs([(a, b)]).is_empty()
    }
}
