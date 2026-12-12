//! 方块 UI 图标：全部读预烘焙 PNG（场景/材料/印花/工厂/系统块）

use bevy::prelude::*;
use std::path::Path;

use super::block_icons::{
    bakeable_block_icon_kinds, baked_block_icon_path, light_panel_icon_path, selection_icon_path,
};
use super::components::BlockIconAssets;
use super::depth_bias;
use crate::game::blocks::BlockKind;
use crate::game::material_blocks::{
    MaterialBlockRegistry, PaintMaterialRegistry, StampMaterialRegistry,
};
use crate::game::scene_blocks::{SceneBlockRegistry, load_icon_png};
use crate::game::world::render_assets::WorldRenderAssets;

/// 同一资源记录既用于游戏读取图标，也用于烘焙工具定位输出目录。
pub(crate) struct PackIcon<'a> {
    pub kind: BlockKind,
    pub id: &'a str,
    pub icon: Option<&'a Path>,
    pub source: Option<&'a Path>,
}

/// 统一按场景、材料、印花的注册顺序枚举图标。
pub(crate) fn pack_icons<'a>(
    scenes: &'a SceneBlockRegistry,
    materials: &'a MaterialBlockRegistry,
    stamps: &'a StampMaterialRegistry,
) -> impl Iterator<Item = PackIcon<'a>> {
    /// 以资源的模型或底纹为准，缺失时回退到原图标位置。
    macro_rules! icons {
        ($registry:ident, $kind:ident) => {
            $registry.ordered().map(|p| PackIcon {
                kind: BlockKind::$kind(p.id),
                id: &p.string_id,
                icon: p.icon_path.as_deref(),
                source: p
                    .model_path
                    .as_deref()
                    .or(p.texture_path.as_deref())
                    .or(p.icon_path.as_deref()),
            })
        };
    }
    icons!(scenes, Scene)
        .chain(icons!(materials, Material))
        .chain(icons!(stamps, Stamp))
}

/// 为 UI 准备方块图标：一律加载预烘焙 PNG，并生成告示正面展示材质
pub fn setup_block_icons(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut render_assets: ResMut<WorldRenderAssets>,
    scene_registry: Res<SceneBlockRegistry>,
    material_registry: Res<MaterialBlockRegistry>,
    stamp_registry: Res<StampMaterialRegistry>,
    paint_registry: Res<PaintMaterialRegistry>,
) {
    let mut icon_assets = BlockIconAssets::default();

    let mut load = |path: &Path| {
        let image = load_icon_png(path, &mut images);
        if image.is_none() {
            warn!(
                "failed to load icon {} (run bake_scene_icons --factory if missing)",
                path.display()
            );
        }
        image
    };
    for entry in pack_icons(&scene_registry, &material_registry, &stamp_registry) {
        let Some(path) = entry.icon else {
            warn!(
                "{} missing icon.png for {:?} (run bake_scene_icons)",
                entry.id, entry.source
            );
            continue;
        };
        if let Some(handle) = load(path) {
            icon_assets.icons.insert(entry.kind, handle);
        }
    }
    for paint in paint_registry.ordered() {
        if let Some(handle) = load(&paint.texture_path) {
            icon_assets.paints.insert(paint.id, handle);
        }
    }
    for kind in bakeable_block_icon_kinds() {
        if let Some(image) = baked_block_icon_path(kind).as_deref().and_then(&mut load) {
            icon_assets.icons.insert(kind, image);
        }
    }
    icon_assets.selection = load(&selection_icon_path());
    icon_assets.light_panel = load(&light_panel_icon_path());

    {
        use crate::game::blocks::{fallback_material_id, fallback_scene_id};
        let icon = images.add(crate::game::world::procedural_textures::missing_texture_image());
        icon_assets
            .icons
            .insert(BlockKind::Material(fallback_material_id()), icon.clone());
        icon_assets
            .icons
            .insert(BlockKind::Scene(fallback_scene_id()), icon);
    }

    // 告示正面 icon：材料/印花，depth_bias = PAINT
    for (kind, image) in &icon_assets.icons {
        if !matches!(kind, BlockKind::Material(_) | BlockKind::Stamp(_)) {
            continue;
        }
        let material = materials.add(StandardMaterial {
            base_color_texture: Some(image.clone()),
            depth_bias: depth_bias::PAINT,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        });
        render_assets.insert_sign_display_material(*kind, material);
    }

    commands.insert_resource(icon_assets);
}

/// 为原生烘焙工具统一设置工作层、灯光、正交相机和透明渲染目标。
#[cfg(all(feature = "native-tools", not(target_arch = "wasm32")))]
pub(crate) mod bake {
    use super::super::{BlockIconRenderEntity, BlockIconRenderRoot, ShadowProxyMaterial};
    use bevy::{
        camera::{RenderTarget, ScalingMode, visibility::RenderLayers},
        prelude::*,
        render::render_resource::TextureFormat,
    };

    /// 每台相机只测量自己的模型及子零件。
    #[derive(Component)]
    pub(crate) struct IconSubject(Entity);

    /// 与 Blender 共用相同的留白和小物件缩放上限。
    #[derive(serde::Deserialize)]
    struct Framing {
        padding: f32,
        min_size: f32,
    }

    /// 首次变换传播后按可见网格在相机平面上的范围居中，忽略只投影的代理网格。
    pub(crate) fn fit_cameras(
        mut cameras: Query<(&IconSubject, &mut Transform, &mut Projection), Added<IconSubject>>,
        parts: Query<(&Mesh3d, &GlobalTransform), Without<MeshMaterial3d<ShadowProxyMaterial>>>,
        children: Query<&Children>,
        meshes: Res<Assets<Mesh>>,
    ) {
        if cameras.is_empty() {
            return;
        }
        let framing: Framing = serde_json::from_str(include_str!(
            "../../../../tools/assets/common/factory_icon_framing.json"
        ))
        .expect("图标取景配置格式错误");
        for (subject, mut camera, mut projection) in &mut cameras {
            let Projection::Orthographic(lens) = &mut *projection else {
                continue;
            };
            let mut bounds = Rect::EMPTY;
            let to_view = camera.compute_affine().inverse();
            for entity in std::iter::once(subject.0).chain(children.iter_descendants(subject.0)) {
                let Ok((handle, transform)) = parts.get(entity) else {
                    continue;
                };
                let Some(positions) = meshes
                    .get(handle)
                    .and_then(|m| m.attribute(Mesh::ATTRIBUTE_POSITION))
                    .and_then(|a| a.as_float3())
                else {
                    continue;
                };
                let local_to_view = to_view * transform.affine();
                for &point in positions {
                    bounds =
                        bounds.union_point(local_to_view.transform_point3(point.into()).truncate());
                }
            }
            if bounds.is_empty() {
                continue;
            }
            let shift = camera.rotation * bounds.center().extend(0.0);
            camera.translation += shift;
            let size = (bounds.size().max_element() * framing.padding).max(framing.min_size);
            lens.scaling_mode = ScalingMode::Fixed {
                width: size,
                height: size,
            };
        }
    }

    /// 所有烘焙目标共享同一光源和专用图层。
    pub fn lighting(commands: &mut Commands) -> RenderLayers {
        let icon_layer = RenderLayers::layer(3);
        commands.spawn((
            DirectionalLight {
                illuminance: 7800.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.85, -0.55, -0.25)),
            icon_layer.clone(),
            BlockIconRenderEntity,
            BlockIconRenderRoot,
        ));

        icon_layer
    }

    /// 每个目标使用独立的透明纹理，沿 X 轴错开取景。
    pub fn camera(
        commands: &mut Commands,
        images: &mut Assets<Image>,
        icon_layer: &RenderLayers,
        pixels: u32,
        origin: Vec3,
        root: Entity,
    ) -> Handle<Image> {
        let image_handle = images.add(Image::new_target_texture(
            pixels,
            pixels,
            TextureFormat::Rgba8Unorm,
            Some(TextureFormat::Rgba8UnormSrgb),
        ));
        commands.spawn((
            Camera3d::default(),
            IconSubject(root),
            bevy::pbr::ScreenSpaceTransmission::default(),
            Camera {
                order: -2,
                clear_color: Color::NONE.into(),
                ..default()
            },
            RenderTarget::Image(image_handle.clone().into()),
            Projection::Orthographic(OrthographicProjection::default_3d()),
            Transform::from_translation(origin + Vec3::splat(2.8)).looking_at(origin, Vec3::Y),
            AmbientLight {
                color: Color::WHITE,
                brightness: 520.0,
                ..default()
            },
            icon_layer.clone(),
            BlockIconRenderEntity,
            BlockIconRenderRoot,
        ));
        image_handle
    }
}
