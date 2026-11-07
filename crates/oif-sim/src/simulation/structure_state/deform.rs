use super::{
    Arc, BlockId, BlockKind, DeformGroup, DeformNode, HashMap, HashSet, IVec3, MovementRule,
    StructureId, StructureKind, StructureState, WorldBlocks, bpos_facing_toward,
    factory_faces_connect, signal_offsets,
};

impl StructureState {
    /// 为单个工厂结构分配逻辑头并构建共轴 DeformGroup
    pub(crate) fn rebuild_deform_for(&mut self, world: &WorldBlocks, id: StructureId) {
        let Some(structure) = self.structures.get(&id) else {
            return;
        };
        if structure.kind != StructureKind::Factory {
            return;
        }
        let positions = structure.positions.clone();

        // body → head；逻辑头由宿主身份确定，不向真实方块编号域分配数字
        let mut head_of: HashMap<BlockId, DeformNode> = HashMap::new();
        let mut body_pos: HashMap<BlockId, IVec3> = HashMap::new();
        let mut facing_of: HashMap<BlockId, IVec3> = HashMap::new();

        for &pos in &positions {
            let Some(block) = world.blocks.get(&pos) else {
                continue;
            };
            let Some(MovementRule::PoweredTranslate { source, .. }) =
                block.kind.movement_rule(block.facing)
            else {
                continue;
            };
            let head_id = DeformNode::Head(block.id);
            head_of.insert(block.id, head_id);
            body_pos.insert(block.id, pos);
            facing_of.insert(block.id, source);
        }

        // 无向邻接 + 有向 body→head
        let mut undirected: HashMap<DeformNode, HashSet<DeformNode>> = HashMap::new();
        let link_u =
            |adj: &mut HashMap<DeformNode, HashSet<DeformNode>>, a: DeformNode, b: DeformNode| {
                adj.entry(a).or_default().insert(b);
                adj.entry(b).or_default().insert(a);
            };

        let id_at: HashMap<IVec3, BlockId> = positions
            .iter()
            .filter_map(|pos| world.blocks.get(pos).map(|b| (*pos, b.id)))
            .collect();

        for (&body, &head) in &head_of {
            let Some(&bpos) = body_pos.get(&body) else {
                continue;
            };
            let Some(&forward) = facing_of.get(&body) else {
                continue;
            };
            // 体—头仅有向；头接到正面（贴脸对向则头—头，避免绕回本体）
            let mut front = bpos + forward;
            while world
                .blocks
                .get(&front)
                .is_some_and(|b| b.kind == BlockKind::PusherHead)
            {
                front += forward;
            }
            if let Some(front_block) = world.blocks.get(&front) {
                let face_to_face = matches!(
                    front_block.kind.movement_rule(front_block.facing),
                    Some(MovementRule::PoweredTranslate { source, .. })
                        if bpos_facing_toward(front, source, bpos)
                );
                if face_to_face {
                    if let Some(&other_head) = head_of.get(&front_block.id) {
                        link_u(&mut undirected, head, other_head);
                    }
                } else if let Some(&front_id) = id_at.get(&front) {
                    link_u(&mut undirected, head, DeformNode::Block(front_id));
                }
            }
        }

        for &pos in &positions {
            let Some(&block_id) = id_at.get(&pos) else {
                continue;
            };
            let Some(block) = world.blocks.get(&pos) else {
                continue;
            };
            let forward_opt = matches!(
                block.kind.movement_rule(block.facing),
                Some(MovementRule::PoweredTranslate { .. })
            )
            .then(|| block.facing.forward_ivec3());

            for offset in signal_offsets() {
                if forward_opt == Some(offset) {
                    continue; // 正面只经头连
                }
                let neighbor = pos + offset;
                let Some(&neighbor_id) = id_at.get(&neighbor) else {
                    continue;
                };
                if !factory_faces_connect(world, pos, neighbor) {
                    continue;
                }
                // 邻块若是朝向本格的推杆，已有「邻体→头→本格」，不再加体—体边
                let neighbor_faces_here = world.blocks.get(&neighbor).is_some_and(|b| {
                    matches!(
                        b.kind.movement_rule(b.facing),
                        Some(MovementRule::PoweredTranslate { source, .. })
                            if bpos_facing_toward(neighbor, source, pos)
                    )
                });
                if neighbor_faces_here {
                    continue;
                }
                link_u(
                    &mut undirected,
                    DeformNode::Block(block_id),
                    DeformNode::Block(neighbor_id),
                );
            }
        }

        // 推杆轴向：东西 / 南北 / 上下（同轴才共组；横切枚举也只对同轴同伴）
        let axis_of = |fwd: IVec3| -> u8 {
            if fwd.x != 0 {
                0
            } else if fwd.z != 0 {
                1
            } else {
                2
            }
        };

        // 把图压成连续索引，遍历热路径不再反复哈希节点或分配邻接集合。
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
        let mut edges: Vec<Vec<(usize, Option<usize>)>> = vec![Vec::new(); graph_nodes.len()];
        for (node, neighbors) in &undirected {
            let from = node_indices[node];
            for neighbor in neighbors {
                edges[from].push((node_indices[neighbor], None));
            }
        }
        for (&body, &head) in &head_of {
            let from = node_indices[&DeformNode::Block(body)];
            let to = node_indices[&head];
            edges[from].push((to, Some(from)));
            edges[to].push((from, Some(from)));
        }

        let mut bodies: Vec<BlockId> = head_of.keys().copied().collect();
        bodies.sort_by_key(|id| id.0);
        // 全部同轴切断和全部无向切断的分量固定，整次构图各计算一次即可。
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
            std::array::from_fn(|axis| fixed_components(Some(axis as u8)));
        let all_cut_components = fixed_components(None);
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

        for &body in &bodies {
            let Some(&head) = head_of.get(&body) else {
                continue;
            };
            let Some(&b_fwd) = facing_of.get(&body) else {
                continue;
            };
            let axis = axis_of(b_fwd);
            let body_index = node_indices[&DeformNode::Block(body)];
            let head_index = node_indices[&head];
            let mut candidate_sets: Vec<(bool, Arc<[DeformNode]>)> = Vec::new();
            for (forward, start, forbidden) in [
                (true, head_index, body_index),
                (false, body_index, head_index),
            ] {
                if let Some(nodes) = single_cut_nodes(start, forbidden, body_index) {
                    candidate_sets.push((forward, nodes));
                }
                if let Some(nodes) = fixed_nodes(&axis_components[axis as usize], start, forbidden)
                {
                    candidate_sets.push((forward, nodes));
                }
            }
            // 正反缺侧时只走全部切断的无向图，保留原有对向环候选规则。
            let any_fwd = candidate_sets.iter().any(|(f, _)| *f);
            let any_rev = candidate_sets.iter().any(|(f, _)| !*f);
            for (forward, missing, start, forbidden) in [
                (true, !any_fwd, head_index, body_index),
                (false, !any_rev, body_index, head_index),
            ] {
                if missing {
                    if let Some(nodes) = fixed_nodes(&all_cut_components, start, forbidden) {
                        candidate_sets.push((forward, nodes));
                    }
                }
            }

            // 正反仍缺一侧则整杆丢弃
            let any_fwd = candidate_sets.iter().any(|(f, _)| *f);
            let any_rev = candidate_sets.iter().any(|(f, _)| !*f);
            if !any_fwd || !any_rev {
                continue;
            }

            for (forward, nodes) in candidate_sets {
                let move_dir = if forward { b_fwd } else { -b_fwd };
                let key = (nodes.clone(), move_dir);
                if let Some(group) = groups_by_key.get_mut(&key) {
                    if !group.actions.contains(&(body, forward)) {
                        group.actions.push((body, forward));
                    }
                } else {
                    groups_by_key.insert(
                        key,
                        DeformGroup {
                            actions: vec![(body, forward)],
                            nodes,
                        },
                    );
                }
            }
        }

        let mut keys: Vec<_> = groups_by_key.keys().cloned().collect();
        keys.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.x.cmp(&b.1.x))
                .then_with(|| a.1.y.cmp(&b.1.y))
                .then_with(|| a.1.z.cmp(&b.1.z))
        });
        let mut deform_groups: Vec<DeformGroup> = Vec::new();
        let mut action_to_groups: HashMap<(BlockId, bool), Vec<u32>> = HashMap::new();
        for key in keys {
            let Some(mut group) = groups_by_key.remove(&key) else {
                continue;
            };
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

        if let Some(structure) = self.structures.get_mut(&id) {
            structure.head_of = head_of;
            structure.deform_groups = deform_groups;
            structure.action_to_groups = action_to_groups;
        }
    }
}
