impl SaveMeta {
    /// 初始化存档元数据，谜题提供过滤器，方案引用所属谜题。
    fn new(slot: &SaveSlot, hotbar: Option<SavedHotbar>, player: Option<PlayerSave>) -> Self {
        let kind = slot.kind();
        Self {
            version: SAVE_VERSION,
            kind,
            puzzle_id: (kind == SaveKind::Solution).then(|| slot.puzzle.clone()),
            hotbar,
            player,
            factory_block_filter: (kind == SaveKind::Puzzle).then(FactoryBlockFilter::default),
            ..Self::default()
        }
    }

    /// 新建模板和临时世界使用相同的名字及起始时间。
    fn initialize(&mut self, name: &str) {
        self.name = Some(name.trim().to_owned());
        self.created_at = Some(unix_now_secs());
        self.updated_at = self.created_at;
    }

    /// 一次读入父谜题构建快照，方案仅覆盖工厂层与玩家信息。
    fn into_loaded(mut self, slot: &SaveSlot, bytes: &[u8]) -> Option<LoadedSave> {
        let kind = self.kind;
        if kind != slot.kind() || slot.solution.is_some() != (kind == SaveKind::Solution) {
            return None;
        }
        let hotbar = self.hotbar;
        let mut player = self.player.take();
        let mut puzzle_snapshot = None;
        let mut puzzle_id = None;
        let mut blocks = SaveBlocksData::default();
        if kind == SaveKind::Solution {
            let id = &slot.puzzle;
            if self
                .puzzle_id
                .as_ref()
                .is_some_and(|value| !value.is_empty() && value != id)
            {
                warn!("Solution save path puzzle `{id}` disagrees with meta puzzle_id");
                return None;
            }
            let (puzzle, base) = read_files(&SaveSlot::puzzle(id))?;
            if puzzle.kind != SaveKind::Puzzle {
                return None;
            }
            self = puzzle;
            player = player.or_else(|| self.solution_spawn.clone());
            save_format::parse_blocks(&base, SaveKind::Puzzle, Some(&mut blocks)).ok()?;
            puzzle_snapshot = Some(blocks.world.clone());
            puzzle_id = Some(id.clone());
        }
        save_format::parse_blocks(bytes, kind, Some(&mut blocks)).ok()?;
        let world = if kind == SaveKind::Puzzle {
            blocks.world
        } else {
            world_from_free_blocks(blocks)
        };
        let puzzle = kind != SaveKind::Free;
        Some(LoadedSave {
            world,
            puzzle_snapshot,
            puzzle_id,
            hotbar,
            player,
            lighting: resolve_lighting(&self),
            solution_spawn: self.solution_spawn.filter(|_| puzzle),
            solution_hotbar: self.solution_hotbar.filter(|_| puzzle),
            factory_block_filter: self.factory_block_filter.filter(|_| puzzle),
        })
    }
}

/// 序列化元数据，扩展字段与只读检查统一由存储入口保留。
fn write_meta(slot: &SaveSlot, meta: &SaveMeta) -> bool {
    match serde_json::to_string_pretty(meta) {
        Ok(text) => persistent_storage::write_save_text(&slot.storage_path(), META_FILE, &text),
        Err(error) => {
            warn!("Failed to serialize save meta: {error}");
            false
        }
    }
}

/// 只修改元数据，保留原存档完整性检查与内建关卡权限检查。
fn update_meta(slot: &SaveSlot, edit: impl FnOnce(&mut SaveMeta)) -> bool {
    let Some(mut meta) = read_meta(slot) else {
        return false;
    };
    edit(&mut meta);
    write_meta(slot, &meta)
}

/// 保存玩家当前进度并沿用已有名称、世界设置、扩展及已获得的通关状态。
fn write_save(slot: &SaveSlot, world: &WorldBlocks, mut meta: SaveMeta) -> bool {
    if slot.is_read_only() {
        return false;
    }
    let now = unix_now_secs();
    let existing = read_meta(slot);
    let is_new = existing.is_none();
    if let Some(old) = existing {
        meta = SaveMeta {
            version: SAVE_VERSION,
            kind: meta.kind,
            hotbar: meta.hotbar,
            player: meta.player,
            puzzle_id: meta.puzzle_id,
            completed: meta.completed || old.completed,
            ..old
        };
    }
    meta.created_at.get_or_insert(now);
    meta.updated_at = Some(now);
    let path = slot.storage_path();
    if !write_meta(slot, &meta) {
        return false;
    }
    let blocks = save_format::encode_blocks(world, slot.kind());
    if !persistent_storage::write_save_bytes(&path, BLOCKS_FILE, &blocks) {
        return false;
    }
    // 只为新建的顶层存档补默认图，已有存档清空天空盒后不得在普通保存时复原。
    if is_new
        && slot.kind() != SaveKind::Solution
        && persistent_storage::read_save_asset(&path, SKYBOX_FILE).is_none()
    {
        persistent_storage::write_save_bytes(&path, SKYBOX_FILE, DEFAULT_SKYBOX_PNG);
    }
    true
}

/// 按标准存档类型归一化元数据，统一缺省值及浮点表示后再比较权限。
pub(crate) fn canonical_metadata(bytes: &[u8]) -> Option<serde_json::Value> {
    let meta: SaveMeta = serde_json::from_slice(bytes).ok()?;
    serde_json::to_value(meta).ok()
}

/// 存档与列表共用 Unix 秒时间戳，浏览器从 JavaScript 读取毫秒。
pub(crate) fn unix_now_secs() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// 记录进入存档的时间；进入 Solution 时同步更新所属 Puzzle
pub fn mark_save_played(slot: &SaveSlot) -> bool {
    let now = unix_now_secs();
    let mark = |target: &SaveSlot| update_meta(target, |meta| meta.last_play_time = Some(now));
    let updated = mark(slot);
    (slot.kind() != SaveKind::Solution || mark(&SaveSlot::puzzle(&slot.puzzle))) && updated
}

/// 切换收藏状态，只写入存档元数据。
pub fn toggle_save_favorite(slot: &SaveSlot) -> bool {
    update_meta(slot, |meta| meta.favorite = !meta.favorite)
}

/// 把 meta 里的 sun / ambient / 旧 sun_direction 合成运行时配置
fn resolve_lighting(meta: &SaveMeta) -> PuzzleLighting {
    let defaults = PuzzleLighting::default();
    let sun = meta.sun.clone().unwrap_or_default();
    let ambient = meta.ambient.clone().unwrap_or_default();
    let intensity = |value: Option<f32>, fallback| {
        value
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(fallback)
    };
    let rgb = |raw: [f32; 3]| {
        raw.iter()
            .all(|c| c.is_finite())
            .then(|| raw.map(|c| c.clamp(0.0, 8.0)))
    };
    let color = |[r, g, b]: [f32; 3]| Color::srgb(r, g, b);
    let sunlight = sun.color.and_then(rgb).or_else(|| {
        sun.color_temperature
            .filter(|k| k.is_finite())
            .map(kelvin_to_srgb)
    });
    PuzzleLighting {
        sky_preset: sun.sky_preset,
        direction: sun
            .direction
            .or(meta.sun_direction)
            .map(|v| Vec3::from_array(v).normalize_or_zero())
            .filter(|v| *v != Vec3::ZERO),
        illuminance: intensity(sun.illuminance, defaults.illuminance),
        skybox_brightness: intensity(sun.skybox_brightness, defaults.skybox_brightness),
        ambient_brightness: intensity(ambient.brightness, defaults.ambient_brightness),
        color: sunlight.map_or(defaults.color, color),
        ambient_color: ambient
            .color
            .and_then(rgb)
            .map_or(defaults.ambient_color, color),
    }
}

/// 色温（K）→ 近似 sRGB（Tanner Helland）
fn kelvin_to_srgb(kelvin: f32) -> [f32; 3] {
    let temp = (kelvin.clamp(1000.0, 40000.0) / 100.0) as f64;
    let (r, g, b) = if temp <= 66.0 {
        let r = 255.0;
        let g = (99.4708025861 * temp.ln() - 161.1195681661).clamp(0.0, 255.0);
        let b = if temp <= 19.0 {
            0.0
        } else {
            (138.5177312231 * (temp - 10.0).ln() - 305.0447927307).clamp(0.0, 255.0)
        };
        (r, g, b)
    } else {
        let r = (329.698727446 * (temp - 60.0).powf(-0.1332047592)).clamp(0.0, 255.0);
        let g = (288.1221695283 * (temp - 60.0).powf(-0.0755148492)).clamp(0.0, 255.0);
        let b = 255.0;
        (r, g, b)
    };
    [(r / 255.0) as f32, (g / 255.0) as f32, (b / 255.0) as f32]
}

/// 读取成对的元数据和方块文件，保持底层共享字节的所有权。
fn read_files(slot: &SaveSlot) -> Option<(SaveMeta, std::sync::Arc<[u8]>)> {
    let path = slot.storage_path();
    let meta = persistent_storage::read_save_asset(&path, META_FILE)?;
    let meta = serde_json::from_slice(&meta).ok()?;
    let bytes = persistent_storage::read_save_asset(&path, BLOCKS_FILE)?;
    Some((meta, bytes))
}

/// 列表和设置仍校验完整方块文件，但不构建世界。
fn read_meta(slot: &SaveSlot) -> Option<SaveMeta> {
    let (meta, bytes) = read_files(slot)?;
    save_format::parse_blocks(&bytes, meta.kind, None).ok()?;
    Some(meta)
}

/// 完成自由世界或已叠加方案的工厂附件，按新分配的方块标识挂载面板。
pub(crate) fn world_from_free_blocks(blocks: SaveBlocksData) -> WorldBlocks {
    let mut world = blocks.world;
    world.rebuild_factory_attachments();
    for (pos, normal) in blocks.panels {
        if let Some(block) = world
            .blocks()
            .get(&pos)
            .filter(|b| b.kind == BlockKind::Wire)
        {
            world.set_wire_face_panel(MaterialFace::new(block.id, normal), true);
        }
    }
    world
}
