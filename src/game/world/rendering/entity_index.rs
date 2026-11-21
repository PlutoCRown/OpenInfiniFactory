use bevy::prelude::*;
use std::collections::HashMap;

use crate::game::blocks::BlockId;
use crate::game::world::rendering::BlockEntityLayer;

/// 场景实体索引：工厂/材料与系统层分槽，避免重叠格抓错模型
#[derive(Resource, Default)]
pub struct BlockEntityIndex {
    by_id: HashMap<BlockId, Entity>,
    animatable_pos: HashMap<IVec3, Entity>,
    system_pos: HashMap<IVec3, Entity>,
    scene_pos: HashMap<IVec3, Entity>,
    by_entity: HashMap<Entity, EntityBinding>,
}

/// 实体当前的层、方块身份及可解绑位置，用于常数时间搬迁和删除。
#[derive(Clone, Copy)]
struct EntityBinding {
    pos: Option<IVec3>,
    id: BlockId,
    layer: BlockEntityLayer,
}

impl BlockEntityIndex {
    /// 按稳定方块身份查找可动画实体。
    pub fn get_by_id(&self, id: BlockId) -> Option<Entity> {
        if id.is_none() {
            return None;
        }
        self.by_id.get(&id).copied()
    }

    /// 查找指定格的工厂或材料实体。
    pub fn get_animatable(&self, pos: IVec3) -> Option<Entity> {
        self.animatable_pos.get(&pos).copied()
    }

    /// 查找可与工厂材料重叠的系统层实体。
    pub fn get_system(&self, pos: IVec3) -> Option<Entity> {
        self.system_pos.get(&pos).copied()
    }

    /// 查找场景层的独立实体。
    pub fn get_scene(&self, pos: IVec3) -> Option<Entity> {
        self.scene_pos.get(&pos).copied()
    }

    /// 绑定实体并清除被替换的旧位置与身份，不留下反向查找残项。
    pub fn insert(&mut self, pos: IVec3, id: BlockId, layer: BlockEntityLayer, entity: Entity) {
        self.remove_entity(entity);
        let occupant = match layer {
            BlockEntityLayer::Animatable => self.get_animatable(pos),
            BlockEntityLayer::System => self.get_system(pos),
            BlockEntityLayer::Scene => self.get_scene(pos),
        };
        if let Some(occupant) = occupant {
            self.remove_entity(occupant);
        }
        if layer == BlockEntityLayer::Animatable && !id.is_none() {
            if let Some(previous) = self.get_by_id(id) {
                self.remove_entity(previous);
            }
        }
        match layer {
            BlockEntityLayer::Animatable => {
                self.animatable_pos.insert(pos, entity);
                if !id.is_none() {
                    self.by_id.insert(id, entity);
                }
            }
            BlockEntityLayer::System => {
                self.system_pos.insert(pos, entity);
            }
            BlockEntityLayer::Scene => {
                self.scene_pos.insert(pos, entity);
            }
        }
        self.by_entity.insert(
            entity,
            EntityBinding {
                pos: Some(pos),
                id,
                layer,
            },
        );
    }

    /// 只解绑指定位置，保留方块身份供同回合的其它移动按 ID 查找。
    pub fn unbind_animatable_pos(&mut self, pos: IVec3) -> Option<Entity> {
        let entity = self.animatable_pos.remove(&pos)?;
        if let Some(binding) = self.by_entity.get_mut(&entity) {
            binding.pos = None;
        }
        Some(entity)
    }

    /// 解绑实体当前所占的任意格子（传送后再重力时 from_pos 可能对不上）
    pub fn unbind_animatable_entity(&mut self, entity: Entity) {
        let Some(binding) = self.by_entity.get_mut(&entity) else {
            return;
        };
        if binding.layer != BlockEntityLayer::Animatable {
            return;
        }
        if let Some(pos) = binding.pos.take() {
            self.animatable_pos.remove(&pos);
        }
    }

    /// 删除指定动画格的实体及其身份登记。
    pub fn remove_animatable(&mut self, pos: IVec3) -> Option<Entity> {
        let entity = self.get_animatable(pos)?;
        self.remove_entity(entity);
        Some(entity)
    }

    /// 删除系统层的指定槽位，不影响同格的其它层。
    pub fn remove_system(&mut self, pos: IVec3) -> Option<Entity> {
        let entity = self.get_system(pos)?;
        self.remove_entity(entity);
        Some(entity)
    }

    /// 删除场景层的指定槽位，不影响同格的其它层。
    pub fn remove_scene(&mut self, pos: IVec3) -> Option<Entity> {
        let entity = self.get_scene(pos)?;
        self.remove_entity(entity);
        Some(entity)
    }

    /// 通过反向登记直接删除位置与身份，避免每个移动块都扫描整张索引表。
    pub fn remove_entity(&mut self, entity: Entity) {
        let Some(binding) = self.by_entity.remove(&entity) else {
            return;
        };
        if let Some(pos) = binding.pos {
            let positions = match binding.layer {
                BlockEntityLayer::Animatable => &mut self.animatable_pos,
                BlockEntityLayer::System => &mut self.system_pos,
                BlockEntityLayer::Scene => &mut self.scene_pos,
            };
            positions.remove(&pos);
        }
        if binding.layer == BlockEntityLayer::Animatable && !binding.id.is_none() {
            self.by_id.remove(&binding.id);
        }
    }

    /// 世界整体替换时清空所有方向的登记。
    pub fn clear(&mut self) {
        self.by_id.clear();
        self.animatable_pos.clear();
        self.system_pos.clear();
        self.scene_pos.clear();
        self.by_entity.clear();
    }
}

/// 验证移动、传送和重叠层的索引生命周期，不依赖渲染设备。
#[cfg(test)]
mod tests {
    use super::*;

    /// 两个块先统一解绑再交换位置时，稳定身份在整个过程中都可查找。
    #[test]
    fn two_phase_swap_preserves_both_identities() {
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let mut index = BlockEntityIndex::default();
        index.insert(IVec3::ZERO, BlockId(1), BlockEntityLayer::Animatable, a);
        index.insert(IVec3::X, BlockId(2), BlockEntityLayer::Animatable, b);
        index.unbind_animatable_entity(a);
        index.unbind_animatable_entity(b);
        assert_eq!(index.get_by_id(BlockId(1)), Some(a));
        assert_eq!(index.get_by_id(BlockId(2)), Some(b));
        assert!(index.animatable_pos.is_empty());
        index.insert(IVec3::X, BlockId(1), BlockEntityLayer::Animatable, a);
        index.insert(IVec3::ZERO, BlockId(2), BlockEntityLayer::Animatable, b);
        assert_eq!(index.get_animatable(IVec3::X), Some(a));
        assert_eq!(index.get_animatable(IVec3::ZERO), Some(b));
        index.remove_entity(a);
        assert_eq!(index.get_animatable(IVec3::ZERO), Some(b));
        assert_eq!(index.get_by_id(BlockId(2)), Some(b));
        assert_eq!(index.get_by_id(BlockId(1)), None);
    }

    /// 位置解绑后仍能按实体删除旧身份，传送再绑定也不残留源位置。
    #[test]
    fn unbound_entities_can_be_removed_or_rebound_without_stale_slots() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let mut index = BlockEntityIndex::default();
        index.insert(
            IVec3::ZERO,
            BlockId(1),
            BlockEntityLayer::Animatable,
            entity,
        );
        assert_eq!(index.unbind_animatable_pos(IVec3::ZERO), Some(entity));
        assert_eq!(index.get_by_id(BlockId(1)), Some(entity));
        index.remove_entity(entity);
        assert!(index.by_entity.is_empty());
        assert!(index.by_id.is_empty());
        index.insert(IVec3::X, BlockId(1), BlockEntityLayer::Animatable, entity);
        index.insert(IVec3::Y, BlockId(2), BlockEntityLayer::Animatable, entity);
        assert_eq!(index.get_animatable(IVec3::X), None);
        assert_eq!(index.get_by_id(BlockId(1)), None);
        assert_eq!(index.remove_animatable(IVec3::Y), Some(entity));
        assert!(index.animatable_pos.is_empty());
        assert!(index.by_id.is_empty());
        assert!(index.by_entity.is_empty());
    }

    /// 三层可共用网格位置，删除或搬迁其中一层不会清除其它两层。
    #[test]
    fn overlapping_layers_remain_independent() {
        let mut world = World::new();
        let moving = world.spawn_empty().id();
        let system = world.spawn_empty().id();
        let scene = world.spawn_empty().id();
        let mut index = BlockEntityIndex::default();
        index.insert(
            IVec3::ZERO,
            BlockId(1),
            BlockEntityLayer::Animatable,
            moving,
        );
        index.insert(IVec3::ZERO, BlockId(0), BlockEntityLayer::System, system);
        index.insert(IVec3::ZERO, BlockId(0), BlockEntityLayer::Scene, scene);
        index.unbind_animatable_entity(system);
        assert_eq!(index.get_system(IVec3::ZERO), Some(system));
        index.unbind_animatable_entity(moving);
        index.insert(IVec3::X, BlockId(1), BlockEntityLayer::Animatable, moving);
        assert_eq!(index.remove_system(IVec3::ZERO), Some(system));
        assert_eq!(index.get_scene(IVec3::ZERO), Some(scene));
        assert_eq!(index.get_animatable(IVec3::X), Some(moving));
        assert_eq!(index.remove_scene(IVec3::ZERO), Some(scene));
        index.clear();
        assert!(index.by_entity.is_empty());
        assert!(index.by_id.is_empty());
        assert!(index.animatable_pos.is_empty());
        assert!(index.system_pos.is_empty());
        assert!(index.scene_pos.is_empty());
    }

    /// 新实体接管同一位置或方块身份时，旧实体登记必须被完整清除。
    #[test]
    fn replacing_a_position_or_identity_evicts_the_previous_binding() {
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let c = world.spawn_empty().id();
        let mut index = BlockEntityIndex::default();
        index.insert(IVec3::ZERO, BlockId(1), BlockEntityLayer::Animatable, a);
        index.insert(IVec3::ZERO, BlockId(2), BlockEntityLayer::Animatable, b);
        assert_eq!(index.get_by_id(BlockId(1)), None);
        assert!(!index.by_entity.contains_key(&a));
        index.insert(IVec3::X, BlockId(2), BlockEntityLayer::Animatable, c);
        assert_eq!(index.get_animatable(IVec3::ZERO), None);
        assert!(!index.by_entity.contains_key(&b));
        index.remove_entity(a);
        index.remove_entity(b);
        assert_eq!(index.get_animatable(IVec3::X), Some(c));
        assert_eq!(index.get_by_id(BlockId(2)), Some(c));
        index.insert(IVec3::Y, BlockId(0), BlockEntityLayer::System, c);
        assert_eq!(index.get_by_id(BlockId(2)), None);
        assert_eq!(index.get_animatable(IVec3::X), None);
        assert_eq!(index.get_system(IVec3::Y), Some(c));
    }
}
