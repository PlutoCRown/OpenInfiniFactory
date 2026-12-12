use super::{BlockKind, FACE_NORMALS, HashSet, IVec3, WorldBlocks};

/// 查询材料所属的六面连通分量。
pub fn material_structure(world: &WorldBlocks, start: IVec3) -> HashSet<IVec3> {
    world.material_component(start)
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
