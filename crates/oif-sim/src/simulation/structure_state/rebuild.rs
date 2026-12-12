use super::{
    AcceptorStructure, FACE_NORMALS, GravitySupportContact, GridBounds, HashMap, HashSet, IVec3,
    Structure, StructureId, StructureKind, StructureState, WorldBlocks, factory_faces_connect,
    factory_structure,
};

/// 成员身份一致时同时继承旧结构编号和支撑记录。
type MaterialHistory = HashMap<Vec<u64>, (StructureId, Vec<GravitySupportContact>)>;

/// 对材料成员身份排序，使重建后的结构可以沿用先前的编号和支撑。
fn member_key(world: &WorldBlocks, positions: &HashSet<IVec3>) -> Vec<u64> {
    let mut ids: Vec<_> = positions
        .iter()
        .filter_map(|pos| world.blocks.get(pos).map(|block| block.id.0))
        .collect();
    ids.sort_unstable();
    ids
}

impl StructureState {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn clear_turn_marks(&mut self) {
        self.held_blocks.clear();
        self.held_heads.clear();
        self.moving_structures.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.structure_by_pos.is_empty()
    }

    fn alloc_id(&mut self) -> StructureId {
        self.next_structure_id += 1;
        StructureId(self.next_structure_id)
    }

    /// 游戏运行时重建结构，推杆 deform 延迟到结构首次实际动作
    pub fn rebuild_for_runtime(&mut self, world: &WorldBlocks) {
        *self = Self::default();
        self.append_factory_structures(world);
        self.append_acceptor_structures(world);
        self.append_material_structures(world, MaterialHistory::new());
    }

    /// 开局轻量：已有工厂缓存则只刷新材料/验收口；否则全量重建
    pub fn refresh_for_simulation_start(&mut self, world: &WorldBlocks) {
        self.clear_turn_marks();
        if !self
            .structures
            .values()
            .any(|structure| structure.kind == StructureKind::Factory)
        {
            self.rebuild_for_runtime(world);
            return;
        }
        self.acceptor_structures.clear();
        self.append_acceptor_structures(world);
        self.refresh_material_structures(world);
    }

    pub fn acceptor_structures(&self) -> &[AcceptorStructure] {
        &self.acceptor_structures
    }

    pub fn increment_acceptor_count(&mut self, index: usize) {
        if let Some(structure) = self.acceptor_structures.get_mut(index) {
            structure.count = structure.count.saturating_add(1);
        }
    }

    /// 调试：仅重建工厂连通与 deform
    pub fn rebuild_factory_for_debug(&mut self, world: &WorldBlocks) {
        self.retain_factory_only();
        self.append_factory_structures(world);
        for structure in self.structures.values_mut() {
            structure.rebuild_deform(world);
        }
    }

    /// 只在材料成员或连接变化时重建，保持静止/整体移动结构的运行历史
    pub fn refresh_material_structures(&mut self, world: &WorldBlocks) {
        if self
            .material_topology
            .as_ref()
            .is_some_and(|revision| std::sync::Arc::ptr_eq(revision, &world.material_topology))
        {
            return;
        }
        let mut history = MaterialHistory::new();
        for (&id, structure) in &mut self.structures {
            if structure.kind == StructureKind::Material {
                history.insert(
                    member_key(world, &structure.positions),
                    (id, std::mem::take(&mut structure.gravity_support)),
                );
            }
        }
        self.retain_factory_only();
        self.append_material_structures(world, history);
    }

    /// 编辑变更：只拆/重建触及的材料连通，避免整图材料洪水
    fn apply_material_edit(&mut self, world: &WorldBlocks, changed: &HashSet<IVec3>) {
        // 工厂或场景的独立编辑不必扫描材料分组，删除格仍需核对编辑前的结构。
        if changed.iter().all(|&pos| {
            !world.is_material_at(pos) && self.kind_at(pos) != Some(StructureKind::Material)
        }) {
            self.material_topology = Some(world.material_topology.clone());
            return;
        }
        let mut seeds = changed.clone();
        for &pos in changed {
            if world.is_material_at(pos) {
                let group = world.material_group(world.blocks[&pos].id);
                seeds.extend(
                    FACE_NORMALS
                        .map(|offset| pos + offset)
                        .into_iter()
                        .filter(|p| {
                            world.blocks.get(p).is_some_and(|b| {
                                b.kind.is_material() && world.material_group(b.id) == group
                            })
                        }),
                );
            }
        }
        // 删除的格子仍须参与旧结构的失效计算，但不能作为新结构起点。
        let stale_ids: HashSet<_> = seeds
            .iter()
            .filter_map(|&pos| {
                let structure = self.structure(pos)?;
                (structure.kind == StructureKind::Material).then_some(structure.id)
            })
            .collect();
        seeds.retain(|&pos| world.is_material_at(pos));

        let mut history = MaterialHistory::new();
        for id in stale_ids {
            let Some(structure) = self.structures.remove(&id) else {
                continue;
            };
            let members = member_key(world, &structure.positions);
            if !members.is_empty() {
                history.insert(members, (id, structure.gravity_support));
            }
            for pos in &structure.positions {
                self.structure_by_pos.remove(pos);
                if world.is_material_at(*pos) {
                    seeds.insert(*pos);
                }
            }
        }

        self.append_material_at_starts(world, seeds.into_iter().collect(), history);
    }

    /// 清除旧材料分量并恢复工厂位置索引。
    fn retain_factory_only(&mut self) {
        self.material_topology = None;
        self.structures
            .retain(|_, structure| structure.kind == StructureKind::Factory);
        self.structure_by_pos.clear();
        for (id, structure) in &self.structures {
            for pos in &structure.positions {
                self.structure_by_pos.insert(*pos, *id);
            }
        }
    }

    /// 从主层选取工厂种子，完成连通分组后更新所有工厂锚定。
    fn append_factory_structures(&mut self, world: &WorldBlocks) {
        let starts = world
            .blocks
            .iter()
            .filter_map(|(&pos, block)| block.kind.is_factory().then_some(pos));
        self.append_connected_factory_structures(world, starts);
        for structure in self.structures.values_mut() {
            refresh_factory_anchors(world, structure);
        }
    }

    /// 从世界中恢复验收目标，重置当前模拟的计数。
    fn append_acceptor_structures(&mut self, world: &WorldBlocks) {
        for stored in &world.acceptor_structures {
            self.acceptor_structures.push(AcceptorStructure {
                id: stored.id,
                positions: stored.positions.iter().copied().collect(),
                count: 0,
            });
        }
    }

    /// 索引材料身份的同时收集所有重建起点。
    fn append_material_structures(&mut self, world: &WorldBlocks, history: MaterialHistory) {
        let mut starts = Vec::with_capacity(world.material_count);
        starts.extend(
            world
                .blocks
                .iter()
                .filter_map(|(&pos, b)| b.kind.is_material().then_some(pos)),
        );
        self.append_material_at_starts(world, starts, history);
    }

    /// 全量和局部重建均按同一坐标顺序分配结构身份。
    fn append_material_at_starts(
        &mut self,
        world: &WorldBlocks,
        mut starts: Vec<IVec3>,
        mut history: MaterialHistory,
    ) {
        // 组归属已在合并和缺口处分好，重建索引时无需再遍历六面。
        let mut members = HashMap::<_, HashSet<_>>::new();
        for &pos in &starts {
            let block = world.blocks[&pos];
            if let Some(&rep) = world.material_groups().get(&block.id) {
                members.entry(rep).or_default().insert(pos);
            }
        }
        starts.sort_by_key(|pos| (pos.x, pos.y, pos.z));
        for start in starts {
            if self.structure_by_pos.contains_key(&start) {
                continue;
            }
            let positions = members
                .remove(&world.material_group(world.blocks[&start].id))
                .unwrap_or_else(|| HashSet::from([start]));
            let previous = if history.is_empty() {
                None
            } else {
                history.remove(&member_key(world, &positions))
            };
            let (id, support) = previous.unwrap_or_else(|| (self.alloc_id(), Vec::new()));
            self.index_component(world, id, StructureKind::Material, positions, support);
        }
        self.material_topology = Some(world.material_topology.clone());
    }

    /// 新建材料或工厂结构，同时刷新位置索引、身份映射与包围盒。
    fn index_component(
        &mut self,
        world: &WorldBlocks,
        id: StructureId,
        kind: StructureKind,
        positions: HashSet<IVec3>,
        gravity_support: Vec<GravitySupportContact>,
    ) {
        self.structure_by_pos
            .extend(positions.iter().map(|&pos| (pos, id)));
        self.structures.insert(
            id,
            Structure {
                id,
                kind,
                bounds: GridBounds::from_positions(&positions),
                positions_by_id: positions
                    .iter()
                    .filter_map(|pos| world.blocks.get(pos).map(|block| (block.id, *pos)))
                    .collect(),
                positions,
                gravity_support,
                head_of: HashMap::new(),
                deform_groups: Vec::new(),
                action_to_groups: HashMap::new(),
                anchored_members: HashSet::new(),
            },
        );
    }

    /// 按稳定顺序从尚未登记的格子扩展工厂分量。
    fn append_connected_factory_structures(
        &mut self,
        world: &WorldBlocks,
        starts: impl IntoIterator<Item = IVec3>,
    ) {
        let mut starts: Vec<IVec3> = starts
            .into_iter()
            .filter(|pos| !self.structure_by_pos.contains_key(pos))
            .collect();
        starts.sort_by_key(|pos| (pos.x, pos.y, pos.z));

        for start in starts {
            if self.structure_by_pos.contains_key(&start) {
                continue;
            }

            let positions = factory_structure(world, start);
            let id = self.alloc_id();
            self.index_component(world, id, StructureKind::Factory, positions, Vec::new());
        }
    }

    /// 编辑变更：局部合并/拆分工厂连通并重算受影响 deform
    pub fn apply_factory_edit(&mut self, world: &WorldBlocks, changed: &HashSet<IVec3>) {
        if changed.is_empty() {
            return;
        }

        let mut seed_positions = changed.clone();
        let mut stale_ids = HashSet::new();
        for &pos in changed {
            for candidate in std::iter::once(pos).chain(FACE_NORMALS.map(|d| pos + d)) {
                if let Some(s) = self.structure(candidate)
                    && s.kind == StructureKind::Factory
                {
                    stale_ids.insert(s.id);
                }
            }
        }
        for id in stale_ids {
            if let Some(structure) = self.structures.remove(&id) {
                for pos in structure.positions {
                    self.structure_by_pos.remove(&pos);
                    seed_positions.insert(pos);
                }
            }
        }
        let first_new = self.next_structure_id + 1;
        let starts = seed_positions
            .into_iter()
            .filter(|&pos| world.is_factory_at(pos));
        self.append_connected_factory_structures(world, starts);
        for id in first_new..=self.next_structure_id {
            if let Some(structure) = self.structures.get_mut(&StructureId(id)) {
                refresh_factory_anchors(world, structure);
            }
        }
        self.apply_material_edit(world, changed);
    }
}

/// 记录通过双方可连接面固定到场景的成员，不跨独立结构传播。
fn refresh_factory_anchors(world: &WorldBlocks, structure: &mut Structure) {
    structure.anchored_members = structure
        .positions
        .iter()
        .copied()
        .filter(|&pos| {
            FACE_NORMALS.into_iter().any(|offset| {
                let neighbor = pos + offset;
                world.is_scene_at(neighbor) && factory_faces_connect(world, pos, neighbor)
            })
        })
        .collect();
}
