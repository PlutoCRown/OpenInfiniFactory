use glam::IVec3;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::blocks::{BlockId, SignalBehavior, WireFacePolicy};
use crate::world::grid::{MaterialFace, WorldBlocks};

use crate::world::direction::FACE_NORMALS;

/// 信号导线连通分量 ID（缓存内局部，拓扑重建时重分配）
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SignalComponentId(pub usize);

/// 触达某格的信号连通分量查询结果（导线 + 接在该分量上的用电器）
#[derive(Clone, Debug)]
pub struct PowerQuery {
    pub component: SignalComponentId,
    pub wires: Vec<IVec3>,
    pub devices: Vec<IVec3>,
    /// 当前是否通电（仅占位类传感器，不含激光二次供电）
    pub powered: bool,
}

/// 信号网络缓存：导线/用电器按 BlockId 索引，移动后身份仍有效
#[derive(bevy_ecs::prelude::Resource, Default, Clone)]
pub struct SignalNetworkCache {
    topology: Option<Arc<()>>,
    positions: HashMap<BlockId, IVec3>,
    wire_components: HashMap<BlockId, SignalComponentId>,
    detector_components: HashMap<BlockId, Vec<SignalComponentId>>,
    device_components: HashMap<BlockId, Vec<SignalComponentId>>,
}

impl SignalNetworkCache {
    /// 信号方块搬迁时世界会更换拓扑标识，旧缓存仍可按身份查询当前位置。
    fn is_current(&self, world: &WorldBlocks) -> bool {
        self.topology
            .as_ref()
            .is_some_and(|topology| Arc::ptr_eq(topology, &world.signal_topology))
    }

    /// 回合内只借用信号格索引，外部以旧接线查询新世界时才重新定位。
    pub(super) fn positions(&self, world: &WorldBlocks) -> Cow<'_, HashMap<BlockId, IVec3>> {
        if self.is_current(world) {
            Cow::Borrowed(&self.positions)
        } else {
            Cow::Owned(world.blocks.iter().map(|(&pos, b)| (b.id, pos)).collect())
        }
    }

    /// 按世界拓扑重建导线连通分量与用电器接线
    pub fn refresh(&mut self, world: &WorldBlocks) {
        if self.is_current(world) {
            return;
        }

        self.topology = Some(world.signal_topology.clone());
        self.positions.clear();
        self.wire_components.clear();
        self.detector_components.clear();
        self.device_components.clear();

        let mut ports = Vec::new();
        let mut next_component = 0;
        for (&pos, block) in &world.blocks {
            let Some(behavior) = block.kind.signal_behavior(block.facing) else {
                continue;
            };
            self.positions.insert(block.id, pos);
            match behavior {
                SignalBehavior::Wire if !self.wire_components.contains_key(&block.id) => {
                    let component = SignalComponentId(next_component);
                    next_component += 1;
                    self.wire_components.insert(block.id, component);
                    let mut queue = VecDeque::from([(pos, block.id)]);
                    while let Some((source, id)) = queue.pop_front() {
                        for offset in FACE_NORMALS {
                            let neighbor = source + offset;
                            let Some(other) = world.blocks.get(&neighbor) else {
                                continue;
                            };
                            if self.wire_components.contains_key(&other.id)
                                || !matches!(
                                    other.kind.signal_behavior(other.facing),
                                    Some(SignalBehavior::Wire)
                                )
                                || world
                                    .wire_face_panels
                                    .contains(&MaterialFace::new(id, offset))
                                || world
                                    .wire_face_panels
                                    .contains(&MaterialFace::new(other.id, -offset))
                            {
                                continue;
                            }
                            self.wire_components.insert(other.id, component);
                            queue.push_back((neighbor, other.id));
                        }
                    }
                }
                SignalBehavior::Detector { detection_pos } => {
                    ports.push((pos, block.id, WireFacePolicy::BlockOne(detection_pos), true))
                }
                SignalBehavior::PoweredDevice { wire_face } => {
                    ports.push((pos, block.id, wire_face, false))
                }
                _ => {}
            }
        }
        // 完成导线分组后再接入端口，避免设备只看到遍历顺序靠前的导线。
        for (pos, id, policy, detector) in ports {
            let components = adjacent_wire_components(world, &self.wire_components, pos, policy);
            if !components.is_empty() {
                let ports = if detector {
                    &mut self.detector_components
                } else {
                    &mut self.device_components
                };
                ports.insert(id, components);
            }
        }
    }

    /// 传感器按身份关联导线分量，只检查每个端口一次，无需构造全世界的身份反查表。
    pub fn powered_components(
        &self,
        world: &WorldBlocks,
        laser_hit_detectors: &HashSet<IVec3>,
    ) -> HashSet<SignalComponentId> {
        let mut active = HashSet::new();
        let positions = self.positions(world);
        for (id, components) in &self.detector_components {
            if let Some(&pos) = positions.get(id)
                && (laser_hit_detectors.contains(&pos) || detector_activated(world, pos))
            {
                active.extend(components);
            }
        }
        active
    }

    /// 探测光路不改变占位，第二次供电只需补入被光束命中的传感器所接的网络。
    pub(super) fn add_laser_power(
        &self,
        world: &WorldBlocks,
        hits: &HashSet<IVec3>,
        active: &mut HashSet<SignalComponentId>,
    ) -> bool {
        let before = active.len();
        for pos in hits {
            if let Some(block) = world.blocks.get(pos)
                && let Some(components) = self.detector_components.get(&block.id)
            {
                active.extend(components);
            }
        }
        active.len() != before
    }

    /// 当前信号缓存按身份保存导线，回合提交时可直接捕获身份，无需先查位置再反查方块。
    pub(super) fn powered_wire_ids(
        &self,
        active: &HashSet<SignalComponentId>,
    ) -> impl Iterator<Item = BlockId> {
        self.wire_components
            .iter()
            .filter_map(|(&id, component)| active.contains(component).then_some(id))
    }

    /// 一台设备可接多个导线分量，只要其中一个通电即为工作状态。
    fn powered_device_ids(
        &self,
        active: &HashSet<SignalComponentId>,
    ) -> impl Iterator<Item = BlockId> {
        self.device_components
            .iter()
            .filter_map(|(&id, ports)| ports.iter().any(|c| active.contains(c)).then_some(id))
    }

    /// 通电连通分量上的用电器格。
    pub fn powered_devices(
        &self,
        world: &WorldBlocks,
        active: &HashSet<SignalComponentId>,
    ) -> HashSet<IVec3> {
        if active.is_empty() || self.device_components.is_empty() {
            return HashSet::new();
        }
        let positions = self.positions(world);
        self.powered_device_ids(active)
            .filter_map(|id| positions.get(&id).copied())
            .collect()
    }

    /// 通电连通分量上的导线格。
    pub fn powered_wires(
        &self,
        world: &WorldBlocks,
        active: &HashSet<SignalComponentId>,
    ) -> HashSet<IVec3> {
        if active.is_empty() || self.wire_components.is_empty() {
            return HashSet::new();
        }
        let positions = self.positions(world);
        self.powered_wire_ids(active)
            .filter_map(|id| positions.get(&id).copied())
            .collect()
    }

    /// 刷新缓存并查询触达该格的信号网络，输出按坐标排序。
    pub fn query_power_at(&mut self, world: &WorldBlocks, pos: IVec3) -> Option<PowerQuery> {
        self.refresh(world);
        let component = self.component_touching(world, pos)?;
        let network = HashSet::from([component]);
        let mut wires: Vec<_> = self
            .powered_wire_ids(&network)
            .map(|id| self.positions[&id])
            .collect();
        let mut devices: Vec<_> = self
            .powered_device_ids(&network)
            .map(|id| self.positions[&id])
            .collect();
        let powered = self.detector_components.iter().any(|(id, ports)| {
            ports.contains(&component) && detector_activated(world, self.positions[id])
        });
        wires.sort_by_key(|p| p.to_array());
        devices.sort_by_key(|p| p.to_array());
        Some(PowerQuery {
            component,
            wires,
            devices,
            powered,
        })
    }

    /// 导线格、用电器格或其邻接导线所属的连通分量
    fn component_touching(&self, world: &WorldBlocks, pos: IVec3) -> Option<SignalComponentId> {
        if let Some(block) = world.blocks.get(&pos) {
            if let Some(&component) = self.wire_components.get(&block.id) {
                return Some(component);
            }
            if let Some(components) = self.device_components.get(&block.id) {
                return components.first().copied();
            }
        }
        for offset in FACE_NORMALS {
            let Some(block) = world.blocks.get(&(pos + offset)) else {
                continue;
            };
            if let Some(&component) = self.wire_components.get(&block.id) {
                return Some(component);
            }
        }
        None
    }
}

/// 收集设备/传感器相邻导线所属的信号连通分量（按接线策略过滤面）
fn adjacent_wire_components(
    world: &WorldBlocks,
    wire_components: &HashMap<BlockId, SignalComponentId>,
    pos: IVec3,
    wire_face: WireFacePolicy,
) -> Vec<SignalComponentId> {
    let mut components = Vec::new();
    for offset in FACE_NORMALS {
        if !wire_face.allows(offset) {
            continue;
        }
        let Some(wire) = world.blocks.get(&(pos + offset)) else {
            continue;
        };
        let Some(&component) = wire_components.get(&wire.id) else {
            continue;
        };
        if !components.contains(&component) {
            components.push(component);
        }
    }
    components
}

/// 查询传感器工作面前方是否已有可检测目标。
fn detector_activated(world: &WorldBlocks, detector_pos: IVec3) -> bool {
    let Some(block) = world.blocks.get(&detector_pos) else {
        return false;
    };
    let Some(SignalBehavior::Detector { detection_pos }) = block.kind.signal_behavior(block.facing)
    else {
        return false;
    };
    world.is_detectable_by_detector_at(detector_pos + detection_pos)
}
