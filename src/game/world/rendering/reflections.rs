//! 游玩相机的可切换屏幕空间反射，保留原始材质供预览和动画使用。

use bevy::core_pipeline::prepass::DeferredPrepass;
use bevy::material::OpaqueRendererMethod;
use bevy::pbr::ScreenSpaceReflections;
use bevy::prelude::*;
use bevy::shader::{Shader, Source};
use std::collections::HashMap;

use super::{BlockEntity, scene_chunks::SceneChunkMesh};
use crate::game::cameras::GameplayCamera;
use crate::game::world::grid::WorldBlocks;
use crate::shared::config::{GameConfig, desktop_reflections_supported};

/// 记录当前渲染副本与源材质，切换设置后可恢复原句柄。
#[derive(Component)]
pub(crate) struct ReflectionSource {
    pub(crate) original: Handle<StandardMaterial>,
    deferred: Handle<StandardMaterial>,
}

impl ReflectionSource {
    /// 动画和外观切换按源材质判断，保留调用方刚替换的新材质。
    pub(crate) fn original<'a>(
        source: Option<&'a Self>,
        current: &'a Handle<StandardMaterial>,
    ) -> &'a Handle<StandardMaterial> {
        source
            .filter(|s| &s.deferred == current)
            .map_or(current, |s| &s.original)
    }
}

/// 只为真实方块及其零件选择延迟通道，透明物、预览和自定义特效继续走各自材质。
pub(super) fn sync_reflections(
    mut commands: Commands,
    config: Res<GameConfig>,
    world: Res<WorldBlocks>,
    cameras: Query<(Entity, Has<ScreenSpaceReflections>), With<GameplayCamera>>,
    blocks: Query<(), Or<(With<BlockEntity>, With<SceneChunkMesh>)>>,
    parents: Query<&ChildOf>,
    mut surfaces: Query<(
        Entity,
        &mut MeshMaterial3d<StandardMaterial>,
        Option<&ReflectionSource>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    mut copies: Local<HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>>,
) {
    let Ok((camera, active)) = cameras.single() else {
        copies.clear();
        return;
    };
    let enabled = desktop_reflections_supported()
        && config.screen_space_reflections
        && (!world.blocks().is_empty() || !world.system_blocks().is_empty());
    if !enabled && !active {
        return;
    }
    if !enabled {
        commands
            .entity(camera)
            .remove::<(ScreenSpaceReflections, DeferredPrepass)>();
        for (entity, mut handle, source) in &mut surfaces {
            if let Some(source) = source {
                if handle.0 == source.deferred {
                    handle.0 = source.original.clone();
                }
                commands.entity(entity).remove::<ReflectionSource>();
            }
        }
        copies.clear();
        return;
    }

    // 传送带等可变材质按资产事件同步，同一源在全世界只需刷新一次。
    for event in events.read() {
        match event {
            AssetEvent::Modified { id } => {
                if let Some(copy) = copies.get(id)
                    && let Some(mut value) = materials.get(*id).cloned()
                {
                    value.opaque_render_method = OpaqueRendererMethod::Deferred;
                    materials
                        .insert(copy.id(), value)
                        .expect("live reflection material");
                }
            }
            AssetEvent::Removed { id } => {
                copies.remove(id);
            }
            _ => {}
        }
    }
    for (entity, mut handle, source) in &mut surfaces {
        if active && !handle.is_changed() {
            continue;
        }
        if source.is_some_and(|s| handle.0 == s.deferred) {
            continue;
        }
        if source.is_none()
            && !blocks.contains(entity)
            && !parents
                .iter_ancestors(entity)
                .any(|parent| blocks.contains(parent))
        {
            continue;
        }
        let Some(material) = materials.get(&handle.0) else {
            continue;
        };
        if material.unlit || !matches!(material.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_))
        {
            if source.is_some() {
                commands.entity(entity).remove::<ReflectionSource>();
            }
            continue;
        }
        let original = handle.0.clone();
        let copy = if let Some(copy) = copies.get(&original.id()) {
            copy.clone()
        } else {
            let mut value = material.clone();
            value.opaque_render_method = OpaqueRendererMethod::Deferred;
            let copy = materials.add(value);
            copies.insert(original.id(), copy.clone());
            copy
        };
        handle.0 = copy.clone();
        commands.entity(entity).insert(ReflectionSource {
            original,
            deferred: copy,
        });
    }
    if !active {
        commands.entity(camera).insert(ScreenSpaceReflections {
            // 光滑表面追踪屏幕反射，磨砂表面交给主光照的预过滤环境贴图。
            max_perceptual_roughness: 0.28..0.36,
            // 近景会覆盖大量像素，缩短每条反射射线的搜索并保留命中后的精细定位。
            linear_steps: 8,
            bisection_steps: 3,
            edge_fadeout: 0.01..0.08,
            ..default()
        });
    }
}

/// Bevy 0.20 的主光照已处理区间外的环境高光，反射通道可直接沿用原色。
const SSR_SURFACE_FILTER: &str = r#"
    if (frag_coord.z <= 0.0 ||
        perceptual_roughness < ssr_settings.min_perceptual_roughness ||
        perceptual_roughness > ssr_settings.max_perceptual_roughness) {
        return fragment;
    }
"#;

/// 在 Bevy 反射着色器读取粗糙度后跳过无反射像素，版本不匹配时保留原实现。
pub(super) fn patch_ssr_surfaces(mut shaders: ResMut<Assets<Shader>>, mut finished: Local<bool>) {
    if *finished {
        return;
    }
    let Some((id, shader)) = shaders
        .iter()
        .find(|(_, shader)| shader.path.ends_with("/ssr.wesl"))
    else {
        return;
    };
    *finished = true;
    let Source::Wesl(source) = &shader.source else {
        warn!("SSR surface filter skipped: unexpected shader format");
        return;
    };
    let anchor = "let perceptual_roughness = pbr_input.material.perceptual_roughness;";
    if source.matches(anchor).count() != 1 {
        warn!("SSR surface filter skipped: unexpected shader source");
        return;
    }
    let patched = source.replacen(anchor, &format!("{anchor}{SSR_SURFACE_FILTER}"), 1);
    shaders.get_mut(id).unwrap().source = Source::Wesl(patched.into());
    info!("SSR surface filter installed");
}
