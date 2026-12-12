//! 世界渲染：场景实体、方块生成、预览与特效

mod block_icons;
/// 在系统块的透明外壳下绘制折射。
mod block_refraction;
mod components;
/// 解析立方体的连接纹理面，并刷新动态材料。
pub(crate) mod connected_texture;
mod connectors;
pub(crate) mod depth_bias;
mod directional_shadows;
/// 预制碎块与受力动画。
mod shards;
pub(crate) use block_refraction::BlockRefraction;
/// 按透明绘制顺序叠加程序化天空和编辑框。
mod view_layers;
pub(crate) mod world_texture;
pub(crate) use view_layers::{EditBounds, EditBoundsOverlay};
mod frame_ready;
mod fx;
pub(crate) mod goal_ghost;
/// 复用离屏图标相机与资源遍历供烘焙工具调用。
pub(crate) mod icons;
mod lighting;
pub(crate) mod portal_material;
mod previews;
mod reflections;
mod scene;
mod scene_chunks;
pub(crate) use reflections::ReflectionSource;
mod scene_mesh;
/// 按实际网格轮廓剔除同种方块的接触面。
mod shared_faces;
pub(crate) use shared_faces::{JoiningBlock, has_unit_cube_faces};
mod entity_index;
mod incremental;
pub(crate) mod shadow_proxy_material;
mod skybox;
pub(crate) mod spawn;
mod ssao_background;
/// 持续显示焊接连接的动态电弧。
mod weld_arc;
pub(crate) use incremental::{PendingTeleportSnap, refresh_animated_edit};
mod scene_render;

pub use entity_index::BlockEntityIndex;
pub(crate) use incremental::apply_turn_output;
pub use incremental::{block_data_at, refresh_edit_changes};
pub use scene_render::SceneRenderMut;

pub use crate::game::world::render_assets::WorldRenderAssets;

pub use block_icons::{
    LIGHT_PANEL_ICON_RELPATH, SELECTION_ICON_RELPATH, bakeable_block_icon_kinds,
    baked_block_icon_only_id, baked_block_icon_path, baked_block_icon_relpath,
    light_panel_icon_path, selection_icon_path,
};

pub(crate) use components::BlockIconRenderEntity;
pub(crate) use components::GeneratorConfigMaterialPreview;
pub use components::{
    AimFaceHighlight, BlockEntity, BlockEntityLayer, BlockIconAssets, BlockIconRenderRoot,
    EditPreview, FactoryDebugOverlay, GameplayScene, HoverStructureBounds, PendingGeneratedPreview,
    StructureBounds, block_face_highlight_transform,
};
pub use frame_ready::SceneFrameReady;
pub(crate) use frame_ready::WindowOutput;
pub(crate) use fx::SceneEffect;
pub use goal_ghost::GoalGhostMaterial;
pub use icons::setup_block_icons;
pub(crate) use lighting::{direct_illuminance, gameplay_ambient_light};
pub use lighting::{environment_map_light, resolved_sun_direction};
pub use portal_material::{PortalFlashQueue, PortalMaterial};
pub use previews::{despawn_edit_previews, spawn_block_preview};
pub(crate) use scene::{WorldRenderAssetDeps, setup_scene};
pub use scene::{gameplay_ssao, sync_ssao_settings, teardown_playing_scene};
pub use scene_chunks::{
    SceneChunkMeshes, clear_scene_chunks, forget_scene_chunks, rebuild_all_scene_chunks,
    sync_scene_chunks_for_positions,
};
pub use scene_render::{despawn_world, rebuild_world, rebuild_world_with_runtime_animations};
pub use shadow_proxy_material::ShadowProxyMaterial;
pub use spawn::{SpawnBlockOpts, SpawnMode, spawn_pending_generated_block};
pub(crate) use spawn::{factory_debug_overlay_material, spawn_factory_debug_overlay};

use super::animation;
use crate::game::schedule::GameSet;
use crate::game::{material_blocks, scene_blocks};
use bevy::camera::visibility::VisibilitySystems;
use bevy::prelude::*;

/// 拥有资源包、世界渲染索引和相机呈现系统。
pub struct WorldRenderingPlugin;

impl Plugin for WorldRenderingPlugin {
    /// 集中注册世界材质、环境系统和按表现顺序执行的动作。
    fn build(&self, app: &mut App) {
        directional_shadows::install_3d_shadow_view_filter(app);
        ssao_background::install_ssao_background_filter(app);
        if crate::shared::config::desktop_reflections_supported()
            && app.get_sub_app(bevy::render::RenderApp).is_some()
        {
            app.add_systems(Update, reflections::patch_ssr_surfaces);
        }
        app.init_resource::<BlockEntityIndex>()
            .init_resource::<SceneChunkMeshes>()
            .init_resource::<PortalFlashQueue>()
            .init_resource::<connected_texture::ConnectedMaterialDirty>()
            .add_observer(connected_texture::queue_new_material)
            .init_resource::<crate::game::cameras::GameplayRenderThrottle>()
            .init_resource::<scene_blocks::SceneBlockRegistry>()
            .init_resource::<material_blocks::MaterialBlockRegistry>()
            .init_resource::<material_blocks::StampMaterialRegistry>()
            .init_resource::<material_blocks::PaintMaterialRegistry>()
            .insert_resource(ClearColor(crate::game::cameras::MENU_CLEAR))
            .init_resource::<bevy::light::DirectionalLightShadowMap>()
            .add_plugins((
                frame_ready::SceneReadinessPlugin,
                view_layers::ViewLayersPlugin,
                MaterialPlugin::<GoalGhostMaterial>::default(),
                MaterialPlugin::<BlockRefraction>::default(),
                MaterialPlugin::<PortalMaterial>::default(),
                weld_arc::WeldArcPlugin,
                shards::ShardPlugin,
                MaterialPlugin::<ShadowProxyMaterial>::default(),
            ))
            .add_systems(
                PostUpdate,
                shared_faces::sync_shared_faces.after(bevy::transform::TransformSystems::Propagate),
            )
            .add_systems(PostUpdate, goal_ghost::sync_goal_occupancy)
            .add_systems(
                Startup,
                load_scene_blocks_on_startup.in_set(crate::game::schedule::GameStartupSet::Content),
            )
            .add_systems(
                Update,
                goal_ghost::sync_goal_play_visual_on_builder_mode
                    .in_set(GameSet::SimulationControls)
                    .after(crate::game::systems::simulation_controls::simulation_controls),
            )
            .add_systems(
                Update,
                (
                    animation::animate_transforms,
                    animation::spin_drills,
                    fx::animate_effects,
                    incremental::apply_pending_teleport_snaps,
                    portal_material::update_portal_flashes,
                    connected_texture::update_material_tiles,
                    world_texture::settle_world_textures,
                    animation::scroll_conveyor_belts,
                    animation::update_lifter_disk_glow,
                    crate::game::world::roller_animation::animate_rollers,
                )
                    .chain()
                    .in_set(GameSet::Animation),
            )
            .add_systems(
                Update,
                (
                    scene::sync_window_settings,
                    crate::game::cameras::sync_gameplay_view_image_size,
                    directional_shadows::sync_shadow_resolution
                        .run_if(resource_changed::<crate::shared::config::GameConfig>),
                    skybox::sync_skybox,
                    lighting::sync_puzzle_lighting,
                    crate::game::cameras::sync_gameplay_render_rate,
                )
                    .chain()
                    .in_set(GameSet::View),
            )
            .add_systems(
                PostUpdate,
                (
                    reflections::sync_reflections,
                    block_refraction::sync_transmission,
                    sync_ssao_settings,
                )
                    .chain()
                    .after(VisibilitySystems::VisibilityPropagate),
            );
    }
}

/// 启动时加载全局场景方块与材料/印花/滚刷资源包
pub(crate) fn load_scene_blocks_on_startup(
    mut scene_registry: ResMut<scene_blocks::SceneBlockRegistry>,
    mut material_registry: ResMut<material_blocks::MaterialBlockRegistry>,
    mut stamp_registry: ResMut<material_blocks::StampMaterialRegistry>,
    mut paint_registry: ResMut<material_blocks::PaintMaterialRegistry>,
) {
    #[cfg(target_arch = "wasm32")]
    {
        // wasm 无同步列目录 API（HTTP AssetReader），打包资源扫盘不可用；与修 Android 前同类问题
        oif_sim::blocks::ensure_fallback_scene_catalog();
        oif_sim::blocks::ensure_fallback_material_catalog();
        oif_sim::blocks::ensure_fallback_stamp_catalog();
        oif_sim::blocks::ensure_fallback_paint_catalog();
        let _ = (
            &mut scene_registry,
            &mut material_registry,
            &mut stamp_registry,
            &mut paint_registry,
        );
        bevy::log::info!(
            "scene/material packs: wasm has no sync packaged-asset scan; using fallback catalogs"
        );
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        match scene_blocks::load_global_scene_blocks(&mut scene_registry) {
            Ok(()) => bevy::log::info!(
                "loaded {} scene block packs",
                scene_registry.ordered_kinds().len()
            ),
            Err(err) => {
                bevy::log::error!("failed to load scene blocks: {err}; using fallback catalog");
                oif_sim::blocks::ensure_fallback_scene_catalog();
            }
        }
        match material_blocks::load_global_material_packs(material_blocks::MaterialPackRegistries {
            materials: &mut material_registry,
            stamps: &mut stamp_registry,
            paints: &mut paint_registry,
        }) {
            Ok(()) => bevy::log::info!(
                "loaded {} material / {} stamp / {} paint packs",
                material_registry.ordered().count(),
                stamp_registry.ordered().count(),
                paint_registry.ordered().count()
            ),
            Err(err) => {
                bevy::log::error!("failed to load material packs: {err}; using fallback catalogs");
                oif_sim::blocks::ensure_fallback_material_catalog();
                oif_sim::blocks::ensure_fallback_stamp_catalog();
                oif_sim::blocks::ensure_fallback_paint_catalog();
            }
        }
    }
}
