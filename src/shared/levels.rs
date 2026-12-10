//! 内建教学关卡：标准 Puzzle 随程序嵌入，玩家方案仍使用普通持久化存储。

use super::persistent_storage::SAVE_PREFIX;
use super::save_format::{BLOCKS_FILE, META_FILE};
use std::collections::HashMap;

/// 内置关卡在一轮模拟中通关所需的完整成品数，供通关判定与进度显示共用。
pub(crate) const REQUIRED_PRODUCTS: u32 = 10;

/// 一份随游戏分发的只读谜题及其稳定槽位。
pub struct BuiltinLevel {
    pub id: &'static str,
    pub meta: &'static str,
    pub blocks: &'static [u8],
}

/// 清单中的目录名同时作为固定槽位及嵌入资源路径。
macro_rules! levels {
    ($($id:literal),* $(,)?) => { &[$(BuiltinLevel {
        id: $id,
        meta: include_str!(concat!("../../assets/levels/", $id, "/meta.json")),
        blocks: include_bytes!(concat!("../../assets/levels/", $id, "/blocks.bin")),
    }),*] };
}

/// 教学顺序由清单确定，避免游玩时间和收藏改变课程顺序。
pub const LEVELS: &[BuiltinLevel] = levels![
    "campaign-01-conveyor",
    "campaign-02-welder",
    "campaign-03-detector",
    "campaign-04-roller",
];

/// 判断槽位是否是内建谜题本体，方案路径不受只读限制。
pub fn is_builtin(puzzle: &str) -> bool {
    order(puzzle).is_some()
}

/// 返回教学序号，供共用存档列表保持课程顺序。
pub fn order(puzzle: &str) -> Option<usize> {
    LEVELS.iter().position(|level| level.id == puzzle)
}

/// 从标准元数据扩展中读取玩家可见的目标和提示。
pub fn description(puzzle: &str, language: crate::shared::i18n::Language) -> Option<String> {
    let level = &LEVELS[order(puzzle)?];
    let meta: serde_json::Value = serde_json::from_str(level.meta).ok()?;
    let info = meta.get("level")?;
    let english = language == crate::shared::i18n::Language::English;
    let localized = |en: &str, fallback: &str| {
        english
            .then(|| &info[en])
            .into_iter()
            .chain([&info[fallback]])
    };
    let objective = localized("objective_en", "objective").find_map(serde_json::Value::as_str)?;
    let hints = localized("hints_en", "hints").find_map(serde_json::Value::as_array);
    let mut lines = vec![objective];
    lines.extend(
        hints
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str),
    );
    Some(lines.join("\n"))
}

/// 灌入官方谜题，更新版本时仅继承收藏和游玩时间，完整保留玩家方案。
pub(crate) fn mount(entries: &mut HashMap<String, Vec<u8>>) {
    // 一次清除所有旧版官方附件，保留元数据供合并及玩家的方案子树。
    entries.retain(|key, _| {
        let Some((id, file)) = key
            .strip_prefix(SAVE_PREFIX)
            .and_then(|path| path.split_once('/'))
        else {
            return true;
        };
        file == META_FILE || file.starts_with("solutions/") || !is_builtin(id)
    });
    for level in LEVELS {
        let prefix = format!("{SAVE_PREFIX}{}/", level.id);
        let meta_key = format!("{prefix}{META_FILE}");
        let mut meta: serde_json::Value =
            serde_json::from_str(level.meta).expect("内建关卡元数据必须有效");
        if let Some(previous) = entries
            .get(&meta_key)
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
        {
            if let Some(value) = previous["favorite"].as_bool() {
                meta["favorite"] = value.into();
            }
            if let Some(value) = previous["last_play_time"].as_u64() {
                meta["last_play_time"] = value.into();
            }
        }
        entries.insert(meta_key, serde_json::to_vec_pretty(&meta).unwrap());
        entries.insert(format!("{prefix}{BLOCKS_FILE}"), level.blocks.to_vec());
    }
}

/// 内建谜题只接受收藏和游玩时间更新，不允许借元数据写入修改谜题参数。
pub(crate) fn allows_meta_update(previous: &[u8], next: &[u8]) -> bool {
    // 标准反序列化已校验收藏和时间类型；其他空可选字段与缺省等价。
    let fixed_fields = |bytes: &[u8]| {
        let mut meta = crate::shared::save::canonical_metadata(bytes)?;
        meta.as_object_mut()?.retain(|key, value| {
            !matches!(key.as_str(), "favorite" | "last_play_time") && !value.is_null()
        });
        Some(meta)
    };
    fixed_fields(previous)
        .zip(fixed_fields(next))
        .is_some_and(|(old, new)| old == new)
}
