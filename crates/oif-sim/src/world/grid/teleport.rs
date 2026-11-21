//! 传送门配对与命名

use glam::IVec3;
use std::collections::HashSet;
use std::sync::LazyLock;

use crate::blocks::BlockKind;

use super::{BlockSettings, TeleportSettings, WorldBlocks};

/// Culture 文明舰名（Iain M. Banks），用作传送口默认名
static CULTURE_SHIP_NAMES: LazyLock<Vec<String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../culture_ship_names.json"))
        .expect("culture_ship_names.json must be a JSON string array")
});

impl WorldBlocks {
    pub fn teleport_settings(&self, pos: IVec3) -> TeleportSettings {
        match self.block_settings.get(&pos) {
            Some(BlockSettings::Teleport(settings)) => settings.clone(),
            _ => TeleportSettings::unnamed(pos),
        }
    }

    pub fn teleport_partner(&self, pos: IVec3) -> Option<IVec3> {
        if let Some(pair) = self.teleport_settings(pos).pair {
            if self
                .system_blocks
                .get(&pair)
                .is_some_and(|block| self.teleport_roles_match(pos, pair, block.kind))
            {
                return Some(pair);
            }
        }
        for (other_pos, settings) in &self.block_settings {
            if *other_pos == pos {
                continue;
            }
            let BlockSettings::Teleport(settings) = settings else {
                continue;
            };
            if settings.pair != Some(pos) {
                continue;
            }
            let Some(block) = self.system_blocks.get(other_pos) else {
                continue;
            };
            if self.teleport_roles_match(pos, *other_pos, block.kind) {
                return Some(*other_pos);
            }
        }
        None
    }

    /// 一起更新传送口名称与双向配对，返回实际改动格的原设置以便撤销。
    pub fn edit_teleport(
        &mut self,
        pos: IVec3,
        settings: TeleportSettings,
    ) -> Vec<(IVec3, Option<BlockSettings>)> {
        let mut previous = Vec::new();
        let is_portal = |p| {
            self.system_blocks.get(&p).is_some_and(|b| {
                b.kind
                    .material_processor()
                    .is_some_and(|processor| processor.is_teleport())
            })
        };
        if !is_portal(pos) || settings.pair.is_some_and(|p| p == pos || !is_portal(p)) {
            return previous;
        }
        let old_partner = self.teleport_settings(pos).pair;
        let new_partner = settings.pair;
        let displaced = new_partner.and_then(|p| self.teleport_settings(p).pair);
        let mut write = |world: &mut Self, p, next: TeleportSettings| {
            if world.teleport_settings(p) != next {
                previous.push((p, world.block_settings.get(&p).cloned()));
                world.set_teleport_settings(p, next);
            }
        };
        for (other, expected) in [
            (old_partner.filter(|p| Some(*p) != new_partner), Some(pos)),
            (displaced.filter(|p| *p != pos), new_partner),
        ] {
            if let Some(p) = other {
                let mut detached = self.teleport_settings(p);
                if detached.pair == expected {
                    detached.pair = None;
                    write(self, p, detached);
                }
            }
        }
        if let Some(p) = new_partner {
            let mut linked = self.teleport_settings(p);
            linked.pair = Some(pos);
            write(self, p, linked);
        }
        write(self, pos, settings);
        previous
    }

    pub fn set_teleport_settings(&mut self, pos: IVec3, settings: TeleportSettings) {
        self.set_block_settings(pos, BlockSettings::Teleport(settings));
    }

    fn teleport_roles_match(&self, pos: IVec3, other: IVec3, other_kind: BlockKind) -> bool {
        let Some(block) = self.system_blocks.get(&pos) else {
            return false;
        };
        block
            .kind
            .material_processor()
            .is_some_and(|processor| processor.is_teleport())
            && other_kind
                .material_processor()
                .is_some_and(|processor| processor.is_teleport())
            && pos != other
    }

    pub(super) fn next_teleport_name(&self) -> String {
        let names = CULTURE_SHIP_NAMES.as_slice();
        // 传送口共用一名单，已占用名全局唯一
        let used: HashSet<&str> = self
            .block_settings
            .iter()
            .filter_map(|(pos, settings)| {
                if !self.system_blocks.get(pos).is_some_and(|block| {
                    block
                        .kind
                        .material_processor()
                        .is_some_and(|processor| processor.is_teleport())
                }) {
                    return None;
                }
                match settings {
                    BlockSettings::Teleport(settings) => Some(settings.name.as_str()),
                    _ => None,
                }
            })
            .collect();

        for name in names {
            if !used.contains(name.as_str()) {
                return name.clone();
            }
        }

        for index in 2.. {
            for name in names {
                let candidate = format!("{name} {index}");
                if !used.contains(candidate.as_str()) {
                    return candidate;
                }
            }
        }
        unreachable!()
    }
}
