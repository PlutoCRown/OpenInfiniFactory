use super::{
    DeformNode, DeformSides, GridBounds, HashSet, IVec3, Structure, StructureId, StructureKind,
    StructureState, WorldBlocks, collect_gravity_support,
};

impl StructureState {
    pub fn structure_ids(&self) -> impl Iterator<Item = StructureId> + '_ {
        self.structures.keys().copied()
    }

    /// 查询格子所属的结构 ID
    pub fn id_at(&self, pos: IVec3) -> Option<StructureId> {
        self.structure_by_pos.get(&pos).copied()
    }

    /// 查询活塞某方向 deform 候选（按节点数升序）；返回结构与组下标列表
    pub fn deform_action_groups(
        &self,
        world: &WorldBlocks,
        pusher_pos: IVec3,
        forward: bool,
    ) -> Option<(&Structure, &[u32])> {
        let seed = self.structure(pusher_pos)?;
        if seed.kind != StructureKind::Factory {
            return None;
        }
        let block = world.blocks.get(&pusher_pos)?;
        let indices = seed.action_to_groups.get(&(block.id, forward))?;
        if indices.is_empty() {
            return None;
        }
        Some((seed, indices.as_slice()))
    }

    /// 首选（节点最少）deform 动作
    pub fn deform_action(
        &self,
        world: &WorldBlocks,
        pusher_pos: IVec3,
        forward: bool,
    ) -> Option<(&Structure, u32, &[DeformNode])> {
        let (seed, indices) = self.deform_action_groups(world, pusher_pos, forward)?;
        let idx = *indices.first()?;
        let nodes = seed.deform_groups.get(idx as usize)?.nodes.as_ref();
        Some((seed, idx, nodes))
    }

    /// 由首选 DeformGroup 解析正/反推格点两侧
    pub fn deform_sides(&self, world: &WorldBlocks, pusher_pos: IVec3) -> Option<DeformSides> {
        let (seed, _, target_nodes) = self.deform_action(world, pusher_pos, true)?;
        let (_, _, actor_nodes) = self.deform_action(world, pusher_pos, false)?;

        let target_side = self.nodes_to_positions(world, seed, target_nodes);
        let actor_side = self.nodes_to_positions(world, seed, actor_nodes);
        let separated = !target_side.is_empty()
            && !actor_side.is_empty()
            && target_side.is_disjoint(&actor_side);
        let actor_anchored = seed.contains_anchored_members(&actor_side);
        let target_anchored = seed.contains_anchored_members(&target_side);
        Some(DeformSides {
            separated,
            actor_side,
            target_side,
            actor_anchored,
            target_anchored,
        })
    }

    /// 逻辑头以外的实体格；头占格由运动阶段 claimed_heads 处理
    pub fn nodes_to_positions(
        &self,
        world: &WorldBlocks,
        structure: &Structure,
        nodes: &[DeformNode],
    ) -> HashSet<IVec3> {
        nodes
            .iter()
            .filter_map(|node| {
                let DeformNode::Block(id) = node else {
                    return None;
                };
                let pos = *structure.positions_by_id.get(id)?;
                world
                    .blocks
                    .get(&pos)
                    .is_some_and(|block| block.id == *id)
                    .then_some(pos)
            })
            .collect()
    }

    /// 仅判断候选是否带真实成员，首个命中即停止，避免构造整组格点。
    pub(crate) fn nodes_have_positions(
        &self,
        world: &WorldBlocks,
        structure: &Structure,
        nodes: &[DeformNode],
    ) -> bool {
        nodes.iter().any(|node| {
            let DeformNode::Block(id) = node else {
                return false;
            };
            structure
                .positions_by_id
                .get(id)
                .and_then(|pos| world.blocks.get(pos))
                .is_some_and(|block| block.id == *id)
        })
    }

    /// 分别检查真实方块与逻辑头是否已被本回合先手动作占用。
    pub(crate) fn node_is_held(&self, node: DeformNode) -> bool {
        match node {
            DeformNode::Block(id) => self.held_blocks.contains(&id),
            DeformNode::Head(body) => self.held_heads.contains(&body),
        }
    }

    /// 将变形节点按类型登记，防止逻辑头误占用后来生成的材料身份。
    pub(crate) fn hold_nodes(&mut self, nodes: impl IntoIterator<Item = DeformNode>) {
        for node in nodes {
            match node {
                DeformNode::Block(id) => {
                    self.held_blocks.insert(id);
                }
                DeformNode::Head(body) => {
                    self.held_heads.insert(body);
                }
            }
        }
    }

    pub fn get(&self, id: StructureId) -> Option<&Structure> {
        self.structures.get(&id)
    }

    pub fn structure_positions(&self, id: StructureId) -> Option<&HashSet<IVec3>> {
        self.structures
            .get(&id)
            .map(|structure| &structure.positions)
    }

    pub fn gravity_support_valid(
        &self,
        id: StructureId,
        world: &WorldBlocks,
        hard_pusher_head_occupancy: &HashSet<IVec3>,
    ) -> bool {
        let Some(structure) = self.structures.get(&id) else {
            return false;
        };
        let contacts = &structure.gravity_support;
        // 场景或锚定结构的支撑可跨回合生效，未锚定的支撑结构下回合可能移动
        !contacts.is_empty()
            && contacts.iter().any(|(member, dir)| {
                structure.positions.contains(member) && {
                    let support = *member + *dir;
                    support.y >= 0
                        && !structure.positions.contains(&support)
                        && (!world.can_move_into_yielding_fragile(support)
                            || hard_pusher_head_occupancy.contains(&support))
                        && (world.is_scene_at(support)
                            || self.structure(support).is_some_and(|s| {
                                s.kind == StructureKind::Factory && s.is_anchored()
                            }))
                }
            })
    }

    pub fn record_gravity_support(
        &mut self,
        id: StructureId,
        world: &WorldBlocks,
        hard_pusher_head_occupancy: &HashSet<IVec3>,
    ) {
        let Some(structure) = self.structures.get_mut(&id) else {
            return;
        };
        structure.gravity_support =
            collect_gravity_support(world, &structure.positions, hard_pusher_head_occupancy);
    }

    /// 记录成员下方第一个场景或锚定结构提供的稳定支撑
    pub fn try_record_stable_gravity_support(
        &mut self,
        id: StructureId,
        world: &WorldBlocks,
        hard_pusher_head_occupancy: &HashSet<IVec3>,
    ) -> bool {
        let positions: Vec<IVec3> = {
            let Some(structure) = self.structures.get(&id) else {
                return false;
            };
            structure.positions.iter().copied().collect()
        };
        let mut contact = None;
        for pos in positions {
            let below = pos + IVec3::NEG_Y;
            if below.y < 0 {
                continue;
            }
            if self.structure_by_pos.get(&below) == Some(&id) {
                continue;
            }
            if world.can_move_into_yielding_fragile(below)
                && !hard_pusher_head_occupancy.contains(&below)
            {
                continue;
            }
            let stable = world.is_scene_at(below)
                || self
                    .structure(below)
                    .is_some_and(|s| s.kind == StructureKind::Factory && s.is_anchored());
            if stable {
                contact = Some((pos, IVec3::NEG_Y));
                break;
            }
        }
        let Some(contact) = contact else {
            return false;
        };
        if let Some(structure) = self.structures.get_mut(&id) {
            structure.gravity_support = vec![contact];
        }
        true
    }

    pub fn clear_gravity_support(&mut self, id: StructureId) {
        if let Some(structure) = self.structures.get_mut(&id) {
            structure.gravity_support.clear();
        }
    }

    /// 原子提交平移：世界占格、结构位置、支撑和包围盒由同一入口维护
    pub fn translate(
        &mut self,
        world: &mut WorldBlocks,
        positions: &HashSet<IVec3>,
        offset: IVec3,
    ) {
        let was_synced = self
            .material_topology
            .as_ref()
            .is_some_and(|revision| std::sync::Arc::ptr_eq(revision, &world.material_topology));
        let moves = positions
            .iter()
            .filter_map(|pos| {
                world
                    .blocks
                    .get(pos)
                    .copied()
                    .map(|block| (*pos, *pos + offset, block))
            })
            .collect();
        world.relocate_blocks(moves);
        self.remap_structure_members(positions, |pos| pos + offset);
        if was_synced {
            self.material_topology = Some(world.material_topology.clone());
        }
    }

    /// 按原结构归属原子更新运动成员，平移和旋转共享索引维护
    pub(crate) fn remap_structure_members(
        &mut self,
        positions: &HashSet<IVec3>,
        target_of: impl Fn(IVec3) -> IVec3,
    ) -> HashSet<StructureId> {
        let changed_ids: HashSet<_> = positions
            .iter()
            .filter_map(|pos| self.structure_by_pos.get(pos).copied())
            .collect();
        // 先清掉所有受影响结构的旧索引，避免新位置与其它结构旧位置重叠。
        for id in &changed_ids {
            let Some(structure) = self.structures.get(id) else {
                continue;
            };
            for pos in &structure.positions {
                self.structure_by_pos.remove(pos);
            }
        }
        for &id in &changed_ids {
            let Some(structure) = self.structures.get_mut(&id) else {
                continue;
            };
            for pos in structure.positions_by_id.values_mut() {
                if positions.contains(pos) {
                    *pos = target_of(*pos);
                }
            }
            structure.positions = structure
                .positions
                .iter()
                .map(|pos| {
                    if positions.contains(pos) {
                        target_of(*pos)
                    } else {
                        *pos
                    }
                })
                .collect();
            structure.bounds = GridBounds::from_positions(&structure.positions);
            for (member, _dir) in &mut structure.gravity_support {
                if positions.contains(member) {
                    *member = target_of(*member);
                }
            }
            structure.anchored_members = structure
                .anchored_members
                .iter()
                .map(|pos| {
                    if positions.contains(pos) {
                        target_of(*pos)
                    } else {
                        *pos
                    }
                })
                .collect();
            for pos in &structure.positions {
                self.structure_by_pos.insert(*pos, id);
            }
        }
        changed_ids
    }

    pub fn replace_structure_positions(
        &mut self,
        world: &WorldBlocks,
        old_positions: &HashSet<IVec3>,
        new_positions: HashSet<IVec3>,
    ) {
        let Some(&id) = old_positions
            .iter()
            .find_map(|pos| self.structure_by_pos.get(pos))
        else {
            return;
        };
        for pos in old_positions {
            self.structure_by_pos.remove(pos);
        }
        let Some(structure) = self.structures.get_mut(&id) else {
            return;
        };
        structure.bounds = GridBounds::from_positions(&new_positions);
        structure.positions_by_id = new_positions
            .iter()
            .filter_map(|pos| world.blocks.get(pos).map(|block| (block.id, *pos)))
            .collect();
        structure.positions = new_positions;
        structure.gravity_support.clear();
        for pos in &structure.positions {
            self.structure_by_pos.insert(*pos, id);
        }
        self.rebuild_deform_for(world, id);
    }

    pub fn kind_at(&self, pos: IVec3) -> Option<StructureKind> {
        Some(self.structure(pos)?.kind)
    }

    pub fn structure_contains(&self, pos: IVec3, candidate: IVec3) -> bool {
        self.structure(pos)
            .is_some_and(|structure| structure.positions.contains(&candidate))
    }

    /// 从低到高列出未锚定结构，重力支撑与碰撞由运动阶段判断
    pub fn gravity_structure_ids(&self) -> Vec<StructureId> {
        let mut ids: Vec<StructureId> = self
            .structures
            .iter()
            .filter(|(_, structure)| !structure.is_anchored())
            .map(|(id, _)| *id)
            .collect();
        ids.sort_by_key(|id| {
            self.structures
                .get(id)
                .and_then(|structure| structure.positions.iter().map(|pos| pos.y).min())
                .unwrap_or(0)
        });
        ids
    }

    fn structure(&self, pos: IVec3) -> Option<&Structure> {
        self.structure_by_pos
            .get(&pos)
            .and_then(|id| self.structures.get(id))
    }
}
