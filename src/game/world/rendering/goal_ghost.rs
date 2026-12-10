//! 验收器游玩态：半透明目标材料 + 自下而上扫光

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat,
};

use super::{BlockEntityIndex, BlockEntityLayer};
use crate::game::state::{BuilderMode, GameMode};
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;

use super::SceneChunkMeshes;
use super::scene_render::{SceneRenderMut, VisualFrame};
use crate::game::blocks::BlockKind;

/// 模式切换只替换系统层验收器，保留同格材料、工厂动画和静态分块。
pub(super) fn sync_goal_play_visual_on_builder_mode(
    mode: Res<State<GameMode>>,
    builder_mode: Res<BuilderMode>,
    render_assets: Option<ResMut<WorldRenderAssets>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    world: Res<WorldBlocks>,
    mut block_index: ResMut<BlockEntityIndex>,
    mut chunks: ResMut<SceneChunkMeshes>,
) {
    if *mode.get() != GameMode::Playing {
        return;
    }
    let Some(mut render_assets) = render_assets else {
        return;
    };
    let play = *builder_mode == BuilderMode::Play;
    if render_assets
        .goal_play_visual
        .is_none_or(|current| current == play)
    {
        return;
    }
    render_assets.set_goal_play_visual(play);
    let mut scene = SceneRenderMut {
        commands: &mut commands,
        meshes: &mut meshes,
        render_assets: &render_assets,
        block_index: &mut block_index,
        scene_chunks: &mut chunks,
    };
    let animations = default();
    let frame = VisualFrame::editing(&world, &animations);
    for (&pos, &data) in world.system_blocks() {
        if data.kind == BlockKind::Goal {
            scene.despawn_at(BlockEntityLayer::System, pos);
            frame.spawn(&mut scene, pos, data);
        }
    }
}

/// 与 WGSL `GoalGhostUniform` 对齐
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct GoalGhostUniform {
    pub base_color: Vec4,
    pub sweep_color: Vec4,
    /// x: 扫光速度（圈/秒）
    pub params: Vec4,
}

/// 半透明目标材料 + 扫光
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct GoalGhostMaterial {
    #[uniform(0)]
    pub uniform: GoalGhostUniform,
    #[texture(1)]
    #[sampler(2)]
    pub base_color_texture: Handle<Image>,
}

/// 由标准材质生成验收器幽灵材质
pub(crate) fn goal_ghost_from_standard(
    standard: &StandardMaterial,
    white: &Handle<Image>,
) -> GoalGhostMaterial {
    let c = standard.base_color.to_linear();
    GoalGhostMaterial {
        uniform: GoalGhostUniform {
            base_color: Vec4::new(c.red, c.green, c.blue, 0.84),
            // 柔和高光，避免过曝发白
            sweep_color: Vec4::new(0.22, 0.26, 0.30, 1.0),
            // x: 世界单位/秒；y: 约 2.2 格一道光；z: 光带半宽（相对周期）
            params: Vec4::new(0.35, 2.2, 0.07, 0.0),
        },
        base_color_texture: standard
            .base_color_texture
            .clone()
            .unwrap_or_else(|| white.clone()),
    }
}

/// 1×1 白贴图，无材料贴图时回退
pub(crate) fn white_pixel_image() -> Image {
    Image::new_fill(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255, 255, 255, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}
