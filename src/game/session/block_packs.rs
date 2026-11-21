//! 在解释存档里的字符串 ID 前安装当前关卡的资源包。

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::game::{
    material_blocks::{
        self, MaterialBlockRegistry, MaterialPackRegistries, PaintMaterialRegistry,
        StampMaterialRegistry,
    },
    scene_blocks::{self, SceneBlockRegistry},
};
use crate::shared::{
    asset_io,
    save::{LoadedSave, SaveSlot, decode_save_slot},
};

/// 当前注册表正在使用的关卡附加资源。
#[derive(Resource, Default)]
pub(super) struct ActiveBlockPacks(Option<String>);

/// 读档阶段可以同时更换模拟目录和渲染资源注册表。
#[derive(SystemParam)]
pub(super) struct SessionBlockPacks<'w> {
    active: ResMut<'w, ActiveBlockPacks>,
    scenes: ResMut<'w, SceneBlockRegistry>,
    materials: ResMut<'w, MaterialBlockRegistry>,
    stamps: ResMut<'w, StampMaterialRegistry>,
    paints: ResMut<'w, PaintMaterialRegistry>,
}

impl SessionBlockPacks<'_> {
    /// 记录当前注册范围，供创建方案失败时恢复。
    pub fn scope(&self) -> Option<String> {
        self.active.0.clone()
    }

    /// 失败和退出时恢复可用的资源目录。
    pub fn restore(&mut self, puzzle: Option<&str>) {
        if let Err(error) = self.select(puzzle) {
            warn!("could not restore previous block packs: {error}");
        }
    }

    /// 切换注册范围，先准备所有资源，再同时安装新目录。
    fn select(&mut self, puzzle: Option<&str>) -> Result<bool, String> {
        if self.active.0.as_deref() == puzzle {
            return Ok(false);
        }
        let root = puzzle.map(asset_io::save_directory);
        let scenes = scene_blocks::prepare_scene_packs(root.as_deref())?;
        let materials = material_blocks::prepare_material_packs(root.as_deref())?;
        scenes.install(&mut self.scenes);
        materials.install(MaterialPackRegistries {
            materials: &mut self.materials,
            stamps: &mut self.stamps,
            paints: &mut self.paints,
        });
        self.active.0 = puzzle.map(str::to_owned);
        Ok(true)
    }

    /// 解析存档时使用所属 Puzzle（或独立 Free）的资源，失败则恢复原目录。
    pub fn decode(&mut self, slot: &SaveSlot) -> Option<(LoadedSave, bool)> {
        let root = asset_io::save_directory(&slot.puzzle).join("assets");
        let puzzle = asset_io::is_dir(&root).then_some(slot.puzzle.as_str());
        let previous = self.active.0.clone();
        let changed = match self.select(puzzle) {
            Ok(changed) => changed,
            Err(error) => {
                warn!("could not load block packs for {}: {error}", slot.puzzle);
                return None;
            }
        };
        if let Some(loaded) = decode_save_slot(slot) {
            return Some((loaded, changed));
        }
        if changed {
            self.restore(previous.as_deref());
        }
        None
    }
}

/// 回到首页时使橱窗和后续关卡只使用全局资源。
pub(super) fn reset_block_packs(mut packs: SessionBlockPacks) {
    packs.restore(None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{
        blocks::{
            BlockData, BlockKind, install_material_catalog, install_paint_catalog,
            install_scene_catalog, install_stamp_catalog, material_catalog, paint_catalog,
            scene_catalog, stamp_catalog,
        },
        world::{
            direction::Facing,
            grid::{BlockSettings, GoalSettings},
        },
    };
    use crate::shared::{
        persistent_storage::write_ephemeral_save,
        save_format::{SaveBlocksData, SavedBlock, encode_blocks},
    };
    use bevy::ecs::system::SystemState;

    /// 确认方案读取所属谜题的场景与材料 ID，切换回全局时移除局部注册。
    #[test]
    fn puzzle_packs_are_registered_before_solution_decoding() {
        let existing_catalogs = (
            scene_catalog(),
            material_catalog(),
            stamp_catalog(),
            paint_catalog(),
        );
        let puzzle = "ctm-only-local-test";
        let scene = "test_local_joined_wall";
        let material = "test_local_joined_enamel";
        let slot = SaveSlot::solution(puzzle, "test");
        let test_assets = [
            (
                "scene_blocks",
                scene,
                include_bytes!("../../../assets/scene_blocks/joined_wall_panel/connected.png")
                    .as_slice(),
            ),
            (
                "material_blocks",
                material,
                include_bytes!("../../../assets/material_blocks/joined_enamel/connected.png")
                    .as_slice(),
            ),
        ];
        for (category, id, atlas) in test_assets {
            let root = format!("assets/{category}/{id}");
            let meta = format!(
                r#"{{"id":"{id}","connectable":[false,false,false,false,false,false],"connected_texture":{{"atlas":"connected.png"}}}}"#
            );
            write_ephemeral_save(puzzle, &format!("{root}/meta.json"), meta.as_bytes());
            write_ephemeral_save(puzzle, &format!("{root}/connected.png"), atlas);
            write_ephemeral_save(puzzle, &format!("{root}/texture.png"), atlas);
        }
        let mut world = World::new();
        world.init_resource::<ActiveBlockPacks>();
        world.init_resource::<SceneBlockRegistry>();
        world.init_resource::<MaterialBlockRegistry>();
        world.init_resource::<StampMaterialRegistry>();
        world.init_resource::<PaintMaterialRegistry>();
        let mut state = SystemState::<SessionBlockPacks>::new(&mut world);
        let mut packs = state.get_mut(&mut world).unwrap();
        packs.select(Some(puzzle)).unwrap();
        let scene_id = scene_catalog().id_by_string(scene).unwrap();
        let material_id = material_catalog().id_by_string(material).unwrap();
        let mut goal =
            SavedBlock::from_block_data(IVec3::Y, BlockData::new(BlockKind::Goal, Facing::North));
        goal.settings = Some(BlockSettings::Goal(GoalSettings {
            material: material_id,
            facing: Facing::North,
            stamps: [Some(stamp_catalog().id_by_string("red").unwrap()); 4],
            paints: [Some(paint_catalog().id_by_string("red").unwrap()); 4],
        }));
        let blocks = SaveBlocksData {
            scene_blocks: vec![SavedBlock::from_block_data(
                IVec3::ZERO,
                BlockData::new(BlockKind::Scene(scene_id), Facing::North),
            )],
            system_blocks: vec![goal],
            ..Default::default()
        };
        write_ephemeral_save(puzzle, "blocks.bin", &encode_blocks(&blocks));
        write_ephemeral_save(puzzle, "meta.json", br#"{"version":1,"kind":"puzzle"}"#);
        let solution = slot.storage_path();
        write_ephemeral_save(
            &solution,
            "meta.json",
            br#"{"version":1,"kind":"solution"}"#,
        );
        write_ephemeral_save(
            &solution,
            "blocks.bin",
            &encode_blocks(&SaveBlocksData::default()),
        );
        packs.select(None).unwrap();
        assert!(scene_catalog().id_by_string(scene).is_none());
        assert!(material_catalog().id_by_string(material).is_none());

        let (mut loaded, changed) = packs.decode(&slot).unwrap();
        assert!(changed);
        assert_eq!(
            loaded.world.blocks()[&IVec3::ZERO].kind,
            BlockKind::Scene(scene_id)
        );
        assert_eq!(loaded.world.goal_settings(IVec3::Y).material, material_id);
        let cleaned = loaded.world.goal_settings(IVec3::Y);
        assert_eq!((cleaned.stamps, cleaned.paints), ([None; 4], [None; 4]));
        let original = GoalSettings {
            stamps: [Some(stamp_catalog().id_by_string("red").unwrap()); 4],
            paints: [Some(paint_catalog().id_by_string("red").unwrap()); 4],
            ..GoalSettings::default()
        };
        loaded.world.set_goal_settings(IVec3::Y, original);
        assert_eq!(loaded.world.goal_settings(IVec3::Y), original);
        let mut history = crate::game::edit_history::EditHistory::default();
        assert!(
            crate::game::edit_history::apply_block_settings_with_history(
                &mut history,
                &mut loaded.world,
                IVec3::Y,
                |world| world.set_goal_settings(
                    IVec3::Y,
                    GoalSettings {
                        material: material_id,
                        ..original
                    }
                )
            )
        );
        assert_eq!(loaded.world.goal_settings(IVec3::Y), cleaned);
        history.undo(&mut loaded.world, &mut default()).unwrap();
        assert_eq!(loaded.world.goal_settings(IVec3::Y), original);
        assert!(!history.can_undo());
        let registered_atlas = packs
            .materials
            .get(material_id)
            .unwrap()
            .connected_texture
            .as_ref()
            .unwrap()
            .atlas
            .clone();
        assert!(asset_io::is_file(&registered_atlas));
        packs.select(None).unwrap();
        assert!(scene_catalog().id_by_string(scene).is_none());
        assert!(material_catalog().id_by_string(material).is_none());
        install_scene_catalog(existing_catalogs.0);
        install_material_catalog(existing_catalogs.1);
        install_stamp_catalog(existing_catalogs.2);
        install_paint_catalog(existing_catalogs.3);
    }
}
