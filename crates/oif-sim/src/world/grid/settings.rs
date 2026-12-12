//! 方块设置类型与读写

use glam::IVec3;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;

use crate::blocks::{
    MaterialBlockId, PaintMaterialId, StampMaterialId, fallback_material_id, paint_id_by_string,
    stamp_id_by_string,
};
use crate::world::direction::Facing;

use super::WorldBlocks;

/// 方块设置：按种类存生成器/验收/印花机等参数
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum BlockSettings {
    Generator(GeneratorSettings),
    Goal(GoalSettings),
    Stamper(StamperSettings),
    Roller(RollerSettings),
    Converter(ConverterSettings),
    Teleport(TeleportSettings),
    Sign(SignSettings),
}

/// 生成器触发模式：周期或连接验收结构（Link 存代表 Goal 坐标，加载时由连通性解析）
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum GeneratorMode {
    Period { period: u64, offset: u64 },
    Link { anchor: Option<IVec3> },
}

/// 生成器设置：触发模式、材料与朝向
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GeneratorSettings {
    pub mode: GeneratorMode,
    pub material: Option<MaterialBlockId>,
    /// 有向材料的生成朝向（非有向材料忽略）
    pub facing: Facing,
}

impl GeneratorSettings {
    /// 同参相连判定键（忽略材料种类）
    pub fn trigger_key(self) -> GeneratorMode {
        self.clamps_offset().mode
    }

    /// 保证周期至少一拍，偏移不超过周期。
    pub fn clamps_offset(mut self) -> Self {
        if let GeneratorMode::Period { period, offset } = &mut self.mode {
            let p = (*period).max(1);
            *period = p;
            *offset %= p;
        }
        self
    }
}

/// 验收器设置：目标材料、朝向与印花/漆要求
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GoalSettings {
    pub material: Option<MaterialBlockId>,
    /// 有向材料的验收朝向（非有向材料忽略）
    pub facing: Facing,
    /// 要求附着的印花（空槽忽略；有值则精确匹配多重集合）
    pub stamps: [Option<StampMaterialId>; 4],
    /// 要求附着的漆（空槽忽略；有值则精确匹配多重集合）
    pub paints: [Option<PaintMaterialId>; 4],
}

/// 验收材料的侧面顺序和可附着规则，供存档写入和界面共用。
impl GoalSettings {
    /// 四个附件槽按北、东、南、西排列。
    pub const ATTACHMENT_FACES: [IVec3; 4] = [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X];

    /// 判断材料当前朝向能否承载指定面的印花或漆面。
    pub fn accepts_attachment(&self, index: usize) -> bool {
        Self::ATTACHMENT_FACES.get(index).is_some_and(|face| {
            self.material.is_some_and(|id| {
                crate::blocks::BlockKind::Material(id).material_face_connectable(self.facing, *face)
            })
        })
    }
}

/// 写入世界之前统一清理材料无法承载的附件。
impl BlockSettings {
    /// 保留合法附件，邻格遮挡只影响界面可编辑性。
    pub(super) fn normalized(mut self) -> Self {
        if let Self::Goal(goal) = &mut self {
            for index in 0..GoalSettings::ATTACHMENT_FACES.len() {
                if (goal.stamps[index].is_some() || goal.paints[index].is_some())
                    && !goal.accepts_attachment(index)
                {
                    goal.stamps[index] = None;
                    goal.paints[index] = None;
                }
            }
        }
        self
    }
}

/// 印花机设置：选用的印花材料
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StamperSettings {
    pub stamp: StampMaterialId,
}

/// 滚刷设置：选用的漆材料
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RollerSettings {
    pub paint: PaintMaterialId,
}

/// 告示牌展示图标：材料或印花（与文本互斥）
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SignDisplay {
    Material(MaterialBlockId),
    Stamp(StampMaterialId),
}

/// 告示牌设置：文本或图标二选一
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SignSettings {
    pub text: Option<String>,
    pub display: Option<SignDisplay>,
}

/// 转换器设置：输入/输出材料与模式
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConverterSettings {
    pub mode: ConverterMode,
    pub input: MaterialBlockId,
    pub output: MaterialBlockId,
}

impl Default for ConverterSettings {
    fn default() -> Self {
        let fallback = fallback_material_id();
        Self {
            mode: ConverterMode::AnyInput,
            input: fallback,
            output: fallback,
        }
    }
}

/// 转换器输入匹配：任意输入或指定输入
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConverterMode {
    AnyInput,
    SpecificInput,
}

/// 传送门设置：显示名与配对坐标
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TeleportSettings {
    pub name: String,
    pub pair: Option<IVec3>,
}

impl TeleportSettings {
    pub fn unnamed(pos: IVec3) -> Self {
        Self {
            name: format!("Portal {}", pos_hash(pos)),
            pair: None,
        }
    }
}

impl Default for StamperSettings {
    fn default() -> Self {
        Self {
            stamp: stamp_id_by_string("red").expect("fallback red stamp"),
        }
    }
}

impl Default for RollerSettings {
    fn default() -> Self {
        Self {
            paint: paint_id_by_string("red").expect("fallback red paint"),
        }
    }
}

impl Default for GoalSettings {
    fn default() -> Self {
        Self {
            material: None,
            facing: Facing::North,
            stamps: [None; 4],
            paints: [None; 4],
        }
    }
}

impl Default for GeneratorSettings {
    fn default() -> Self {
        Self {
            mode: GeneratorMode::Period {
                period: crate::blocks::DEFAULT_GENERATOR_PERIOD,
                offset: 0,
            },
            material: None,
            facing: Facing::North,
        }
    }
}

fn pos_hash(pos: IVec3) -> i32 {
    pos.x.abs() * 31 + pos.y.abs() * 17 + pos.z.abs() * 13
}

/// 为具有默认值的设置统一生成成对的读写入口。
macro_rules! settings_access {
    ($($kind:ident $(=> $normalize:ident)?),+ $(,)?) => {
        paste::paste! { $(
            /// 读取匹配的方块设置，不匹配时使用当前目录的默认值。
            pub fn [<$kind:snake _settings>](&self, pos: IVec3) -> [<$kind Settings>] {
                match self.block_settings.get(&pos) {
                    Some(BlockSettings::$kind(value)) => value.clone(),
                    _ => Default::default(),
                }
            }
            /// 写入对应类型的设置并更新拓扑版本。
            pub fn [<set_ $kind:snake _settings>](&mut self, pos: IVec3, value: [<$kind Settings>]) {
                self.set_block_settings(pos, BlockSettings::$kind(value$(.$normalize())?));
            }
        )+ }
    };
}

impl WorldBlocks {
    settings_access!(Generator => clamps_offset, Goal, Stamper, Roller, Converter, Sign);

    /// 按实际方块类型验证并写入设置。
    pub fn set_block_settings(&mut self, pos: IVec3, settings: BlockSettings) {
        let block = self
            .system_blocks
            .get(&pos)
            .copied()
            .or_else(|| self.blocks.get(&pos).copied());
        let Some(block) = block else {
            return;
        };
        let Some(default_settings) = block.kind.default_settings(pos) else {
            return;
        };
        if std::mem::discriminant(&settings) != std::mem::discriminant(&default_settings) {
            return;
        }
        let settings = settings.normalized();
        if self.block_settings.get(&pos) != Some(&settings) {
            self.block_settings.insert(pos, settings);
            self.topology_revision = self.topology_revision.wrapping_add(1);
        }
    }
}
/// Culture 文明舰名（Iain M. Banks），用作传送口默认名
static CULTURE_SHIP_NAMES: LazyLock<Vec<String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../culture_ship_names.json"))
        .expect("culture_ship_names.json must be a JSON string array")
});

/// 维护传送口名称与双向配对。
impl WorldBlocks {
    /// 读取传送口设置，缺失时按坐标命名。
    pub fn teleport_settings(&self, pos: IVec3) -> TeleportSettings {
        match self.block_settings.get(&pos) {
            Some(BlockSettings::Teleport(settings)) => settings.clone(),
            _ => TeleportSettings::unnamed(pos),
        }
    }

    /// 先查询显式目标，再寻找指向本格的有效传送口。
    pub fn teleport_partner(&self, pos: IVec3) -> Option<IVec3> {
        if !self.is_teleport_at(pos) {
            return None;
        }
        self.teleport_settings(pos)
            .pair
            .filter(|&p| p != pos && self.is_teleport_at(p))
            .or_else(|| {
                self.block_settings.iter().find_map(|(&p, settings)| {
                    (p != pos
                        && matches!(settings, BlockSettings::Teleport(t) if t.pair == Some(pos))
                        && self.is_teleport_at(p))
                    .then_some(p)
                })
            })
    }

    /// 一起更新传送口名称与双向配对，返回实际改动格的原设置以便撤销。
    pub fn edit_teleport(
        &mut self,
        pos: IVec3,
        settings: TeleportSettings,
    ) -> Vec<(IVec3, Option<BlockSettings>)> {
        let mut previous = Vec::new();
        if !self.is_teleport_at(pos)
            || settings
                .pair
                .is_some_and(|p| p == pos || !self.is_teleport_at(p))
        {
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

    /// 写入单个传送口设置。
    pub fn set_teleport_settings(&mut self, pos: IVec3, settings: TeleportSettings) {
        self.set_block_settings(pos, BlockSettings::Teleport(settings));
    }

    /// 分配尚未使用的传送口名称。
    pub(super) fn next_teleport_name(&self) -> String {
        let names = CULTURE_SHIP_NAMES.as_slice();
        // 传送口共用一名单，已占用名全局唯一
        let used: HashSet<&str> = self
            .block_settings
            .iter()
            .filter_map(|(pos, settings)| {
                if !self.is_teleport_at(*pos) {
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
