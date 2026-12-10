use bevy::prelude::*;
use std::collections::HashMap;

use super::{BlockEntity, BlockEntityLayer};
use crate::game::blocks::BlockId;

/// 场景实体索引：工厂/材料与系统层分槽，避免重叠格抓错模型
#[derive(Resource, Default)]
pub struct BlockEntityIndex {
    by_id: HashMap<BlockId, Entity>,
    positions: HashMap<(BlockEntityLayer, IVec3), Entity>,
    // 移动时保留最近一次绑定的身份和位置，实际占格由 positions 决定。
    by_entity: HashMap<Entity, BlockEntity>,
}

impl BlockEntityIndex {
    /// 按稳定方块身份查找可动画实体。
    pub fn get_by_id(&self, id: BlockId) -> Option<Entity> {
        self.by_id.get(&id).copied()
    }

    /// 移动和传送优先按身份找旧模型，缺少登记时再取源格。
    pub(super) fn moving_entity(&self, id: BlockId, from: IVec3) -> Option<Entity> {
        self.get_by_id(id).or_else(|| self.get_animatable(from))
    }

    /// 查找指定格的工厂或材料实体。
    pub fn get_animatable(&self, pos: IVec3) -> Option<Entity> {
        self.positions
            .get(&(BlockEntityLayer::Animatable, pos))
            .copied()
    }

    /// 查找可与工厂材料重叠的系统层实体。
    pub fn get_system(&self, pos: IVec3) -> Option<Entity> {
        self.positions
            .get(&(BlockEntityLayer::System, pos))
            .copied()
    }

    /// 绑定实体并清除被替换的旧位置与身份，不留下反向查找残项。
    pub(super) fn bind(
        &mut self,
        pos: IVec3,
        id: BlockId,
        layer: BlockEntityLayer,
        entity: Entity,
    ) -> BlockEntity {
        self.remove_entity(entity);
        self.remove_at(layer, pos);
        if layer == BlockEntityLayer::Animatable && !id.is_none() {
            if let Some(previous) = self.get_by_id(id) {
                self.remove_entity(previous);
            }
            self.by_id.insert(id, entity);
        }
        self.positions.insert((layer, pos), entity);
        let block = BlockEntity { pos, id, layer };
        self.by_entity.insert(entity, block);
        block
    }

    /// 传送出口只释放位置，保留原模型身份供同回合其他移动查找。
    pub(super) fn unbind_animatable_pos(&mut self, pos: IVec3) {
        self.positions.remove(&(BlockEntityLayer::Animatable, pos));
    }

    /// 移动前和删除时都按实际占用释放，已被其他实体接管的位置不能再清除。
    pub(super) fn unbind(&mut self, entity: Entity) {
        if let Some(block) = self.by_entity.get(&entity) {
            let key = (block.layer, block.pos);
            if self.positions.get(&key) == Some(&entity) {
                self.positions.remove(&key);
            }
        }
    }

    /// 删除当前层的索引记录，绑定新位置时仍可保留旧模型。
    pub(super) fn remove_at(&mut self, layer: BlockEntityLayer, pos: IVec3) -> Option<Entity> {
        let entity = *self.positions.get(&(layer, pos))?;
        self.remove_entity(entity);
        Some(entity)
    }

    /// 通过反向登记直接删除位置与身份，避免每个移动块都扫描整张索引表。
    pub fn remove_entity(&mut self, entity: Entity) {
        self.unbind(entity);
        if let Some(block) = self.by_entity.remove(&entity)
            && block.layer == BlockEntityLayer::Animatable
            && !block.id.is_none()
        {
            self.by_id.remove(&block.id);
        }
    }

    /// 世界整体替换时清空所有方向的登记。
    pub fn clear(&mut self) {
        self.by_id.clear();
        self.positions.clear();
        self.by_entity.clear();
    }
}
