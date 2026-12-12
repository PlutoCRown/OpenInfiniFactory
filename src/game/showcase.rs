//! 启动界面的独立工厂橱窗：真实模拟、等轴渲染，并与玩家会话隔离。

use std::collections::HashSet;

use bevy::camera::ScalingMode;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy::ui::widget::NodeImageMode;
use bevy::window::PrimaryWindow;
#[cfg(not(target_arch = "wasm32"))]
use bevy::{camera::RenderTarget, ecs::system::SystemParam};
use serde::{Deserialize, Serialize};

use crate::game::cameras::{MENU_CLEAR, new_gameplay_view_image, resize_view, world_camera};
use crate::game::schedule::GameSet;
use crate::game::session::{LoadWorld, SessionBusy};
use crate::game::simulation::markers::refresh_static_generated_markers;
use crate::game::state::GameMode;
use crate::game::ui::components::default_font_size;
use crate::game::ui::core::StartMenuPage;
use crate::game::ui::core::host::UiRootEntity;
use crate::game::ui::{LocalizedText, UiNavigation};
use crate::game::world::animation::AnimationTiming;
use crate::game::world::rendering::{
    BlockEntity, BlockEntityIndex, PortalFlashQueue, SceneChunkMeshes, SceneEffect, SceneRenderMut,
    WorldRenderAssetDeps, WorldRenderAssets, clear_scene_chunks,
    rebuild_world_with_runtime_animations,
};
use crate::shared::config::GameConfig;
use crate::shared::save::{PuzzleLighting, world_from_free_blocks};
use crate::shared::save_format::decode_blocks;
use crate::sim_bridge::SimSession;
use crate::sim_bridge::present::{present_turn, take_due_turn};

/// 橱窗场景切换的淡入淡出时长。
const SHOWCASE_FADE_SECONDS: f32 = 0.35;
/// 按画面比例限制离屏目标分辨率，避免高分屏菜单浪费 GPU。
const MAX_VIEW_SIZE: Vec2 = Vec2::new(1920.0, 1080.0);
/// 启动菜单工厂橱窗插件。
pub struct StartMenuShowcasePlugin;

/// 橱窗淡入、播放和淡出阶段。
#[derive(Clone, Copy, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ShowcasePhase {
    FadeIn,
    Running,
    Completed,
    FadeOut,
}

/// 单条橱窗的资源和本地化键，运行时只需维护当前序号。
struct ShowcaseScene {
    id: &'static str,
    captions: [&'static str; 2],
    meta: &'static str,
    blocks: &'static [u8],
}

/// 由目录名同时生成内嵌资源路径和翻译键。
macro_rules! showcases {
    ($($id:literal),+ $(,)?) => {
        [$(ShowcaseScene {
            id: $id,
            captions: [concat!("showcase.", $id, ".title"), concat!("showcase.", $id, ".subtitle")],
            meta: include_str!(concat!("../../assets/showcases/", $id, "/meta.json")),
            blocks: include_bytes!(concat!("../../assets/showcases/", $id, "/blocks.bin")),
        }),+]
    };
}

/// 按展示顺序排列的内置工厂。
const SCENES: &[ShowcaseScene] =
    &showcases!("transport", "conversion", "welding", "pusher", "lifter");

/// meta.json 中控制单条橱窗播放节奏和等轴构图的配置。
#[derive(Deserialize)]
struct ShowcasePlayback {
    turn_seconds: f32,
    max_turns: u64,
    completion_hold_seconds: f32,
    camera_position: [f32; 3],
    camera_target: [f32; 3],
    viewport_height: f32,
}

/// 从标准 Free 存档 meta.json 中提取橱窗专用配置。
#[derive(Deserialize)]
struct ShowcaseMetaFile {
    showcase: ShowcasePlayback,
}

/// 与玩家资源分离的橱窗模拟、渲染索引和循环状态。
#[derive(Resource)]
pub(crate) struct StartMenuShowcase {
    session: SimSession,
    scene: usize,
    playback: ShowcasePlayback,
    block_index: BlockEntityIndex,
    scene_chunks: SceneChunkMeshes,
    pub(crate) view: Handle<Image>,
    previous_powered_wires: HashSet<IVec3>,
    phase_elapsed: f32,
    phase: ShowcasePhase,
}

/// 橱窗专用 3D 相机。
#[derive(Component)]
struct StartMenuShowcaseCamera;

/// 镜头、灯光和背景根随菜单退出销毁，背景的文字与图片随父节点清理。
#[derive(Component)]
#[require(DespawnOnExit<GameMode> = DespawnOnExit(GameMode::StartMenu))]
struct ShowcaseRoot;

/// 菜单 UI 中承载橱窗画面和说明的背景根。
#[derive(Component)]
struct StartMenuShowcaseBackdrop;

/// 需要随循环阶段淡入淡出的橱窗图片节点。
#[derive(Component)]
struct StartMenuShowcaseImage;

/// 记录此行在场景标题、副标题列表中的位置。
#[derive(Component)]
struct ShowcaseCaption(usize);

impl ShowcasePlayback {
    /// 根据同一份构图参数定位初始相机和切换后的相机。
    fn camera(&self) -> (Transform, Projection) {
        (
            Transform::from_translation(self.camera_position.into())
                .looking_at(Vec3::from_array(self.camera_target), Vec3::Y),
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: self.viewport_height,
                },
                ..OrthographicProjection::default_3d()
            }),
        )
    }
}

impl StartMenuShowcase {
    /// 让验收预览按橱窗自身的占格和实体索引更新。
    pub(crate) fn goal_scene(&self) -> (&crate::game::world::grid::WorldBlocks, &BlockEntityIndex) {
        (&self.session.world, &self.block_index)
    }

    /// 橱窗材料按独立会话的结构表判断纹理连接。
    pub(crate) fn material_structures(
        &self,
    ) -> &oif_sim::simulation::structure_state::StructureState {
        &self.session.structure_state
    }

    /// 初次进入和轮播换景都从新会话建立运行时外观，独立维护渲染索引。
    fn load(
        scene: usize,
        view: Handle<Image>,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &WorldRenderAssets,
    ) -> Self {
        let (session, playback) = showcase_session(&SCENES[scene]);
        let mut state = Self {
            session,
            scene,
            playback,
            view,
            block_index: default(),
            scene_chunks: default(),
            previous_powered_wires: default(),
            phase_elapsed: 0.0,
            phase: ShowcasePhase::FadeIn,
        };
        rebuild_world_with_runtime_animations(
            commands,
            meshes,
            &state.session.world,
            assets,
            &default(),
            &default(),
            AnimationTiming::simulation(state.playback.turn_seconds),
            &state.previous_powered_wires,
            &mut state.block_index,
            &mut state.scene_chunks,
        );
        state
    }

    /// 换景和退出都会丢弃整份索引，批量移除方块并回收分块网格。
    fn clear_world(&mut self, commands: &mut Commands, meshes: &mut Assets<Mesh>) {
        commands.despawn_all::<With<BlockEntity>>();
        clear_scene_chunks(commands, meshes, &mut self.scene_chunks);
    }

    /// 每帧只处理当前阶段，返回是否切换了场景，供相机和文案同步。
    fn advance(
        &mut self,
        delta: f32,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &WorldRenderAssets,
        portals: &mut PortalFlashQueue,
    ) -> bool {
        use ShowcasePhase::*;
        if self.phase != Running {
            self.phase_elapsed += delta;
        }
        self.phase = match self.phase {
            FadeIn if self.phase_elapsed >= SHOWCASE_FADE_SECONDS => Running,
            Completed if self.phase_elapsed >= self.playback.completion_hold_seconds => FadeOut,
            Running => {
                let seconds = self.playback.turn_seconds;
                let Some(before) = take_due_turn(
                    &mut self.session.control,
                    &self.session.world,
                    delta,
                    seconds,
                ) else {
                    return false;
                };
                let output = self.session.simulate_next_turn_with_logging(false);
                let mut scene = SceneRenderMut {
                    commands,
                    meshes,
                    render_assets: assets,
                    block_index: &mut self.block_index,
                    scene_chunks: &mut self.scene_chunks,
                };
                present_turn(
                    &before,
                    &self.session.world,
                    &output,
                    &mut self.previous_powered_wires,
                    seconds,
                    &mut scene,
                    portals,
                );
                if !output.acceptance_sparks.is_empty() {
                    Completed
                } else if self.session.control.turn >= self.playback.max_turns {
                    FadeOut
                } else {
                    return false;
                }
            }
            FadeOut if self.phase_elapsed >= SHOWCASE_FADE_SECONDS => {
                self.clear_world(commands, meshes);
                let next = (self.scene + 1) % SCENES.len();
                *self = Self::load(next, self.view.clone(), commands, meshes, assets);
                return true;
            }
            _ => return false,
        };
        self.phase_elapsed = 0.0;
        false
    }

    /// 按当前阶段计算画面不透明度，验收停留期间保持完整画面。
    fn opacity(&self) -> f32 {
        let fade = (self.phase_elapsed / SHOWCASE_FADE_SECONDS).clamp(0.0, 1.0);
        match self.phase {
            ShowcasePhase::FadeIn => fade,
            ShowcasePhase::FadeOut => 1.0 - fade,
            _ => 1.0,
        }
    }
}

/// 供嵌入式调试器读取的橱窗模拟、相机、纹理和 UI 快照。
#[cfg(not(target_arch = "wasm32"))]
#[derive(SystemParam)]
pub(crate) struct StartMenuShowcaseDebugSnapshot<'w, 's> {
    pub(crate) showcase: Option<Res<'w, StartMenuShowcase>>,
    render_assets: Option<Res<'w, WorldRenderAssets>>,
    images: Res<'w, Assets<Image>>,
    cameras: Query<
        'w,
        's,
        (
            Entity,
            &'static Camera,
            &'static RenderTarget,
            &'static Projection,
            &'static Transform,
        ),
        (
            With<StartMenuShowcaseCamera>,
            Without<crate::game::player::controller::FlyCamera>,
        ),
    >,
    backdrops: Query<'w, 's, &'static Visibility, With<StartMenuShowcaseBackdrop>>,
    image_nodes:
        Query<'w, 's, (&'static ImageNode, &'static ComputedNode), With<StartMenuShowcaseImage>>,
    // 菜单和游玩场景互斥，沿用原计数范围：三个固定根、动态方块和仍存活的特效。
    showcase_entities:
        Query<'w, 's, Entity, Or<(With<ShowcaseRoot>, With<BlockEntity>, With<SceneEffect>)>>,
    block_entities: Query<'w, 's, Entity, With<BlockEntity>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl StartMenuShowcaseDebugSnapshot<'_, '_> {
    /// 生成 `/status.showcase` 诊断对象，资源未建立时返回 unavailable。
    pub(crate) fn capture(&self) -> serde_json::Value {
        let Some(showcase) = self.showcase.as_ref() else {
            return serde_json::json!({
                "available": false,
                "render_assets_ready": self.render_assets.is_some(),
                "camera_count": self.cameras.iter().len(),
                "backdrop_count": self.backdrops.iter().len(),
            });
        };

        let world = &showcase.session.world;
        let camera = self.cameras.single().ok().map(
            |(entity, camera, render_target, projection, transform)| {
                let (kind, ortho) = match projection {
                    Projection::Orthographic(p) => ("orthographic", Some(p)),
                    Projection::Perspective(_) => ("perspective", None),
                    Projection::Custom(_) => ("custom", None),
                };
                serde_json::json!({
                    "entity": entity.to_bits(),
                    "active": camera.is_active,
                    "order": camera.order,
                    "target_is_image": matches!(render_target, RenderTarget::Image(_)),
                    "projection": kind,
                    "orthographic_scale": ortho.map(|p| p.scale),
                    "orthographic_scaling_mode": ortho.map(|p| format!("{:?}", p.scaling_mode)),
                    "orthographic_view_width": ortho.map(|p| p.area.width()),
                    "orthographic_view_height": ortho.map(|p| p.area.height()),
                    "position": {
                        "x": transform.translation.x,
                        "y": transform.translation.y,
                        "z": transform.translation.z,
                    },
                })
            },
        );
        let backdrop_visibility = self
            .backdrops
            .single()
            .ok()
            .map(|visibility| format!("{visibility:?}"));
        let image_node = self.image_nodes.single().ok().map(|(node, computed)| {
            serde_json::json!({
                "texture_matches": node.image.id() == showcase.view.id(),
                "alpha": node.color.alpha(),
                "computed_width": computed.size().x,
                "computed_height": computed.size().y,
            })
        });
        let texture = self.images.get(&showcase.view).map(|image| {
            serde_json::json!({
                "width": image.width(),
                "height": image.height(),
            })
        });

        serde_json::json!({
            "available": true,
            "scene": SCENES[showcase.scene].id,
            "phase": showcase.phase,
            "turn": showcase.session.control.turn,
            "turn_elapsed": showcase.session.control.accumulator,
            "turn_seconds": showcase.playback.turn_seconds,
            "max_turns": showcase.playback.max_turns,
            "completion_hold_seconds": showcase.playback.completion_hold_seconds,
            "phase_elapsed": showcase.phase_elapsed,
            "simulation_running": showcase.session.control.running,
            "world": {
                "blocks": world.blocks().len(),
                "system_blocks": world.system_blocks().len(),
                "materials": world.block_counts().2,
            },
            "render_assets_ready": self.render_assets.is_some(),
            "camera_count": self.cameras.iter().len(),
            "camera": camera,
            "texture": texture,
            "backdrop_count": self.backdrops.iter().len(),
            "backdrop_visibility": backdrop_visibility,
            "image_node": image_node,
            "tagged_entities": self.showcase_entities.iter().len(),
            "rendered_block_entities": self.block_entities.iter().len(),
        })
    }
}

impl Plugin for StartMenuShowcasePlugin {
    /// 主菜单打开时更新橱窗，离开时统一清理。
    fn build(&self, app: &mut App) {
        app.add_systems(OnExit(GameMode::StartMenu), teardown_start_menu_showcase)
            .add_systems(
                Update,
                (
                    // 启动读档先于菜单发消息，Session 阶段才拉起遮罩。解码失败后下帧可重建。
                    setup_start_menu_showcase
                        .run_if(not(resource_exists::<StartMenuShowcase>))
                        .run_if(not(on_message::<LoadWorld>))
                        .run_if(|busy: Res<SessionBusy>| !busy.is_busy()),
                    update_start_menu_showcase.run_if(resource_exists::<StartMenuShowcase>),
                )
                    .chain()
                    .in_set(GameSet::Menus)
                    .run_if(in_state(GameMode::StartMenu)),
            );
    }
}

/// 按窗口物理比例计算有上限的橱窗离屏尺寸。
fn showcase_view_size(size: UVec2, render_scale: f32) -> (u32, u32) {
    let scale = (MAX_VIEW_SIZE / size.max(UVec2::ONE).as_vec2())
        .min_element()
        .min(1.0);
    crate::game::cameras::scaled_view_size(size, scale * render_scale)
}

/// 从运行时资源目录读取标准 Free 存档，打包资源不可读时回退嵌入内容。
fn showcase_session(scene: &ShowcaseScene) -> (SimSession, ShowcasePlayback) {
    let (meta_json, blocks_bytes) = (scene.meta, scene.blocks);
    #[cfg(not(target_arch = "wasm32"))]
    let runtime_files = {
        let path = std::path::PathBuf::from(crate::shared::platform::asset_path())
            .join("showcases")
            .join(scene.id);
        crate::shared::asset_io::read_to_string(&path.join("meta.json"))
            .ok()
            .zip(crate::shared::asset_io::read_bytes(&path.join("blocks.bin")).ok())
    };
    #[cfg(not(target_arch = "wasm32"))]
    let (meta_json, blocks_bytes) = runtime_files
        .as_ref()
        .map_or((meta_json, blocks_bytes), |(meta, blocks)| {
            (meta.as_str(), blocks.as_slice())
        });
    let meta = serde_json::from_str::<ShowcaseMetaFile>(meta_json)
        .unwrap_or_else(|error| panic!("invalid showcase {} meta.json: {error}", scene.id));
    let blocks = decode_blocks(blocks_bytes)
        .unwrap_or_else(|error| panic!("invalid showcase {} blocks.bin: {error}", scene.id));
    let mut session = SimSession::new();
    session.world = world_from_free_blocks(blocks);
    refresh_static_generated_markers(&mut session.world);
    session.request_continuous_run();
    (session, meta.showcase)
}

/// 进入启动菜单时创建专用渲染资源、等轴相机、真实世界和 UI 背景。
fn setup_start_menu_showcase(
    mut commands: Commands,
    mut assets: WorldRenderAssetDeps,
    config: Res<GameConfig>,
    ui_root: Res<UiRootEntity>,
    window: Query<&Window, With<PrimaryWindow>>,
) {
    let size = window.single().map_or(UVec2::new(1280, 720), |window| {
        window.resolution.physical_size()
    });
    let (width, height) = showcase_view_size(size, config.render_scale);
    let view = assets.images.add(new_gameplay_view_image(width, height));
    let mut render_assets = assets.create();
    render_assets.set_goal_play_visual(true);
    let scene = &SCENES[0];
    let showcase = StartMenuShowcase::load(
        0,
        view.clone(),
        &mut commands,
        &mut assets.meshes,
        &render_assets,
    );
    let (transform, projection) = showcase.playback.camera();
    let studio_lighting = PuzzleLighting {
        illuminance: 14_000.0,
        ..default()
    };

    commands.spawn((
        world_camera(
            &mut assets.images,
            view.clone(),
            &studio_lighting,
            MENU_CLEAR,
        ),
        transform,
        projection,
        StartMenuShowcaseCamera,
        ShowcaseRoot,
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: crate::game::world::rendering::direct_illuminance(&studio_lighting),
            color: Color::srgb(1.0, 0.94, 0.84),
            shadow_maps_enabled: config.shadows_enabled,
            ..default()
        },
        Transform::from_xyz(6.0, 10.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            minimum_distance: 0.15,
            maximum_distance: 18.0,
            first_cascade_far_bound: 7.0,
            overlap_proportion: 0.16,
        }
        .build(),
        ShowcaseRoot,
    ));
    commands.insert_resource(render_assets);

    let overlay = |width| Node {
        width: Val::Percent(width),
        height: Val::Percent(100.0),
        position_type: PositionType::Absolute,
        ..default()
    };
    commands
        .spawn((
            ChildOf(ui_root.0),
            overlay(100.0),
            BackgroundColor(MENU_CLEAR),
            GlobalZIndex(-100),
            Pickable::IGNORE,
            StartMenuShowcaseBackdrop,
            ShowcaseRoot,
        ))
        .with_children(|backdrop| {
            backdrop.spawn((
                overlay(100.0),
                ImageNode {
                    image: view.clone(),
                    color: Color::WHITE.with_alpha(0.0),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                Pickable::IGNORE,
                StartMenuShowcaseImage,
            ));
            backdrop.spawn((
                Node {
                    left: Val::Px(0.0),
                    ..overlay(52.0)
                },
                BackgroundColor(Color::srgba(0.08, 0.075, 0.08, 0.48)),
                Pickable::IGNORE,
            ));
            backdrop
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(28.0),
                        bottom: Val::Px(24.0),
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexEnd,
                        row_gap: Val::Px(4.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.075, 0.08, 0.68)),
                    Pickable::IGNORE,
                ))
                .with_children(|caption| {
                    let styles = [
                        (17.0, FontWeight::SEMIBOLD, Color::srgb(1.0, 0.90, 0.75)),
                        (11.0, FontWeight::default(), Color::srgb(0.88, 0.84, 0.78)),
                    ];
                    for (index, (size, weight, color)) in styles.into_iter().enumerate() {
                        caption.spawn((
                            Text::default(),
                            TextFont::from_font_size(default_font_size(size))
                                .with_font_weight(weight),
                            TextColor(color),
                            LocalizedText {
                                key: scene.captions[index],
                            },
                            ShowcaseCaption(index),
                            Pickable::IGNORE,
                        ));
                    }
                });
        });

    commands.insert_resource(showcase);
}

/// 在同一次可见性判定下同步相机、背景和模拟，遮挡期间只跟随窗口调整分辨率。
fn update_start_menu_showcase(
    time: Res<Time>,
    window: Query<Ref<Window>, With<PrimaryWindow>>,
    config: Res<GameConfig>,
    navigation: Res<UiNavigation>,
    busy: Res<SessionBusy>,
    mut showcase: ResMut<StartMenuShowcase>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<WorldRenderAssets>,
    mut portals: ResMut<PortalFlashQueue>,
    mut cameras: Query<
        (&mut Camera, &mut Transform, &mut Projection),
        With<StartMenuShowcaseCamera>,
    >,
    mut backdrops: Query<&mut Visibility, With<StartMenuShowcaseBackdrop>>,
    mut image_nodes: Query<&mut ImageNode, With<StartMenuShowcaseImage>>,
    captions: Query<(Entity, &ShowcaseCaption)>,
) {
    if let Ok(window) = window.single()
        && (window.is_changed() || config.is_changed())
    {
        let size = showcase_view_size(window.resolution.physical_size(), config.render_scale);
        resize_view(&mut images, &showcase.view, size);
    }
    let visible = navigation.start_menu() == StartMenuPage::Main
        && navigation.active_play()
        && !busy.is_busy();
    let changed = visible
        && showcase.advance(
            time.delta_secs(),
            &mut commands,
            &mut meshes,
            &assets,
            &mut portals,
        );
    for mut backdrop in &mut backdrops {
        backdrop.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (mut camera, mut transform, mut projection) in &mut cameras {
        if camera.is_active != visible {
            camera.is_active = visible;
        }
        if changed {
            (*transform, *projection) = showcase.playback.camera();
        }
    }
    if changed {
        let keys = SCENES[showcase.scene].captions;
        for (entity, caption) in &captions {
            commands.entity(entity).insert(LocalizedText {
                key: keys[caption.0],
            });
        }
    }
    if visible {
        let color = Color::WHITE.with_alpha(showcase.opacity());
        for mut image in &mut image_nodes {
            if image.color != color {
                image.color = color;
            }
        }
    }
}

/// 主菜单退出先于游玩世界创建，只在这里清理尚未自然消失的动态特效。
fn teardown_start_menu_showcase(
    mut commands: Commands,
    showcase: Option<ResMut<StartMenuShowcase>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    if let Some(mut showcase) = showcase {
        showcase.clear_world(&mut commands, &mut meshes);
        commands.despawn_all::<With<SceneEffect>>();
        images.remove(showcase.view.id());
        commands.remove_resource::<StartMenuShowcase>();
    }
    commands.remove_resource::<WorldRenderAssets>();
}
