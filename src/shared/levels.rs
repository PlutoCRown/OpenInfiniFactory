//! 内建教学关卡：标准 Puzzle 随程序嵌入，玩家方案仍使用普通持久化存储。

use std::collections::HashMap;

/// 内置关卡在一轮模拟中通关所需的完整成品数，供通关判定与进度显示共用。
pub(crate) const REQUIRED_PRODUCTS: u32 = 10;

/// 一份随游戏分发的只读谜题及其稳定槽位。
pub struct BuiltinLevel {
    pub id: &'static str,
    pub meta: &'static str,
    pub blocks: &'static [u8],
}

/// 教学顺序由清单确定，避免游玩时间和收藏改变课程顺序。
pub const LEVELS: &[BuiltinLevel] = &[
    BuiltinLevel {
        id: "campaign-01-conveyor",
        meta: include_str!("../../assets/levels/campaign-01-conveyor/meta.json"),
        blocks: include_bytes!("../../assets/levels/campaign-01-conveyor/blocks.bin"),
    },
    BuiltinLevel {
        id: "campaign-02-welder",
        meta: include_str!("../../assets/levels/campaign-02-welder/meta.json"),
        blocks: include_bytes!("../../assets/levels/campaign-02-welder/blocks.bin"),
    },
    BuiltinLevel {
        id: "campaign-03-detector",
        meta: include_str!("../../assets/levels/campaign-03-detector/meta.json"),
        blocks: include_bytes!("../../assets/levels/campaign-03-detector/blocks.bin"),
    },
    BuiltinLevel {
        id: "campaign-04-roller",
        meta: include_str!("../../assets/levels/campaign-04-roller/meta.json"),
        blocks: include_bytes!("../../assets/levels/campaign-04-roller/blocks.bin"),
    },
];

/// 判断槽位是否是内建谜题本体，方案路径不受只读限制。
pub fn is_builtin(puzzle: &str) -> bool {
    LEVELS.iter().any(|level| level.id == puzzle)
}

/// 返回教学序号，供共用存档列表保持课程顺序。
pub fn order(puzzle: &str) -> Option<usize> {
    LEVELS.iter().position(|level| level.id == puzzle)
}

/// 从标准元数据扩展中读取玩家可见的目标和提示。
pub fn description(puzzle: &str, language: crate::shared::i18n::Language) -> Option<String> {
    let level = LEVELS.iter().find(|level| level.id == puzzle)?;
    let meta: serde_json::Value = serde_json::from_str(level.meta).ok()?;
    let info = meta.get("level")?;
    let english = language == crate::shared::i18n::Language::English;
    let objective = english
        .then(|| info.get("objective_en").and_then(serde_json::Value::as_str))
        .flatten()
        .or_else(|| info.get("objective").and_then(serde_json::Value::as_str))?;
    let mut lines = vec![objective.to_string()];
    let hints = english
        .then(|| info.get("hints_en").and_then(serde_json::Value::as_array))
        .flatten()
        .or_else(|| info.get("hints").and_then(serde_json::Value::as_array));
    if let Some(hints) = hints {
        lines.extend(
            hints
                .iter()
                .filter_map(|hint| hint.as_str().map(str::to_string)),
        );
    }
    Some(lines.join("\n"))
}

/// 灌入官方谜题，更新版本时仅继承收藏和游玩时间，完整保留玩家方案。
pub(crate) fn mount(entries: &mut HashMap<String, Vec<u8>>) {
    for level in LEVELS {
        let prefix = format!("save/{}/", level.id);
        let meta_key = format!("{prefix}meta.json");
        let mut meta: serde_json::Value =
            serde_json::from_str(level.meta).expect("内建关卡元数据必须有效");
        if let Some(previous) = entries
            .get(&meta_key)
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
        {
            if let Some(value) = previous
                .get("favorite")
                .and_then(serde_json::Value::as_bool)
            {
                meta["favorite"] = value.into();
            }
            if let Some(value) = previous
                .get("last_play_time")
                .and_then(serde_json::Value::as_u64)
            {
                meta["last_play_time"] = value.into();
            }
        }
        // 官方关卡附件也以发行版本为准，玩家文件仅保留 solutions 子树。
        entries.retain(|key, _| {
            !key.starts_with(&prefix) || key.starts_with(&format!("{prefix}solutions/"))
        });
        entries.insert(meta_key, serde_json::to_vec_pretty(&meta).unwrap());
        entries.insert(format!("{prefix}blocks.bin"), level.blocks.to_vec());
    }
}

/// 内建谜题只接受收藏和游玩时间更新，不允许借元数据写入修改谜题参数。
pub(crate) fn allows_meta_update(previous: &[u8], next: &[u8]) -> bool {
    let (Some(mut previous), Some(mut next)) = (
        crate::shared::save::canonical_metadata(previous),
        crate::shared::save::canonical_metadata(next),
    ) else {
        return false;
    };
    let (Some(previous), Some(next)) = (previous.as_object_mut(), next.as_object_mut()) else {
        return false;
    };
    if next
        .get("favorite")
        .is_some_and(|value| !value.is_boolean())
        || next
            .get("last_play_time")
            .is_some_and(|value| !value.is_null() && value.as_u64().is_none())
    {
        return false;
    }
    for field in ["favorite", "last_play_time"] {
        previous.remove(field);
        next.remove(field);
    }
    // 标准元数据序列化会显式补齐空可选字段，与缺省字段具有相同含义。
    previous.retain(|_, value| !value.is_null());
    next.retain(|_, value| !value.is_null());
    previous == next
}

/// 验证官方谜题挂载、只读权限与随包关卡内容，不访问玩家存档。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::i18n::Language;
    use crate::shared::save::{
        FactoryBlockFilter, FactoryBlockFilterMode, SaveCollection, SaveSlot,
    };
    use crate::shared::save_format;
    use oif_sim::blocks::BlockKind;
    use serde_json::{Value, json};

    /// 发行版覆盖谜题和附件，只继承玩家记录，并完整保留解法与其他世界。
    #[test]
    fn mount_restores_official_puzzles_and_preserves_player_solutions() {
        let mut entries = HashMap::from([("save/personal/meta.json".into(), b"personal".to_vec())]);
        for level in LEVELS {
            let prefix = format!("save/{}/", level.id);
            entries.insert(
                format!("{prefix}meta.json"),
                serde_json::to_vec(&json!({
                    "kind": "free",
                    "name": "modified",
                    "factory_block_filter": {"mode": "blacklist", "kinds": []},
                    "favorite": true,
                    "last_play_time": 123456,
                    "unofficial": true
                }))
                .unwrap(),
            );
            entries.insert(format!("{prefix}blocks.bin"), b"old puzzle".to_vec());
            entries.insert(format!("{prefix}skybox.png"), b"old skybox".to_vec());
            entries.insert(format!("{prefix}cover.png"), b"old cover".to_vec());
            entries.insert(
                format!("{prefix}solutions/player/meta.json"),
                b"player metadata".to_vec(),
            );
            entries.insert(
                format!("{prefix}solutions/player/blocks.bin"),
                b"player blocks".to_vec(),
            );
        }

        mount(&mut entries);

        assert_eq!(entries["save/personal/meta.json"], b"personal");
        for level in LEVELS {
            let prefix = format!("save/{}/", level.id);
            let actual: Value =
                serde_json::from_slice(&entries[&format!("{prefix}meta.json")]).unwrap();
            let mut expected: Value = serde_json::from_str(level.meta).unwrap();
            expected["favorite"] = json!(true);
            expected["last_play_time"] = json!(123456);
            assert_eq!(actual, expected, "{}", level.id);
            assert_eq!(entries[&format!("{prefix}blocks.bin")], level.blocks);
            assert!(!entries.contains_key(&format!("{prefix}skybox.png")));
            assert!(!entries.contains_key(&format!("{prefix}cover.png")));
            assert_eq!(
                entries[&format!("{prefix}solutions/player/meta.json")],
                b"player metadata"
            );
            assert_eq!(
                entries[&format!("{prefix}solutions/player/blocks.bin")],
                b"player blocks"
            );
        }
        let first_mount = entries.clone();
        mount(&mut entries);
        assert_eq!(entries, first_mount);
    }

    /// 损坏的玩家记录不覆盖发行版元数据，也不妨碍关卡挂载。
    #[test]
    fn mount_ignores_invalid_player_tracking_values() {
        for invalid in [
            json!({"favorite": "yes", "last_play_time": -1}),
            json!({"favorite": null, "last_play_time": 1.25}),
            json!({"favorite": [], "last_play_time": "later"}),
        ] {
            let level = &LEVELS[0];
            let key = format!("save/{}/meta.json", level.id);
            let mut entries = HashMap::from([(key.clone(), serde_json::to_vec(&invalid).unwrap())]);
            mount(&mut entries);
            let actual: Value = serde_json::from_slice(&entries[&key]).unwrap();
            let expected: Value = serde_json::from_str(level.meta).unwrap();
            assert_eq!(actual, expected);
        }
    }

    /// 收藏和进入时间可以更新，其他字段的增删改及无效 JSON 一律拒绝。
    #[test]
    fn metadata_updates_only_accept_player_tracking_fields() {
        let original: Value = serde_json::from_str(LEVELS[0].meta).unwrap();
        let previous = serde_json::to_vec(&original).unwrap();
        let mut tracking = original.clone();
        tracking["favorite"] = json!(true);
        tracking["last_play_time"] = json!(123456);
        assert!(allows_meta_update(
            &previous,
            &serde_json::to_vec(&tracking).unwrap()
        ));
        assert!(allows_meta_update(
            &serde_json::to_vec(&tracking).unwrap(),
            &previous
        ));
        let mut normalized = tracking.clone();
        for field in ["puzzle_id", "hotbar", "player", "sun_direction"] {
            normalized[field] = Value::Null;
        }
        assert!(allows_meta_update(
            &previous,
            &serde_json::to_vec(&normalized).unwrap()
        ));
        // 游戏保存会将光照整数写成浮点数，比较应以标准存档类型为准。
        for (group, field) in [
            ("sun", "illuminance"),
            ("sun", "skybox_brightness"),
            ("ambient", "brightness"),
        ] {
            normalized[group][field] = json!(original[group][field].as_f64().unwrap());
        }
        assert!(allows_meta_update(
            &previous,
            &serde_json::to_vec(&normalized).unwrap()
        ));
        normalized["last_play_time"] = Value::Null;
        assert!(allows_meta_update(
            &previous,
            &serde_json::to_vec(&normalized).unwrap()
        ));
        for (field, value) in [
            ("favorite", Value::Null),
            ("favorite", json!(1)),
            ("favorite", json!("true")),
            ("last_play_time", json!(-1)),
            ("last_play_time", json!(1.5)),
            ("last_play_time", json!("123456")),
        ] {
            let mut invalid = tracking.clone();
            invalid[field] = value;
            assert!(
                !allows_meta_update(&previous, &serde_json::to_vec(&invalid).unwrap()),
                "{field}"
            );
        }

        for (field, value) in [
            ("name", json!("changed")),
            ("kind", json!("free")),
            (
                "factory_block_filter",
                json!({"mode": "blacklist", "kinds": []}),
            ),
            ("level", json!({"objective": "changed"})),
            ("extra", json!(true)),
        ] {
            let mut next = tracking.clone();
            next[field] = value;
            assert!(
                !allows_meta_update(&previous, &serde_json::to_vec(&next).unwrap()),
                "{field}"
            );
        }
        let mut removed = original.clone();
        removed.as_object_mut().unwrap().remove("name");
        assert!(!allows_meta_update(
            &previous,
            &serde_json::to_vec(&removed).unwrap()
        ));
        for invalid in [b"invalid".as_slice(), b"[]", b"null", b"1"] {
            assert!(!allows_meta_update(&previous, invalid));
            assert!(!allows_meta_update(invalid, &previous));
        }
    }

    /// 关卡本体保持只读，玩家方案和普通世界保持可写。
    #[test]
    fn readonly_permissions_follow_the_slot_instead_of_the_active_list() {
        assert!(SaveCollection::User.allows_puzzle_editing());
        assert!(!SaveCollection::Levels.allows_puzzle_editing());
        for level in LEVELS {
            assert!(SaveSlot::puzzle(level.id).is_read_only());
            assert!(SaveSlot::free(level.id).is_read_only());
            assert!(!SaveSlot::solution(level.id, "player").is_read_only());
        }
        assert!(!SaveSlot::puzzle("personal").is_read_only());
        assert!(!SaveSlot::free("personal").is_read_only());
        assert!(!SaveSlot::solution("personal", "answer").is_read_only());
    }

    /// 每关都随包携带可解码的标准谜题、教学说明和对应课程的白名单。
    #[test]
    fn bundled_levels_have_standard_puzzles_and_progressive_block_filters() {
        let taught_blocks = [
            ("campaign-01-conveyor", BlockKind::Conveyor),
            ("campaign-02-welder", BlockKind::Welder),
            ("campaign-03-detector", BlockKind::Detector),
            ("campaign-04-roller", BlockKind::Roller),
        ];
        for (course, _) in taught_blocks {
            assert!(is_builtin(course), "missing tutorial: {course}");
        }
        let mut ids = std::collections::HashSet::new();
        for (index, level) in LEVELS.iter().enumerate() {
            assert!(ids.insert(level.id), "duplicate level id: {}", level.id);
            assert_eq!(order(level.id), Some(index));
            let meta: Value = serde_json::from_str(level.meta).unwrap();
            assert_eq!(meta["version"], 1);
            assert_eq!(meta["kind"], "puzzle");
            assert!(!meta["name"].as_str().unwrap().trim().is_empty());
            assert_eq!(meta["level"]["order"], index + 1);
            assert!(
                !meta["level"]["objective"]
                    .as_str()
                    .unwrap()
                    .trim()
                    .is_empty()
            );
            assert!(!meta["level"]["scene"].as_str().unwrap().trim().is_empty());
            assert!(
                meta["level"]["hints"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|hint| { hint.as_str().is_some_and(|text| !text.trim().is_empty()) })
            );
            let chinese = description(level.id, Language::ChineseSimplified).unwrap();
            let english = description(level.id, Language::English).unwrap();
            assert!(chinese.starts_with(meta["level"]["objective"].as_str().unwrap()));
            assert!(english.starts_with(meta["level"]["objective_en"].as_str().unwrap()));
            for description in [chinese, english] {
                assert!(description.lines().all(|line| !line.trim().is_empty()));
            }
            let filter: FactoryBlockFilter =
                serde_json::from_value(meta["factory_block_filter"].clone()).unwrap();
            assert_eq!(filter.mode, FactoryBlockFilterMode::Whitelist);
            assert!(!filter.kinds.is_empty());
            assert!(filter.kinds.iter().all(|kind| kind.is_factory()));
            if let Some(course) = taught_blocks.iter().position(|(id, _)| *id == level.id) {
                assert!(filter.allows(taught_blocks[course].1), "{}", level.id);
                for &(_, later_block) in &taught_blocks[course + 1..] {
                    assert!(
                        !filter.allows(later_block),
                        "{} unlocks {later_block:?} too early",
                        level.id
                    );
                }
            }
            let blocks = save_format::decode_blocks(level.blocks)
                .unwrap_or_else(|error| panic!("{} cannot decode: {error}", level.id));
            assert!(!blocks.scene_blocks.is_empty(), "{}", level.id);
            assert!(!blocks.system_blocks.is_empty(), "{}", level.id);
            assert!(blocks.factory_blocks.is_empty(), "{}", level.id);
            assert!(blocks.wire_face_panels.is_empty(), "{}", level.id);
        }
        assert_eq!(order("personal"), None);
        assert_eq!(description("personal", Language::ChineseSimplified), None);
    }
}
