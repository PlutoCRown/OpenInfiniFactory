/// 校验槽位类型后写入顶层谜题或自由世界。
fn save_top_level(
    world: &WorldBlocks,
    slot: &SaveSlot,
    kind: SaveKind,
    hotbar: &SavedHotbar,
    player: Option<PlayerSave>,
) -> bool {
    slot.kind() == kind
        && slot.solution.is_none()
        && write_save(slot, world, SaveMeta::new(slot, Some(*hotbar), player))
}

/// 捕获并保存谜题世界。
pub fn save_puzzle(
    world: &WorldBlocks,
    slot: &SaveSlot,
    hotbar: &SavedHotbar,
    player: Option<PlayerSave>,
) -> bool {
    save_top_level(world, slot, SaveKind::Puzzle, hotbar, player)
}

/// 捕获并保存自由世界。
pub fn save_free(
    world: &WorldBlocks,
    slot: &SaveSlot,
    hotbar: &SavedHotbar,
    player: Option<PlayerSave>,
) -> bool {
    save_top_level(world, slot, SaveKind::Free, hotbar, player)
}

/// 从默认模板创建新谜题。
pub fn create_puzzle_from_default_template(name: &str) -> Option<SaveSlot> {
    create_top_level_from_template(name, SaveKind::Puzzle)
}

/// 从默认模板创建新自由世界。
pub fn create_free_from_default_template(name: &str) -> Option<SaveSlot> {
    create_top_level_from_template(name, SaveKind::Free)
}

/// 按名字另存为新谜题（创建时写入名字）
pub fn save_puzzle_as(
    world: &WorldBlocks,
    name: &str,
    hotbar: &SavedHotbar,
    player: Option<PlayerSave>,
    solution_hotbar: Option<SavedHotbar>,
    factory_filter: Option<&FactoryBlockFilter>,
) -> Option<SaveSlot> {
    let slot = allocate_slot(name, SaveKind::Puzzle, None)?;
    let mut meta = SaveMeta::new(&slot, Some(*hotbar), player);
    meta.solution_hotbar = solution_hotbar;
    if let Some(filter) = factory_filter {
        meta.factory_block_filter = Some(filter.clone());
    }
    meta.name = Some(name.trim().to_string());
    write_save(&slot, world, meta).then_some(slot)
}

/// 创建仅含原点草地方块的 Free 测试存档
pub fn create_test_free_from_single_block(name: &str) -> Option<SaveSlot> {
    let slot = allocate_slot(name, SaveKind::Free, None)?;
    let mut world = WorldBlocks::default();
    world.insert(
        IVec3::ZERO,
        BlockData::new(BlockKind::scene("grass"), oif_sim::Facing::North),
    );
    let mut meta = SaveMeta::new(
        &slot,
        None,
        Some(PlayerSave {
            x: 0.5,
            y: 2.78,
            z: 10.5,
            yaw: 0.0,
            pitch: -0.15,
            flying: false,
        }),
    );
    meta.initialize(name);
    let meta = serde_json::to_string_pretty(&meta).ok()?;
    let blocks = save_format::encode_blocks(&world, slot.kind());
    let path = slot.storage_path();
    persistent_storage::write_ephemeral_save(&path, META_FILE, meta.as_bytes());
    persistent_storage::write_ephemeral_save(&path, BLOCKS_FILE, &blocks);
    Some(slot)
}

/// 用默认模板写顶层 Puzzle/Free 存档
fn create_top_level_from_template(name: &str, kind: SaveKind) -> Option<SaveSlot> {
    let slot = allocate_slot(name, kind, None)?;
    let path = slot.storage_path();
    let bytes = template_bytes(META_FILE, TEMPLATE_META_JSON.as_bytes());
    let text = std::str::from_utf8(&bytes).unwrap_or(TEMPLATE_META_JSON);
    let mut meta = serde_json::from_str::<SaveMeta>(text)
        .inspect_err(|error| warn!("Failed to parse template meta: {error}"))
        .ok()?;
    meta.kind = kind;
    meta.initialize(name);
    if !write_meta(&slot, &meta) {
        return None;
    }
    for (file, fallback) in [
        (BLOCKS_FILE, TEMPLATE_BLOCKS_BIN),
        (SKYBOX_FILE, TEMPLATE_SKYBOX_PNG),
    ] {
        if !persistent_storage::write_save_bytes(&path, file, &template_bytes(file, fallback)) {
            return None;
        }
    }
    Some(slot)
}

/// 按名字新建通关存档（创建时写入名字）
pub fn save_solution_as(
    world: &WorldBlocks,
    puzzle: &str,
    name: &str,
    hotbar: &SavedHotbar,
    player: Option<PlayerSave>,
) -> Option<SaveSlot> {
    let slot = allocate_slot(name, SaveKind::Solution, Some(puzzle))?;
    let mut meta = SaveMeta::new(&slot, Some(*hotbar), player);
    meta.name = Some(name.trim().to_string());
    write_save(&slot, world, meta).then_some(slot)
}

/// 改名：更新 meta 中的名字；文件夹仅在 sanitize 后可用时跟着改
pub fn rename_save_to(old: &SaveSlot, name: &str) -> Option<SaveSlot> {
    if old.is_read_only() {
        return None;
    }
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let sanitized = normalized_save_name(name);
    let mut slot = old.clone();
    if !sanitized.is_empty() {
        let candidate = SaveSlot::named(old.kind(), &old.puzzle, &sanitized);
        if candidate.storage_path() != old.storage_path()
            && !persistent_storage::save_exists(&candidate.storage_path())
            && rename_save_folder(old, &candidate)
        {
            slot = candidate;
        }
    }
    update_meta(&slot, |meta| meta.name = Some(name.to_owned())).then_some(slot)
}

/// 谜题和自由世界共用命名空间，方案只在所属谜题中查重。
fn allocate_slot(name: &str, kind: SaveKind, puzzle: Option<&str>) -> Option<SaveSlot> {
    let name = name.trim();
    if name.is_empty() || (kind == SaveKind::Solution && puzzle.is_none_or(str::is_empty)) {
        return None;
    }
    let names = puzzle.map_or_else(
        persistent_storage::list_top_level_names,
        persistent_storage::list_solution_names,
    );
    let storage = next_named_save(&names, name);
    let slot = SaveSlot::named(kind, puzzle.unwrap_or_default(), &storage);
    (!persistent_storage::save_exists(&slot.storage_path())).then_some(slot)
}

/// 优先读取可替换的模板资源，Web 等平台可使用内嵌副本。
fn template_bytes(file: &str, fallback: &[u8]) -> Vec<u8> {
    let path = std::path::PathBuf::from(crate::shared::platform::asset_path())
        .join("save_templates/default")
        .join(file);
    crate::shared::asset_io::read_bytes(&path).unwrap_or_else(|_| fallback.to_vec())
}

/// 保存方案的建造布局，并在本轮达标时一并记录通关。
pub fn save_solution(
    world: &WorldBlocks,
    slot: &SaveSlot,
    hotbar: &SavedHotbar,
    player: Option<PlayerSave>,
    completed: bool,
) -> bool {
    if slot.solution.as_deref().is_none_or(str::is_empty) {
        return false;
    }
    let mut meta = SaveMeta::new(slot, Some(*hotbar), player);
    meta.completed = completed;
    write_save(slot, world, meta)
}

/// 暂停菜单“存档设置”使用的可编辑配置快照。
#[derive(Clone, Debug)]
pub struct SaveSettingsData {
    pub light_direction: Option<Vec3>,
    pub light_intensity: f32,
    pub sky_preset: Option<SkyPreset>,
    pub solution_spawn: Option<PlayerSave>,
    pub solution_hotbar: Option<SavedHotbar>,
    pub factory_block_filter: FactoryBlockFilter,
}

impl Default for SaveSettingsData {
    /// 新建世界使用与缺省光照元数据相同的设置。
    fn default() -> Self {
        SaveMeta::default().into()
    }
}

impl From<SaveMeta> for SaveSettingsData {
    /// 设置页只显示允许编辑的光照和方案选项。
    fn from(meta: SaveMeta) -> Self {
        let lighting = resolve_lighting(&meta);
        Self {
            light_direction: lighting.direction,
            light_intensity: lighting.illuminance,
            sky_preset: lighting.sky_preset,
            solution_spawn: meta.solution_spawn,
            solution_hotbar: meta.solution_hotbar,
            factory_block_filter: meta.factory_block_filter.unwrap_or_default(),
        }
    }
}

/// 读取顶层 Free/Puzzle 的存档设置；Solution 设置继承所属 Puzzle。
pub fn read_save_settings(slot: &SaveSlot) -> Option<SaveSettingsData> {
    let mut meta = read_meta(slot)?;
    if meta.kind == SaveKind::Solution {
        meta = read_meta(&SaveSlot::puzzle(&slot.puzzle))?;
    }
    Some(meta.into())
}

/// 只写入存档设置，不改变方块数据和玩家脏状态。
pub fn write_save_settings(slot: &SaveSlot, settings: &SaveSettingsData) -> bool {
    if slot.is_read_only() {
        return false;
    }
    update_meta(slot, |meta| {
        let sun = meta.sun.get_or_insert_default();
        sun.direction = settings.light_direction.map(|value| value.to_array());
        sun.illuminance = Some(settings.light_intensity.max(0.0));
        sun.sky_preset = settings.sky_preset;
        if meta.kind == SaveKind::Puzzle {
            meta.solution_spawn = settings.solution_spawn.clone();
            meta.solution_hotbar = settings.solution_hotbar;
            meta.factory_block_filter = Some(settings.factory_block_filter.clone());
        }
        meta.updated_at = Some(unix_now_secs());
    })
}

/// 替换存档天空盒图片；字节由渲染层按水平十字格式解码。
pub fn write_save_skybox(slot: &SaveSlot, bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    persistent_storage::write_save_bytes(&slot.storage_path(), SKYBOX_FILE, bytes)
}

/// 解码并替换调用方的世界，供调试工具使用
pub fn load_world(world: &mut WorldBlocks, slot: &SaveSlot) -> Option<LoadedSave> {
    let loaded = decode_save_slot(slot)?;
    *world = loaded.world.clone();
    Some(loaded)
}

/// 仅解码存档（可在后台任务中跑，不碰 ECS）
pub fn decode_save_slot(slot: &SaveSlot) -> Option<LoadedSave> {
    let (meta, bytes) = read_files(slot)?;
    meta.into_loaded(slot, &bytes)
}

/// 仅比较当前槽位会保存的方块、朝向、配置与电线面板，忽略运行时 ID 和迭代顺序。
pub(crate) fn saved_layout_matches(slot: &SaveSlot, world: &WorldBlocks) -> bool {
    use oif_sim::blocks::{PersistentLayer, save_stores_facing};
    let kind = slot.kind();
    let Some(bytes) = persistent_storage::read_save_asset(&slot.storage_path(), BLOCKS_FILE) else {
        return false;
    };
    let mut stored = SaveBlocksData::default();
    if save_format::parse_blocks(&bytes, kind, Some(&mut stored)).is_err() {
        return false;
    }
    let mut count = 0;
    for (blocks, saved, system) in [
        (world.blocks(), stored.world.blocks(), false),
        (world.system_blocks(), stored.world.system_blocks(), true),
    ] {
        for (pos, block) in blocks {
            let settings = match block.kind.persistent_layer() {
                Some(PersistentLayer::Puzzle) if kind != SaveKind::Solution => system,
                Some(PersistentLayer::SolutionFactory) if kind != SaveKind::Puzzle => true,
                _ => continue,
            };
            count += 1;
            let Some(old) = saved.get(pos) else {
                return false;
            };
            if old.kind != block.kind
                || (save_stores_facing(block.kind) && old.facing != block.facing)
                || (settings
                    && world.block_settings().get(pos) != stored.world.block_settings().get(pos))
            {
                return false;
            }
        }
    }
    count == stored.world.blocks().len() + stored.world.system_blocks().len()
        && (kind == SaveKind::Puzzle
            || (stored.panels.len() == world.wire_face_panels().len()
                && stored.panels.iter().all(|(pos, normal)| {
                    world.blocks().get(pos).is_some_and(|block| {
                        world
                            .wire_face_panels()
                            .contains(&MaterialFace::new(block.id, *normal))
                    })
                })))
}

/// 判断谜题是否已有方案存档。
pub fn has_solutions_for_puzzle(puzzle: &str) -> bool {
    !persistent_storage::list_solution_names(puzzle).is_empty()
}

/// 谜题创作变更时清除旧方案，官方关卡始终保留玩家方案。
pub fn invalidate_solutions_for_puzzle(puzzle: &str) -> usize {
    if crate::shared::levels::is_builtin(puzzle) {
        return 0;
    }
    persistent_storage::list_solution_names(puzzle)
        .into_iter()
        .filter(|name| delete_save(&SaveSlot::solution(puzzle, name)))
        .count()
}

pub fn delete_save(slot: &SaveSlot) -> bool {
    persistent_storage::remove_save_folder(&slot.storage_path())
}

pub fn rename_save_folder(old: &SaveSlot, new: &SaveSlot) -> bool {
    if old.kind() != new.kind() {
        return false;
    }
    if old.solution.is_some() && old.puzzle != new.puzzle {
        return false;
    }
    let old_path = old.storage_path();
    let new_path = new.storage_path();
    if old_path == new_path {
        return true;
    }
    if new.puzzle.is_empty() || new.solution.as_deref().is_some_and(str::is_empty) {
        return false;
    }
    if persistent_storage::save_exists(&new_path) {
        warn!("Cannot rename save {old_path} to {new_path}: target already exists");
        return false;
    }
    if !persistent_storage::save_exists(&old_path) {
        warn!("Cannot rename save {old_path}: source missing");
        return false;
    }
    persistent_storage::rename_save_folder(&old_path, &new_path)
}

pub fn reset_solution_world(world: &mut WorldBlocks, puzzle_snapshot: &WorldBlocks) {
    *world = puzzle_snapshot.clone();
}
