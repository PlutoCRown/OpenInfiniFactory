//! 验收器游玩态：半透明目标材料 + 自下而上扫光

use bevy::asset::RenderAssetUsages;
use bevy::mesh::MeshTag;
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

/// 模式切换只替换生成器和验收器外壳，保留同格材料、工厂动画和静态分块。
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
        if matches!(data.kind, BlockKind::Generator | BlockKind::Goal) {
            scene.despawn_at(BlockEntityLayer::System, pos);
            frame.spawn(&mut scene, pos, data);
        }
    }
}

/// 按连通验收结构同步本体与附件的淡入淡出，实例标记避免同材质的其他结构跟着变淡。
pub(super) fn sync_goal_occupancy(
    time: Res<Time>,
    world: Res<WorldBlocks>,
    index: Res<BlockEntityIndex>,
    showcase: Option<Res<crate::game::showcase::StartMenuShowcase>>,
    children: Query<&Children>,
    mut ghosts: Query<&mut MeshTag, With<MeshMaterial3d<GoalGhostMaterial>>>,
) {
    if ghosts.is_empty() {
        return;
    }
    let (world, index) = showcase
        .as_deref()
        .map_or((&*world, &*index), |s| s.goal_scene());
    for group in world.stored_acceptor_structures() {
        let occupied = group
            .positions
            .iter()
            .any(|p| world.blocks().contains_key(p));
        // 实物进入时快速让位，移开后稍慢地恢复。标记用千分数表示占用程度。
        let step = (time.delta_secs() * if occupied { 10000.0 } else { 4000.0 }).round() as u32;
        for &pos in &group.positions {
            let Some(entity) = index.get_system(pos) else {
                continue;
            };
            let Ok(mut tag) = ghosts.get_mut(entity) else {
                continue;
            };
            let value = if occupied {
                (tag.value + step).min(1000)
            } else {
                tag.value.saturating_sub(step)
            };
            if tag.value == value {
                continue;
            }
            tag.value = value;
            if let Ok(attachments) = children.get(entity) {
                for child in attachments.iter() {
                    if let Ok(mut attachment) = ghosts.get_mut(child) {
                        attachment.value = value;
                    }
                }
            }
        }
    }
}

/// 与 WGSL `GoalGhostUniform` 对齐
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct GoalGhostUniform {
    pub base_color: Vec4,
    /// 扫速（格/秒）、波长（格）、相对半宽和波峰不透明度。
    pub params: Vec4,
    /// 安卓不透明回退通过像素覆盖率表现透明度。
    pub dither: u32,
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
            base_color: Vec4::new(c.red, c.green, c.blue, 0.32),
            params: Vec4::new(0.35, 2.2, 0.23, 0.76),
            dither: u32::from(cfg!(target_os = "android")),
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
