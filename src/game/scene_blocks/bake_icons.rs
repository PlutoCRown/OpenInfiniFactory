//! 开发工具：用与游戏相同的离屏相机把场景/材料/工厂方块 bake 成 icon.png

use std::path::{Path, PathBuf};

use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;

use super::{SceneBlockRegistry, load_global_scene_blocks};
use crate::game::blocks::{BlockData, BlockKind};
use crate::game::material_blocks::{
    MaterialBlockRegistry, MaterialPackRegistries, PaintMaterialRegistry, StampMaterialRegistry,
    load_global_material_packs,
};
use crate::game::world::animation::AnimationTiming;
use crate::game::world::grid::WorldBlocks;
use crate::game::world::render_assets::WorldRenderAssets;
use crate::game::world::rendering::icons::{bake, pack_icons};
use crate::game::world::rendering::spawn::{SpawnBlockOpts, SpawnMode, spawn_block_model};
use crate::game::world::rendering::{
    BlockIconRenderEntity, BlockIconRenderRoot, BlockRefraction, PortalMaterial,
    ShadowProxyMaterial, bakeable_block_icon_kinds, baked_block_icon_only_id,
    baked_block_icon_path, light_panel_icon_path, selection_icon_path,
};
use crate::shared::platform;

/// 预留加载和渲染管线预热时间。
const FRAMES_BEFORE_CAPTURE: u8 = 4;

/// bake 命令行配置
#[derive(Clone, Debug, Resource)]
pub struct BakeSceneIconsConfig {
    /// 输出边长（像素），默认 128
    pub size: u32,
    /// 输出文件名，默认 `icon.png`；仅场景/材料/印花用；工厂块路径由映射表决定
    pub output: String,
    /// 只 bake 指定 id；空则全部
    pub only: Option<String>,
    /// 场景方块根目录（兼容旧参数；加载仍走全局 assets）
    pub root: PathBuf,
    /// 是否 bake 场景方块
    pub bake_scene: bool,
    /// 是否 bake 材料方块
    pub bake_materials: bool,
    /// 是否 bake 印花材料
    pub bake_stamps: bool,
    /// 是否 bake 工厂/系统块与选区工具
    pub bake_factory: bool,
}

impl Default for BakeSceneIconsConfig {
    /// 默认只处理场景、材料和印花。
    fn default() -> Self {
        Self {
            size: 128,
            output: "icon.png".into(),
            only: None,
            root: PathBuf::from(platform::asset_path()).join("scene_blocks"),
            bake_scene: true,
            bake_materials: true,
            bake_stamps: true,
            bake_factory: false,
        }
    }
}

/// 解析 argv 并跑 bake（供 `bake_scene_icons` bin 调用）
pub fn run_from_args(args: &[String]) {
    let config = parse_args(args).unwrap_or_else(|err| {
        eprintln!("{err}");
        print_usage();
        std::process::exit(2);
    });
    run(config);
}

/// 显示图标工具支持的参数。
fn print_usage() {
    eprintln!(
        "Usage: bake_scene_icons [--size N] [--output NAME] [--only ID]\n\
         \n\
         [--scene-only] [--materials-only] [--stamps-only] [--factory-only]\n\
         [--factory]  在默认场景/材料/印花之外也 bake 工厂块\n\
         Defaults: --size 128 --output icon.png（默认 bake 场景、材料与印花）\n\
         Example: bake_scene_icons --only iron\n\
         Example: bake_scene_icons --factory-only\n\
         Example: bake_scene_icons --factory-only --only conveyor\n\
         Example (LOD): bake_scene_icons --size 64 --output icon_64.png"
    );
}

/// 长选项支持空格与等号两种取值方式，后面的筛选条件覆盖前面的。
fn parse_args(args: &[String]) -> Result<BakeSceneIconsConfig, String> {
    let mut config = BakeSceneIconsConfig::default();
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        let (key, inline) = arg
            .split_once('=')
            .map_or((arg, None), |(k, v)| (k, Some(v)));
        let mut value = || {
            inline
                .or_else(|| args.next())
                .ok_or_else(|| format!("missing value for {key}"))
        };
        match key {
            "-h" | "--help" if inline.is_none() => {
                print_usage();
                std::process::exit(0);
            }
            "--size" | "-s" => {
                let v = value()?;
                config.size = v.parse().map_err(|_| format!("invalid --size `{v}`"))?;
                if config.size == 0 && inline.is_none() {
                    return Err("--size must be > 0".into());
                }
            }
            "--output" | "-o" => config.output = value()?.into(),
            "--only" => config.only = Some(value()?.into()),
            "--root" => config.root = value()?.into(),
            "--factory" if inline.is_none() => config.bake_factory = true,
            "--scene-only" | "--materials-only" | "--stamps-only" | "--factory-only"
                if inline.is_none() =>
            {
                config.bake_scene = key == "--scene-only";
                config.bake_materials = key == "--materials-only";
                config.bake_stamps = key == "--stamps-only";
                config.bake_factory = key == "--factory-only";
            }
            _ => return Err(format!("unknown argument `{arg}`")),
        }
    }
    Ok(config)
}

/// 启动无头 Bevy，把场景/材料/印花/工厂方块渲成 PNG 后退出
pub fn run(config: BakeSceneIconsConfig) {
    let size = config.size;
    App::new()
        .insert_resource(config)
        // 所有模型共用固定帧间隔，动画按正常速度推进到同一拍摄时刻。
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ))
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "bake_scene_icons".into(),
                        resolution: (size, size).into(),
                        visible: false,
                        ..default()
                    }),
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: platform::asset_path().into(),
                    ..default()
                }),
        )
        .add_plugins((
            MaterialPlugin::<PortalMaterial>::default(),
            MaterialPlugin::<BlockRefraction>::default(),
            MaterialPlugin::<ShadowProxyMaterial>::default(),
        ))
        .add_systems(Startup, setup_bake)
        .add_systems(
            PostUpdate,
            bake::fit_cameras.after(TransformSystems::Propagate),
        )
        .add_systems(Update, tick_bake_capture)
        .run();
}

/// 跟踪预热帧数和仍在写盘的图标。
#[derive(Resource)]
struct BakeRuntime {
    frames_remaining: u8,
    targets: Vec<(Handle<Image>, PathBuf)>,
    remaining_saves: usize,
}

/// 道具没有对应的方块类型，仍然与普通方块共用拍摄和截图流程。
enum Subject {
    Block(BlockKind),
    Tool(&'static str),
}

/// 按筛选条件和文件名规则生成完整烘焙清单。
fn bake_targets(
    config: &BakeSceneIconsConfig,
    scenes: &SceneBlockRegistry,
    materials: &MaterialBlockRegistry,
    stamps: &StampMaterialRegistry,
) -> Vec<(Subject, PathBuf)> {
    let mut targets = Vec::new();
    let accepts = |id: &str| config.only.as_deref().is_none_or(|only| only == id);
    for pack in pack_icons(scenes, materials, stamps) {
        let enabled = match pack.kind {
            BlockKind::Scene(_) => config.bake_scene,
            BlockKind::Material(_) => config.bake_materials,
            BlockKind::Stamp(_) => config.bake_stamps,
            _ => false,
        };
        if enabled && accepts(pack.id) {
            let dir = pack.source.and_then(Path::parent).unwrap_or(Path::new("."));
            targets.push((Subject::Block(pack.kind), dir.join(&config.output)));
        }
    }
    if config.bake_factory {
        for kind in bakeable_block_icon_kinds() {
            let Some(mut path) = baked_block_icon_path(kind)
                .filter(|_| baked_block_icon_only_id(kind).is_some_and(accepts))
            else {
                continue;
            };
            if config.output != "icon.png" {
                let name = Path::new(&config.output);
                path = if name.is_absolute() || config.output.contains(['/', '\\']) {
                    PathBuf::from(platform::asset_path()).join(name)
                } else {
                    path.with_file_name(name)
                };
            }
            targets.push((Subject::Block(kind), path));
        }
        for (id, path) in [
            ("selection", selection_icon_path()),
            ("light_panel", light_panel_icon_path()),
        ] {
            if accepts(id) {
                targets.push((Subject::Tool(id), path));
            }
        }
    }
    targets
}

/// 组装普通方块及特殊道具，共用离屏相机和截图队列。
fn setup_bake(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shadow_proxy_materials: ResMut<Assets<ShadowProxyMaterial>>,
    mut portal_materials: ResMut<Assets<PortalMaterial>>,
    mut refractions: ResMut<Assets<BlockRefraction>>,
    config: Res<BakeSceneIconsConfig>,
) {
    let mut scenes = SceneBlockRegistry::default();
    if (config.bake_scene || config.bake_factory)
        && let Err(err) = load_global_scene_blocks(&mut scenes)
    {
        eprintln!("failed to load scene blocks: {err}");
        std::process::exit(1);
    }
    let mut blocks = MaterialBlockRegistry::default();
    let mut stamps = StampMaterialRegistry::default();
    let mut paints = PaintMaterialRegistry::default();
    if (config.bake_materials || config.bake_stamps || config.bake_factory)
        && let Err(err) = load_global_material_packs(MaterialPackRegistries {
            materials: &mut blocks,
            stamps: &mut stamps,
            paints: &mut paints,
        })
    {
        eprintln!("failed to load material packs: {err}");
        std::process::exit(1);
    }

    let mut assets = WorldRenderAssets::new(
        &mut meshes,
        &mut materials,
        &mut shadow_proxy_materials,
        &mut images,
        &scenes,
        &blocks,
        &stamps,
        &paints,
    );
    assets.install_portal_material(&mut portal_materials);
    assets.set_goal_play_visual(false);
    assets.block_refraction = Some(refractions.add(BlockRefraction {}));
    let layer = bake::lighting(&mut commands);
    let world = WorldBlocks::default();
    let mut targets = Vec::new();
    let size = config.size;
    for (subject, path) in bake_targets(&config, &scenes, &blocks, &stamps) {
        // 每个图标沿 X 轴错开，避免进入相邻相机的视野。
        let pos = Vec3::new(targets.len() as f32 * 4., -100., 0.);
        let root = match subject {
            Subject::Block(kind) => {
                let data = BlockData::new(kind, crate::game::world::direction::Facing::South);
                let opts = SpawnBlockOpts {
                    material: assets.block_material(kind),
                    animation: None,
                    pusher_animation: None,
                    timing: AnimationTiming::edit(),
                    mode: SpawnMode::Icon {
                        origin_offset: pos - Vec3::splat(0.5),
                        layer: &layer,
                    },
                };
                spawn_block_model(
                    &mut commands,
                    &mut meshes,
                    &assets,
                    &world,
                    IVec3::ZERO,
                    data,
                    opts,
                )
            }
            Subject::Tool(id) => {
                let glb = path.with_file_name("model.glb");
                let (mesh, material, offset) =
                    match tool_model(id, &glb, &assets, &mut meshes, &mut materials, &mut images) {
                        Ok(model) => model,
                        Err(err) => {
                            eprintln!("{id} icon glb: {err}");
                            continue;
                        }
                    };
                commands
                    .spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(material),
                        Transform::from_translation(pos - offset),
                        layer.clone(),
                        BlockIconRenderEntity,
                        BlockIconRenderRoot,
                    ))
                    .id()
            }
        };
        let image = bake::camera(&mut commands, &mut images, &layer, size, pos, root);
        targets.push((image, path));
    }

    if targets.is_empty() {
        eprintln!(
            "no blocks to bake (check --only / --scene-only / --materials-only / --stamps-only / --factory-only)"
        );
        std::process::exit(1);
    }

    println!("baking {} icon(s) at {size}x{size}", targets.len());

    commands.insert_resource(BakeRuntime {
        frames_remaining: FRAMES_BEFORE_CAPTURE,
        remaining_saves: targets.len(),
        targets,
    });
}

/// 工具直接使用选区原模型或游戏中通电灯板的网格和材质。
fn tool_model(
    id: &str,
    path: &Path,
    assets: &WorldRenderAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> Result<(Handle<Mesh>, Handle<StandardMaterial>, Vec3), String> {
    if id == "selection" {
        let model = super::load_scene_glb(path, meshes, materials, images)?;
        return Ok((model.mesh, model.material, Vec3::splat(0.5)));
    }
    Ok((
        assets.light_panel_mesh(),
        assets.light_panel_lit_material.clone(),
        Vec3::Y * 0.45,
    ))
}

/// 预热结束后只提交一次截图任务。
fn tick_bake_capture(mut commands: Commands, mut runtime: ResMut<BakeRuntime>) {
    if runtime.frames_remaining > 0 {
        runtime.frames_remaining -= 1;
        return;
    }
    for (handle, path) in runtime.targets.drain(..) {
        commands.spawn(Screenshot::image(handle)).observe(
            move |captured: On<ScreenshotCaptured>,
                  mut runtime: ResMut<BakeRuntime>,
                  mut exit: MessageWriter<AppExit>| {
                save_icon_rgba(&path, &captured.image);
                runtime.remaining_saves -= 1;
                if runtime.remaining_saves == 0 {
                    exit.write(AppExit::Success);
                }
            },
        );
    }
}

/// 离屏相机固定输出 RGBA8，直接写入去掉行填充的截图，保留透明通道。
fn save_icon_rgba(path: &Path, image: &Image) {
    let Some(pixels) = image.data.as_deref() else {
        eprintln!("empty screenshot for {}", path.display());
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match image::save_buffer(
        path,
        pixels,
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    ) {
        Ok(()) => println!("wrote {}", path.display()),
        Err(err) => eprintln!("failed to write {}: {err}", path.display()),
    }
}
