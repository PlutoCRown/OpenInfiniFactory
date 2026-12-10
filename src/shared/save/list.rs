/// 列出当前集合全部顶层世界的目录名。
pub use persistent_storage::list_saves;

/// 读取所有可见槽位，按创建时间和显示名排序。
pub fn list_save_entries() -> Vec<SaveEntry> {
    let mut entries = Vec::new();
    for puzzle in persistent_storage::list_puzzles() {
        let slot = SaveSlot::puzzle(&puzzle);
        entries.push(entry_from_slot(slot, puzzle.clone()));
        for solution in persistent_storage::list_solution_names(&puzzle) {
            let slot = SaveSlot::solution(&puzzle, &solution);
            entries.push(entry_from_slot(slot, solution));
        }
    }
    for free in persistent_storage::list_frees() {
        let slot = SaveSlot::free(&free);
        entries.push(entry_from_slot(slot, free));
    }
    // 创建时间新→旧；无时间戳的旧档排后面，再按名字
    entries.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then(a.name.cmp(&b.name))
            .then(a.slot.puzzle.cmp(&b.slot.puzzle))
    });
    entries
}

/// 继续下一关时优先打开最近游玩的方案，尚未游玩的方案按创建时间选择。
pub fn latest_solution(puzzle: &str) -> Option<SaveSlot> {
    persistent_storage::list_solution_names(puzzle)
        .into_iter()
        .map(|name| entry_from_slot(SaveSlot::solution(puzzle, &name), name))
        .max_by_key(|entry| (entry.last_play_time, entry.created_at))
        .map(|entry| entry.slot)
}

/// 损坏的存档仍显示目录名，方便玩家清理。
fn entry_from_slot(slot: SaveSlot, fallback: String) -> SaveEntry {
    let meta = read_meta(&slot).unwrap_or_default();
    SaveEntry {
        kind: slot.kind(),
        slot,
        created_at: meta.created_at,
        updated_at: meta.updated_at,
        last_play_time: meta.last_play_time,
        favorite: meta.favorite,
        completed: meta.completed,
        name: meta
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(fallback),
    }
}

/// Puzzle + Free 顶层名字（共享命名空间）
pub fn top_level_world_names(entries: &[SaveEntry]) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| matches!(entry.kind, SaveKind::Puzzle | SaveKind::Free))
        .map(|entry| entry.slot.puzzle.clone())
        .collect()
}

pub fn solution_names_for_puzzle(entries: &[SaveEntry], puzzle: &str) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| entry.kind == SaveKind::Solution && entry.slot.puzzle == puzzle)
        .filter_map(|entry| entry.slot.solution.clone())
        .collect()
}

/// 无有效前缀时从 world_1 开始，否则先尝试原名再从 2 开始编号。
pub fn next_named_save(existing: &[String], base: &str) -> String {
    let base = normalized_save_name(base);
    let (base, start) = if base.is_empty() {
        ("world", 1)
    } else if existing.contains(&base) {
        (base.as_str(), 2)
    } else {
        return base;
    };
    (start..)
        .map(|n| format!("{base}_{n}"))
        .find(|s| !existing.contains(s))
        .unwrap()
}

/// 清理路径分隔符和非 ASCII 字符。
fn sanitize_save_name(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

pub fn normalized_save_name(name: &str) -> String {
    sanitize_save_name(name.trim())
        .trim_matches('_')
        .to_string()
}
