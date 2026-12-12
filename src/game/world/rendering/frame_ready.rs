//! 主世界与渲染世界共用的首帧回执，按场景替换独立追踪。

use super::{
    BlockIconAssets, BlockRefraction, GoalGhostMaterial, PortalMaterial, ShadowProxyMaterial,
};
use bevy::asset::{AssetId, UntypedAssetId};
use bevy::camera::RenderTarget;
use bevy::core_pipeline::{
    schedule::{Core2d, Core3d},
    upscaling::{ViewUpscalingPipeline, upscaling},
};
use bevy::light::{EnvironmentMapLight, Skybox};
use bevy::pbr::PreparedMaterial;
use bevy::prelude::*;
use bevy::render::{
    Render, RenderApp, RenderSystems,
    erased_render_asset::ErasedRenderAssets,
    extract_component::{ExtractComponent, ExtractComponentPlugin},
    mesh::RenderMesh,
    render_asset::RenderAssets,
    render_resource::{CachedPipelineState, PipelineCache, PollType},
    renderer::{RenderDevice, RenderQueue, ViewQuery},
    texture::GpuImage,
    view::{ExtractedWindow, ViewTarget},
};
use bevy::shader::ShaderCacheError;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU8, Ordering},
};

/// 正在等待本次场景的资源和绘制管线。
const FRAME_WAITING: u8 = 0;
/// 首帧绘制命令已记录，尚未登记 GPU 完成回调。
const FRAME_RECORDED: u8 = 1;
/// 命令已提交，正在等待 GPU 完成。
const FRAME_SUBMITTED: u8 = 2;
/// GPU 已完成首帧。
const FRAME_READY: u8 = 3;
/// GPU 或管线出现不可恢复错误。
const FRAME_FAILED: u8 = 4;

/// 相机本次世界的回执；旧 GPU 回调只持有旧 Arc，不会放行新世界。
#[derive(Component, Clone, Default, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct SceneFrameReady {
    status: Arc<AtomicU8>,
    assets: Option<Arc<SceneFrameAssets>>,
}

impl SceneFrameReady {
    /// GPU 已完成首帧提交，离屏画面可供 UI 使用。
    pub fn is_ready(&self) -> bool {
        self.status.load(Ordering::Acquire) == FRAME_READY
    }

    /// 管线产生不可恢复错误，停止等待并由会话报告失败。
    pub fn is_failed(&self) -> bool {
        self.status.load(Ordering::Acquire) == FRAME_FAILED
    }
}

/// 首帧所需的 mesh、材质及相机纹理，只在世界替换时收集一次。
#[derive(Default)]
struct SceneFrameAssets {
    meshes: Vec<AssetId<Mesh>>,
    materials: Vec<UntypedAssetId>,
    images: Vec<AssetId<Image>>,
}

/// 仅有渲染后端时安装，记录最近一帧窗口是否有可绘制的目标。
#[derive(Resource, Clone, Default)]
pub(crate) struct WindowOutput(Arc<AtomicBool>);

impl WindowOutput {
    /// 遮罩与整窗截图共用窗口可用性，离屏世界独立检查 GPU 回执。
    pub(crate) fn available(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// 管理跨世界提取、资源就绪与 GPU 完成回调的生命周期。
pub(super) struct SceneReadinessPlugin;

impl Plugin for SceneReadinessPlugin {
    /// 为二维和三维目标注册同一组首帧回执系统。
    fn build(&self, app: &mut App) {
        app.add_plugins(ExtractComponentPlugin::<SceneFrameReady>::default())
            .add_systems(PostUpdate, capture_scene_frame_assets);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            let output = WindowOutput::default();
            render
                .insert_resource(output.clone())
                .add_systems(Core3d, record_ready_scene_frame.after(upscaling))
                .add_systems(Core2d, record_ready_scene_frame.after(upscaling))
                .add_systems(
                    Render,
                    acknowledge_scene_frame.in_set(RenderSystems::Cleanup),
                );
            app.insert_resource(output);
        }
    }
}

/// 主世界命令落地后冻结本次世界的渲染依赖，不复制整份渲染资源。
fn capture_scene_frame_assets(
    backend: Option<Res<WindowOutput>>,
    icons: Option<Res<BlockIconAssets>>,
    cover: Option<Res<crate::game::session::SessionBusyCover>>,
    meshes: Query<(
        &Mesh3d,
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<GoalGhostMaterial>>,
        Option<&MeshMaterial3d<BlockRefraction>>,
        Option<&MeshMaterial3d<PortalMaterial>>,
        Option<&MeshMaterial3d<ShadowProxyMaterial>>,
    )>,
    mut cameras: Query<(
        &mut SceneFrameReady,
        &RenderTarget,
        Option<&Skybox>,
        Option<&EnvironmentMapLight>,
        Option<&Camera3d>,
    )>,
) {
    for (mut frame, target, sky, env, world_camera) in &mut cameras {
        if frame.assets.is_some() || frame.is_ready() {
            continue;
        }
        if backend.is_none() {
            frame.status.store(FRAME_READY, Ordering::Release);
            continue;
        }
        let mut assets = SceneFrameAssets::default();
        if let Some(image) = cover.as_ref().and_then(|cover| cover.image.as_ref()) {
            assets.images.push(image.id());
        }
        if let Some(icons) = icons.as_ref() {
            assets.images.extend(
                icons
                    .icons
                    .values()
                    .chain(icons.paints.values())
                    .chain(&icons.selection)
                    .chain(&icons.light_panel)
                    .map(|image| image.id()),
            );
        }
        // UI 遮罩只等待自身纹理和绘制通道，菜单橱窗的动态 mesh 不属于它。
        if world_camera.is_some() {
            for (mesh, standard, ghost, refraction, portal, shadow) in &meshes {
                assets.meshes.push(mesh.id());
                assets.materials.extend(standard.map(|m| m.id().untyped()));
                assets.materials.extend(ghost.map(|m| m.id().untyped()));
                assets
                    .materials
                    .extend(refraction.map(|m| m.id().untyped()));
                assets.materials.extend(portal.map(|m| m.id().untyped()));
                assets.materials.extend(shadow.map(|m| m.id().untyped()));
            }
        }
        if let RenderTarget::Image(image) = target {
            assets.images.push(image.handle.id());
        }
        if let Some(image) = sky.and_then(|sky| sky.image.as_ref()) {
            assets.images.push(image.id());
        }
        if let Some(env) = env {
            assets.images.push(env.diffuse_map.id());
            assets.images.push(env.specular_map.id());
        }
        assets.meshes.sort_unstable();
        assets.meshes.dedup();
        assets.materials.sort_unstable();
        assets.materials.dedup();
        assets.images.sort_unstable();
        assets.images.dedup();
        frame.assets = Some(Arc::new(assets));
    }
}

/// 最终输出通道后检查 GPU 资产与管线，只有真正可绘制的帧进入提交阶段。
fn record_ready_scene_frame(
    view: ViewQuery<(&SceneFrameReady, &ViewTarget, &ViewUpscalingPipeline)>,
    pipelines: Res<PipelineCache>,
    meshes: Res<RenderAssets<RenderMesh>>,
    materials: Res<ErasedRenderAssets<PreparedMaterial>>,
    images: Res<RenderAssets<GpuImage>>,
) {
    let (frame, target, _) = view.into_inner();
    let Some(assets) = &frame.assets else {
        return;
    };
    if frame.status.load(Ordering::Acquire) != FRAME_WAITING {
        return;
    }
    if pipelines.pipelines().any(|pipeline| {
        matches!(
            &pipeline.state,
            CachedPipelineState::Err(
                ShaderCacheError::ProcessShaderError(_) | ShaderCacheError::CreateShaderModule(_)
            )
        )
    }) {
        frame.status.store(FRAME_FAILED, Ordering::Release);
        return;
    }
    if pipelines.waiting_pipelines().next().is_some()
        || target.out_texture_color_attachment(None).is_none()
        || assets.meshes.iter().any(|id| meshes.get(*id).is_none())
        || assets
            .materials
            .iter()
            .any(|id| materials.get(*id).is_none())
        || assets.images.iter().any(|id| images.get(*id).is_none())
    {
        return;
    }
    frame.status.store(FRAME_RECORDED, Ordering::Release);
}

/// Render 已提交命令后注册非阻塞回调，避免将 CPU 记录完成误判成 GPU 就绪。
fn acknowledge_scene_frame(
    frames: Query<&SceneFrameReady>,
    windows: Query<&ExtractedWindow, With<bevy::window::PrimaryWindow>>,
    output: Res<WindowOutput>,
    queue: Res<RenderQueue>,
    device: Res<RenderDevice>,
) {
    // present 取走表面纹理，纹理视图保留至下一帧提取窗口时才释放。
    let available = windows
        .single()
        .is_ok_and(|w| w.swap_chain_texture_view.is_some());
    output.0.store(available, Ordering::Relaxed);
    let mut pending = false;
    for frame in &frames {
        // 等待、记录和提交只由渲染线程推进，提交后只有 GPU 回调和失败分支竞争。
        match frame.status.load(Ordering::Acquire) {
            FRAME_RECORDED => {
                pending = true;
                let status = frame.status.clone();
                status.store(FRAME_SUBMITTED, Ordering::Release);
                queue.on_submitted_work_done(move || {
                    let _ = status.compare_exchange(
                        FRAME_SUBMITTED,
                        FRAME_READY,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                });
            }
            FRAME_SUBMITTED => pending = true,
            _ => {}
        }
    }
    if pending && let Err(error) = device.poll(PollType::Poll) {
        error!("first scene frame GPU poll failed: {error}");
        for frame in &frames {
            let _ = frame.status.compare_exchange(
                FRAME_SUBMITTED,
                FRAME_FAILED,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }
}
