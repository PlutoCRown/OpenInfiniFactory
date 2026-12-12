use super::{BlockId, BlockKind, FACE_NORMALS, HashMap, HashSet, IVec3, WorldBlocks};

/// 同一份世界快照的材料位置与焊缝，供重建、局部编辑和批量验收共用。
#[derive(Default)]
pub(in crate::simulation) struct MaterialGraph {
    positions: HashMap<BlockId, IVec3>,
    neighbors: HashMap<BlockId, Vec<BlockId>>,
}

impl MaterialGraph {
    /// 无焊缝时所有有效材料均为单格，不必扫描世界。
    pub(in crate::simulation) fn new(world: &WorldBlocks) -> Self {
        if world.material_welds.is_empty() {
            return Self::default();
        }
        Self::collect(world, |_| {})
    }

    /// 全量重建时顺便收集排序所需的起始格，避免对主层做第二次遍历。
    pub(super) fn collect(world: &WorldBlocks, mut start: impl FnMut(IVec3)) -> Self {
        let mut graph = Self::default();
        for weld in world.material_welds() {
            graph.neighbors.entry(weld.a).or_default().push(weld.b);
            graph.neighbors.entry(weld.b).or_default().push(weld.a);
        }
        for (&pos, block) in &world.blocks {
            if block.kind.is_material() {
                start(pos);
                if !block.id.is_none() && graph.neighbors.contains_key(&block.id) {
                    graph.positions.insert(block.id, pos);
                }
            }
        }
        graph
    }

    /// 仅返回另一端仍有有效材料的焊接邻居。
    pub(super) fn adjacent(&self, id: BlockId) -> impl Iterator<Item = IVec3> {
        self.neighbors
            .get(&id)
            .into_iter()
            .flatten()
            .filter_map(|other| self.positions.get(other).copied())
    }

    /// 按宿主身份找焊接邻居，已访问格直接作为成员集合并截断环形焊缝。
    pub(in crate::simulation) fn component(
        &self,
        world: &WorldBlocks,
        start: IVec3,
    ) -> HashSet<IVec3> {
        let Some(block) = world
            .blocks
            .get(&start)
            .filter(|b| b.kind.is_material() && !b.id.is_none())
        else {
            return HashSet::new();
        };
        if !self.neighbors.contains_key(&block.id) {
            return HashSet::from([start]);
        }
        crate::world::connected([start], |pos, visit| {
            for next in self.adjacent(world.blocks[&pos].id) {
                visit(next);
            }
        })
    }
}

/// 对单次查询即时创建材料连通索引。
pub fn material_structure(world: &WorldBlocks, start: IVec3) -> HashSet<IVec3> {
    MaterialGraph::new(world).component(world, start)
}

/// 从工厂格查询整个连通分量。
pub fn query_factory_structure(world: &WorldBlocks, pos: IVec3) -> Option<HashSet<IVec3>> {
    world
        .is_factory_at(pos)
        .then(|| factory_structure(world, pos))
}

/// 收集工厂连通成员，真实活塞头可作为连接桥
pub(super) fn factory_structure(world: &WorldBlocks, start: IVec3) -> HashSet<IVec3> {
    crate::world::connected([start], |pos, visit| {
        for offset in FACE_NORMALS {
            let neighbor = pos + offset;
            if !factory_faces_connect(world, pos, neighbor) {
                continue;
            }
            if world
                .blocks
                .get(&neighbor)
                .is_some_and(|block| block.kind == BlockKind::PusherHead)
            {
                for beyond in FACE_NORMALS.map(|offset| neighbor + offset) {
                    if world.is_factory_at(beyond) && factory_faces_connect(world, neighbor, beyond)
                    {
                        visit(beyond);
                    }
                }
            } else if world.is_factory_at(neighbor) {
                visit(neighbor);
            }
        }
    })
}

/// 工厂与场景的连接要求相邻两面均可连接，活塞头沿用连通桥语义
pub(super) fn factory_faces_connect(world: &WorldBlocks, from: IVec3, to: IVec3) -> bool {
    let Some(a) = world.blocks.get(&from) else {
        return false;
    };
    let Some(b) = world.blocks.get(&to) else {
        return false;
    };
    let normal = to - from;
    normal.abs().element_sum() == 1
        && (a.kind == BlockKind::PusherHead || a.kind.face_attachable(a.facing, normal))
        && (b.kind == BlockKind::PusherHead || b.kind.face_attachable(b.facing, -normal))
}
