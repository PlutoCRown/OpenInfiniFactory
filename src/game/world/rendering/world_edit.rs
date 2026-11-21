//! 编辑操作共用的世界、撤销历史和场景刷新资源。

use crate::game::edit_history::EditHistory;
use crate::game::simulation::structure_state::StructureState;
use crate::game::world::grid::WorldBlocks;

use super::scene_render::SceneRenderMut;

/// 供放置、旋转和选择工具提交格子变更。
pub struct WorldEditScene<'a, 'b, 's> {
    pub scene: SceneRenderMut<'a, 'b, 's>,
    pub world: &'a mut WorldBlocks,
    pub structure_state: &'a mut StructureState,
    pub edit_history: &'a mut EditHistory,
}
