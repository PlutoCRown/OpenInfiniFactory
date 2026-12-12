//! 验收器游玩态：半透明目标材料 + 自下而上扫光

use bevy::asset::RenderAssetUsages;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat,
};

use super::{BlockEntityIndex, BlockEntityLayer};
use crate::game::state::{BuilderMode, GameMode, PlacementState};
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

/// 验收预览的默认标记，0 为瞄准，1000 为常态，2000 为实物占用。
pub(super) const GOAL_IDLE_TAG: u32 = 1000;

/// 挂在结构首格的验收动画，所有格子共用同一个倾斜扫描面。
#[derive(Component)]
pub(super) struct AcceptanceSweep {
    bottom: f32,
    top: f32,
    elapsed: f32,
    duration: f32,
}

impl AcceptanceSweep {
    /// 沿着色器的扫描方向投影整组方块，给波纹和亮边留出余量。
    pub(super) fn new(positions: &[IVec3], turn_duration: f32) -> Self {
        let axis = Vec3::new(-0.22, 1.0, 0.14);
        let margin = axis.abs().element_sum() * 0.5 + 0.24;
        let mut low = f32::INFINITY;
        let mut high = f32::NEG_INFINITY;
        for &pos in positions {
            let center = crate::game::world::grid::grid_to_world(pos).dot(axis);
            low = low.min(center);
            high = high.max(center);
        }
        Self {
            bottom: low - margin,
            top: high + margin,
            elapsed: 0.0,
            duration: (turn_duration * 0.72).clamp(0.08, 0.36),
        }
    }

    /// 最高位区分普通预览，接着用八位记录进度、低二十三位记录带符号的扫描高度。
    fn sample(&mut self, delta: f32) -> Option<u32> {
        let progress = self.elapsed / self.duration;
        self.elapsed += delta;
        if progress >= 1.0 {
            return None;
        }
        let travel = ((progress - 0.14) / 0.86).max(0.0);
        let height = self.bottom + (self.top - self.bottom) * travel;
        let line = (height * 256.0).round() as i32;
        Some(
            0x8000_0000 | (((progress * 255.0).round() as u32) << 23) | (line as u32 & 0x007f_ffff),
        )
    }
}

/// 按连通验收结构同步本体与附件的淡入淡出，实例标记避免同材质的其他结构跟着变淡。
pub(super) fn sync_goal_occupancy(
    mut commands: Commands,
    mut sweeps: Query<&mut AcceptanceSweep>,
    time: Res<Time>,
    placement: Res<PlacementState>,
    world: Res<WorldBlocks>,
    index: Res<BlockEntityIndex>,
    showcase: Option<Res<crate::game::showcase::StartMenuShowcase>>,
    children: Query<&Children>,
    mut ghosts: Query<
        &mut MeshTag,
        Or<(
            With<MeshMaterial3d<GoalGhostMaterial>>,
            With<MeshMaterial3d<super::BlockRefraction>>,
        )>,
    >,
) {
    if ghosts.is_empty() {
        return;
    }
    let (world, index) = showcase
        .as_deref()
        .map_or((&*world, &*index), |s| s.goal_scene());
    // 只有游玩态的目标模型带淡出标记，主菜单展示不响应玩家准星。
    let aimed = placement
        .target
        .filter(|_| showcase.is_none())
        .map(|hit| hit.pos);
    for group in world.stored_acceptor_structures() {
        let sweep = group.positions.first().and_then(|&pos| {
            let entity = index.get_system(pos)?;
            let mut sweep = sweeps.get_mut(entity).ok()?;
            let sample = sweep.sample(time.delta_secs());
            if sample.is_none() {
                commands.entity(entity).remove::<AcceptanceSweep>();
            }
            sample
        });
        let occupied = group
            .positions
            .iter()
            .any(|p| world.blocks().contains_key(p));
        // 瞄准时整组加深，实物进入时优先让位。
        let target = if occupied {
            2 * GOAL_IDLE_TAG
        } else if aimed.is_some_and(|pos| group.positions.contains(&pos)) {
            0
        } else {
            GOAL_IDLE_TAG
        };
        let speed = if occupied {
            10000.0
        } else if target == 0 {
            7000.0
        } else {
            4000.0
        };
        let step = (time.delta_secs() * speed).round() as u32;
        for &pos in &group.positions {
            let Some(entity) = index.get_system(pos) else {
                continue;
            };
            let Ok(mut tag) = ghosts.get_mut(entity) else {
                continue;
            };
            let value = if let Some(sample) = sweep {
                sample
            } else if tag.value > 2 * GOAL_IDLE_TAG {
                // 扫过后从实物占用的低透明度平滑恢复预览。
                2 * GOAL_IDLE_TAG
            } else if tag.value < target {
                (tag.value + step).min(target)
            } else {
                tag.value.saturating_sub(step).max(target)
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
