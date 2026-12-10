use super::{
    BlockData, BlockId, BlockKind, HashMap, IVec3, MovementRule, PusherMotion, PusherState,
    PusherStateEntry, WorldBlocks,
};

impl PusherState {
    /// 按当前杆头和前方工厂格初始化伸出及粘连状态。
    pub fn rebuild_from_world(world: &WorldBlocks) -> Self {
        let mut state = Self::default();
        for (&pos, block) in &world.blocks {
            if let Some(MovementRule::PoweredTranslate { source, .. }) =
                block.kind.movement_rule(block.facing)
            {
                let head = pos + source;
                state.entries.insert(
                    block.id,
                    PusherStateEntry {
                        extended: world
                            .blocks
                            .get(&head)
                            .is_some_and(|b| b.kind == BlockKind::PusherHead),
                        bound_front: world.is_factory_at(head),
                    },
                );
            }
        }
        state
    }

    /// 清空运行中的活塞记录。
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 查询当前伸出状态，未登记时视为收回。
    pub(super) fn extended(&self, id: BlockId) -> bool {
        self.entries.get(&id).is_some_and(|entry| entry.extended)
    }

    /// 直接补齐持续姿态，已执行的伸缩动画具有优先权。
    pub(in crate::simulation) fn fill_sustained_animations(
        &self,
        world: &WorldBlocks,
        poses: &mut HashMap<IVec3, PusherMotion>,
    ) {
        if !self.entries.values().any(|entry| entry.extended) {
            return;
        }
        for (&pos, block) in &world.blocks {
            if self.extended(block.id) {
                poses.entry(pos).or_insert(PusherMotion {
                    from_extension: 1.0,
                    to_extension: 1.0,
                });
            }
        }
    }

    /// 该格若为已伸出推杆头，返回其本体坐标
    pub(in crate::simulation) fn body_at_extended_head(
        world: &WorldBlocks,
        head: IVec3,
    ) -> Option<IVec3> {
        let head_block = world.blocks.get(&head)?;
        if head_block.kind != BlockKind::PusherHead {
            return None;
        }
        let body_pos = head - head_block.facing.forward_ivec3();
        let body = world.blocks.get(&body_pos)?;
        matches!(
            body.kind.movement_rule(body.facing),
            Some(MovementRule::PoweredTranslate { .. })
        )
        .then_some(body_pos)
    }

    /// 推动/收回执行成功后提交伸出状态，并同步真实头方块
    pub(in crate::simulation) fn set_extended(
        &mut self,
        world: &mut WorldBlocks,
        id: BlockId,
        pos: IVec3,
        extended: bool,
    ) {
        let Some(entry) = self.entries.get_mut(&id) else {
            return;
        };
        if entry.extended == extended {
            return;
        }
        entry.extended = extended;
        let Some(facing) = world.blocks.get(&pos).map(|block| block.facing) else {
            return;
        };
        let head = pos + facing.forward_ivec3();
        if extended {
            if !world.blocks.contains_key(&head) {
                let _ = world.insert(head, BlockData::new(BlockKind::PusherHead, facing));
            }
        } else if world
            .blocks
            .get(&head)
            .is_some_and(|block| block.kind == BlockKind::PusherHead)
        {
            let _ = world.remove(&head);
        }
    }
}
