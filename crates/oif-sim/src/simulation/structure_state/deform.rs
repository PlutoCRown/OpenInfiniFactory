use std::cell::LazyCell;

use super::{
    Arc, BlockId, BlockKind, DeformGroup, DeformNode, HashMap, IVec3, MovementRule, Structure,
    StructureId, StructureKind, StructureState, WorldBlocks, factory_faces_connect,
};

impl StructureState {
    /// 为单个工厂结构分配逻辑头并构建共轴 DeformGroup
    pub(crate) fn rebuild_deform_for(&mut self, world: &WorldBlocks, id: StructureId) {
        if let Some(structure) = self.structures.get_mut(&id)
            && structure.kind == StructureKind::Factory
        {
            structure.rebuild_deform(world);
        }
    }
}

impl Structure {
    /// 用当前工厂的成员重算变形动作，无推杆的结构无需构图。
    pub(super) fn rebuild_deform(&mut self, world: &WorldBlocks) {
        let mut head_of = HashMap::new();
        let mut facing_of = HashMap::new();
        let mut id_at = HashMap::new();
        for &pos in &self.positions {
            let Some(block) = world.blocks.get(&pos) else {
                continue;
            };
            id_at.insert(pos, block.id);
            if let Some(MovementRule::PoweredTranslate { source, .. }) =
                block.kind.movement_rule(block.facing)
            {
                head_of.insert(block.id, DeformNode::Head(block.id));
                facing_of.insert(block.id, source);
            }
        }
        if head_of.is_empty() {
            self.head_of.clear();
            self.deform_groups.clear();
            self.action_to_groups.clear();
            return;
        }
        // 连续索引直接承载无向边和可切断边，省去中间哈希邻接表。
        let mut graph_nodes: Vec<_> = id_at
            .values()
            .copied()
            .map(DeformNode::Block)
            .chain(head_of.values().copied())
            .collect();
        graph_nodes.sort_unstable();
        let node_indices: HashMap<_, _> = graph_nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (*node, index))
            .collect();
        let mut edges = vec![Vec::new(); graph_nodes.len()];
        let mut link = |a, b, cut: Option<usize>| {
            let (i, j) = (node_indices[&a], node_indices[&b]);
            edges[i].push((j, cut));
            edges[j].push((i, cut));
        };
        for (&pos, &block_id) in &id_at {
            let node = DeformNode::Block(block_id);
            for offset in [IVec3::X, IVec3::Y, IVec3::Z] {
                let neighbor = pos + offset;
                let Some(&other) = id_at.get(&neighbor) else {
                    continue;
                };
                if facing_of.get(&block_id) != Some(&offset)
                    && facing_of.get(&other) != Some(&-offset)
                    && factory_faces_connect(world, pos, neighbor)
                {
                    link(node, DeformNode::Block(other), None);
                }
            }
            let Some(&head) = head_of.get(&block_id) else {
                continue;
            };
            link(node, head, Some(node_indices[&node]));
            let forward = facing_of[&block_id];
            let mut front = pos + forward;
            while world
                .blocks
                .get(&front)
                .is_some_and(|b| b.kind == BlockKind::PusherHead)
            {
                front += forward;
            }
            if let Some(&other) = id_at.get(&front) {
                if facing_of.get(&other).is_some_and(|&dir| front + dir == pos) {
                    if block_id < other {
                        link(head, head_of[&other], None);
                    }
                } else {
                    link(head, DeformNode::Block(other), None);
                }
            }
        }
        let axis_of = |v: IVec3| {
            if v.x != 0 {
                0
            } else if v.z != 0 {
                1
            } else {
                2
            }
        };
        let mut bodies: Vec<BlockId> = head_of.keys().copied().collect();
        bodies.sort_by_key(|id| id.0);
        // 同轴切断和全切分量只在首次用到时计算，缺席的轴和无需回退的结构不做洪水遍历。
        let fixed_components = |axis: Option<u8>| {
            let mut component_of = vec![usize::MAX; graph_nodes.len()];
            let mut components: Vec<Arc<[DeformNode]>> = Vec::new();
            for start in 0..graph_nodes.len() {
                if component_of[start] != usize::MAX {
                    continue;
                }
                let component = components.len();
                let mut queue = vec![start];
                component_of[start] = component;
                let mut cursor = 0;
                while cursor < queue.len() {
                    let node = queue[cursor];
                    cursor += 1;
                    for &(next, cut_body) in &edges[node] {
                        if let Some(body_index) = cut_body {
                            let DeformNode::Block(body) = graph_nodes[body_index] else {
                                unreachable!()
                            };
                            if axis.is_none_or(|axis| axis_of(facing_of[&body]) == axis) {
                                continue;
                            }
                        }
                        if component_of[next] == usize::MAX {
                            component_of[next] = component;
                            queue.push(next);
                        }
                    }
                }
                queue.sort_unstable();
                components.push(
                    queue
                        .into_iter()
                        .map(|index| graph_nodes[index])
                        .collect::<Vec<_>>()
                        .into(),
                );
            }
            (component_of, components)
        };
        let axis_components: [_; 3] =
            std::array::from_fn(|axis| LazyCell::new(move || fixed_components(Some(axis as u8))));
        let all_cut_components = LazyCell::new(|| fixed_components(None));
        let fixed_nodes =
            |components: &(Vec<usize>, Vec<Arc<[DeformNode]>>), start: usize, forbidden: usize| {
                let component = components.0[start];
                (component != components.0[forbidden]).then(|| components.1[component].clone())
            };
        let mut seen = vec![0_u32; graph_nodes.len()];
        let mut generation = 0_u32;
        let mut queue = Vec::new();
        // 单杆切断仍依照原图传播，访问标记和队列在所有杆间复用。
        let mut single_cut_nodes =
            |start: usize, forbidden: usize, cut: usize| -> Option<Arc<[DeformNode]>> {
                generation += 1;
                queue.clear();
                queue.push(start);
                seen[start] = generation;
                let mut cursor = 0;
                while cursor < queue.len() {
                    let node = queue[cursor];
                    cursor += 1;
                    for &(next, cut_body) in &edges[node] {
                        if cut_body == Some(cut) {
                            continue;
                        }
                        if next == forbidden {
                            return None;
                        }
                        if seen[next] != generation {
                            seen[next] = generation;
                            queue.push(next);
                        }
                    }
                }
                Some(
                    graph_nodes
                        .iter()
                        .enumerate()
                        .filter_map(|(index, node)| (seen[index] == generation).then_some(*node))
                        .collect::<Vec<_>>()
                        .into(),
                )
            };

        // 同节点和同推动方向才合组，节点数组共享给候选、键和最终动作。
        let mut groups_by_key: HashMap<(Arc<[DeformNode]>, IVec3), DeformGroup> = HashMap::new();

        let mut candidate_sets = Vec::with_capacity(4);
        for body in bodies {
            let head = head_of[&body];
            let b_fwd = facing_of[&body];
            let axis = axis_of(b_fwd);
            let body_index = node_indices[&DeformNode::Block(body)];
            let head_index = node_indices[&head];
            for (forward, start, forbidden) in [
                (true, head_index, body_index),
                (false, body_index, head_index),
            ] {
                let initial = candidate_sets.len();
                for nodes in [
                    single_cut_nodes(start, forbidden, body_index),
                    fixed_nodes(&axis_components[axis as usize], start, forbidden),
                ]
                .into_iter()
                .flatten()
                {
                    candidate_sets.push((forward, nodes));
                }
                // 仅缺侧时使用全切分量，两侧都必须有候选。
                if initial == candidate_sets.len() {
                    let Some(nodes) = fixed_nodes(&all_cut_components, start, forbidden) else {
                        candidate_sets.clear();
                        break;
                    };
                    candidate_sets.push((forward, nodes));
                }
            }
            for (forward, nodes) in candidate_sets.drain(..) {
                let dir = if forward { b_fwd } else { -b_fwd };
                let group = groups_by_key
                    .entry((nodes.clone(), dir))
                    .or_insert_with(|| DeformGroup {
                        actions: Vec::new(),
                        nodes,
                    });
                if !group.actions.contains(&(body, forward)) {
                    group.actions.push((body, forward));
                }
            }
        }

        let mut groups: Vec<_> = groups_by_key.into_iter().collect();
        groups.sort_by(|((a, da), _), ((b, db), _)| {
            a.cmp(b).then_with(|| da.to_array().cmp(&db.to_array()))
        });
        let mut deform_groups: Vec<DeformGroup> = Vec::new();
        let mut action_to_groups: HashMap<(BlockId, bool), Vec<u32>> = HashMap::new();
        for (_, mut group) in groups {
            group.actions.sort_by_key(|(id, fwd)| (id.0, !*fwd));
            let index = deform_groups.len() as u32;
            for action in &group.actions {
                action_to_groups.entry(*action).or_default().push(index);
            }
            deform_groups.push(group);
        }
        for indices in action_to_groups.values_mut() {
            indices.sort_by_key(|idx| deform_groups[*idx as usize].nodes.len());
            indices.dedup();
        }

        self.head_of = head_of;
        self.deform_groups = deform_groups;
        self.action_to_groups = action_to_groups;
    }
}
