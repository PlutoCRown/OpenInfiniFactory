//! 验收器面板的离屏预览、轨道相机与面拾取。

use bevy::camera::{RenderTarget, ScalingMode, visibility::RenderLayers};
use bevy::light::{AmbientLight, NotShadowCaster};
use bevy::picking::hover::HoverMap;
use bevy::picking::{
    pointer::{PointerButton, PointerId},
    prelude::{PointerClick, PointerDrag, PointerPress},
};
use bevy::prelude::*;

use crate::game::block_editing::OpenBlockPanelDropdown;
use crate::game::cameras::{GameplayCamera, new_gameplay_view_image};
use crate::game::state::UiPanelId;
use crate::game::ui::core::runtime::UiNavigation;
use crate::game::world::{
    grid::{GoalSettings, WorldBlocks, grid_to_world},
    rendering::{GameplayScene, WorldRenderAssets, spawn::spawn_goal_attachment_previews},
};

use super::ui::{ATTACHMENT_FACES, attachment_editable, face_is_internal};

/// 只用于验收器面板的渲染层与固定离屏尺寸。
const PREVIEW_LAYER: usize = 7;
const WIDTH: u32 = 512;
const HEIGHT: u32 = 288;
const VIEW_HEIGHT: f32 = 1.85;
const FACES: [IVec3; 6] = [
    ATTACHMENT_FACES[0],
    ATTACHMENT_FACES[1],
    ATTACHMENT_FACES[2],
    ATTACHMENT_FACES[3],
    IVec3::Y,
    IVec3::NEG_Y,
];

/// 接收面板内点击和拖动的渲染图像。
#[derive(Component)]
pub(super) struct GoalPreviewImage;

/// 显示选中面的浮层，由目标面的槽位编号定位。
#[derive(Component)]
pub(super) struct GoalFacePopup(pub u8);

/// 当前面板已渲染的内容，用于保持轨道角度并只在设置变化时重建模型。
#[derive(Clone, Copy, PartialEq)]
struct ModelState {
    settings: GoalSettings,
    blocked: [bool; 6],
}

/// 离屏实体、相机姿态和当前面选择。
#[derive(Resource, Default)]
pub(super) struct GoalPreview {
    view: Option<Entity>,
    pos: IVec3,
    root: Option<Entity>,
    camera: Option<Entity>,
    model: Option<(Entity, ModelState)>,
    yaw: f32,
    pitch: f32,
    dragged: Option<PointerId>,
    face: Option<(u8, Vec2)>,
}

impl GoalPreview {
    /// 以方块中心为焦点计算固定距离的正交相机姿态。
    fn camera_transform(&self) -> Transform {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        Transform::from_translation(
            4.0 * Vec3::new(sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch),
        )
        .looking_at(Vec3::ZERO, Vec3::Y)
    }

    /// UI 拾取以图像中心为原点，悬停和点击共用同一条正交射线与可编辑性判断。
    fn editable_face_at(&self, world: &WorldBlocks, hit: Option<Vec3>) -> Option<(u8, Vec2)> {
        let uv = hit?.truncate() + Vec2::splat(0.5);
        let index = pick_face(self.camera_transform(), uv)? as u8;
        attachment_editable(world, self.pos, &world.goal_settings(self.pos), index)
            .then_some((index, uv))
    }
}

/// 挂载隔离相机，按玩家打开时的位置初始化观察角度。
pub(super) fn sync_preview(
    mut commands: Commands,
    navigation: Res<UiNavigation>,
    world: Res<WorldBlocks>,
    assets: Option<Res<WorldRenderAssets>>,
    player: Query<&Transform, (With<GameplayCamera>, Without<GoalPreviewCamera>)>,
    mut cameras: Query<&mut Transform, With<GoalPreviewCamera>>,
    mut views: Query<(Entity, &mut ImageNode, &ComputedNode), With<GoalPreviewImage>>,
    mut preview: ResMut<GoalPreview>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut popups: Query<(&GoalFacePopup, &mut Node, &ComputedNode)>,
    roots: Query<(), With<GoalPreviewRoot>>,
) {
    let target = navigation
        .active_block_pos()
        .filter(|_| navigation.active_panel() == Some(UiPanelId::Goal));
    let item = target.and_then(|pos| {
        world
            .system_blocks()
            .get(&pos)
            .filter(|block| block.kind.accepts_material())?;
        Some((pos, assets.as_deref()?))
    });
    let (Some((pos, assets)), Ok((view_entity, mut image, view_node))) = (item, views.single_mut())
    else {
        if let Some(root) = preview.root.filter(|root| roots.contains(*root)) {
            commands.entity(root).despawn();
        }
        if preview.root.is_some() {
            *preview = GoalPreview::default();
        }
        return;
    };

    let layer = RenderLayers::layer(PREVIEW_LAYER);
    if preview.view != Some(view_entity)
        || preview.pos != pos
        || !preview.root.is_some_and(|root| roots.contains(root))
    {
        if let Some(root) = preview.root.filter(|root| roots.contains(*root)) {
            commands.entity(root).despawn();
        }
        let direction = player
            .single()
            .ok()
            .and_then(|view| (view.translation - grid_to_world(pos)).try_normalize())
            .unwrap_or(Vec3::new(0.6, 0.49, 0.63).normalize());
        *preview = GoalPreview {
            view: Some(view_entity),
            pos,
            yaw: direction.x.atan2(direction.z),
            pitch: direction.y.asin().clamp(-1.48, 1.48),
            ..default()
        };
        let target = images.add(new_gameplay_view_image(WIDTH, HEIGHT));
        *image = ImageNode::new(target.clone());
        let root = commands
            .spawn((
                Transform::IDENTITY,
                Visibility::Inherited,
                GameplayScene,
                GoalPreviewRoot,
            ))
            .id();
        let camera = commands
            .spawn((
                Camera3d::default(),
                Camera {
                    order: -1,
                    clear_color: ClearColorConfig::Custom(Color::srgb(0.085, 0.11, 0.135)),
                    ..default()
                },
                RenderTarget::Image(target.into()),
                Msaa::Sample4,
                Projection::Orthographic(OrthographicProjection {
                    // 缩短深度范围，避免漆面的深度偏移盖住前方的印花。
                    near: 0.1,
                    far: 8.0,
                    scaling_mode: ScalingMode::FixedVertical {
                        viewport_height: VIEW_HEIGHT,
                    },
                    ..OrthographicProjection::default_3d()
                }),
                preview.camera_transform(),
                AmbientLight {
                    color: Color::srgb(0.88, 0.94, 1.0),
                    brightness: 920.0,
                    ..default()
                },
                layer.clone(),
                ChildOf(root),
                GoalPreviewCamera,
            ))
            .id();
        commands.spawn((
            DirectionalLight {
                illuminance: 9700.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(3.0, 5.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
            layer.clone(),
            ChildOf(root),
        ));
        commands.spawn((
            GoalHoverFace,
            Mesh3d(assets.face_mark_mesh(IVec3::Y)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgba(0.34, 0.85, 1.0, 0.36),
                alpha_mode: AlphaMode::Blend,
                depth_bias: crate::game::world::rendering::depth_bias::OVERLAY,
                unlit: true,
                ..default()
            })),
            Visibility::Hidden,
            NotShadowCaster,
            Pickable::IGNORE,
            layer.clone(),
            ChildOf(root),
        ));
        preview.root = Some(root);
        preview.camera = Some(camera);
    }
    if let Some(camera) = preview
        .camera
        .and_then(|entity| cameras.get_mut(entity).ok())
    {
        let mut camera = camera;
        camera.set_if_neq(preview.camera_transform());
    }
    let settings = world.goal_settings(pos);
    let model = ModelState {
        settings,
        blocked: std::array::from_fn(|index| {
            if index < ATTACHMENT_FACES.len() {
                !attachment_editable(&world, pos, &settings, index as u8)
            } else {
                face_is_internal(&world, pos, FACES[index])
            }
        }),
    };
    if preview.model.is_none_or(|(_, current)| current != model) {
        if let Some((entity, _)) = preview.model {
            commands.entity(entity).despawn();
        }
        let root = preview.root.expect("preview root initialized");
        let entity = spawn_model(
            &mut commands,
            &mut meshes,
            &mut materials,
            assets,
            root,
            model,
            &layer,
        );
        preview.model = Some((entity, model));
    }
    if preview
        .face
        .is_some_and(|(index, _)| model.blocked[index as usize])
    {
        preview.face = None;
    }
    let view_size = view_node.size() * view_node.inverse_scale_factor();
    for (popup, mut node, computed) in &mut popups {
        if let Some((_, local)) = preview.face.filter(|(face, _)| *face == popup.0) {
            let size = computed.size() * computed.inverse_scale_factor();
            let size = if size == Vec2::ZERO {
                Vec2::new(180.0, 110.0)
            } else {
                size
            };
            let margin = Vec2::splat(6.0);
            let max = (view_size - size - margin).max(margin);
            let offset = Vec2::new(
                if local.x + 9.0 <= max.x {
                    local.x + 9.0
                } else {
                    local.x - size.x - 9.0
                },
                if local.y + 9.0 <= max.y {
                    local.y + 9.0
                } else {
                    local.y - size.y - 9.0
                },
            );
            let position = offset.clamp(margin, max);
            if node.display != Display::Flex
                || node.left != Val::Px(position.x)
                || node.top != Val::Px(position.y)
            {
                node.display = Display::Flex;
                node.left = Val::Px(position.x);
                node.top = Val::Px(position.y);
            }
        } else if node.display != Display::None {
            node.display = Display::None;
        }
    }
}

/// 在离屏模型上复用一个面片，提示当前鼠标指向的可编辑面。
#[derive(Component)]
pub(super) struct GoalHoverFace;

/// 根据 UI 拾取结果移动高亮，浮层、拖动及禁用面均不显示。
pub(super) fn sync_hover_face(
    preview: Res<GoalPreview>,
    world: Res<WorldBlocks>,
    navigation: Res<UiNavigation>,
    hover: Res<HoverMap>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut highlights: Query<(&mut Transform, &mut Visibility), With<GoalHoverFace>>,
) {
    let Ok((mut transform, mut visibility)) = highlights.single_mut() else {
        return;
    };
    let face = (|| {
        let view = preview.view?;
        if navigation.modal().is_some()
            || (preview.dragged == Some(PointerId::Mouse) && buttons.pressed(MouseButton::Left))
        {
            return None;
        }
        let hit = hover.get(&PointerId::Mouse)?.get(&view)?;
        preview.editable_face_at(&world, hit.position)
    })();
    if let Some((index, _)) = face {
        let normal = FACES[index as usize].as_vec3();
        transform.set_if_neq(
            Transform::from_translation(normal * 0.503)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, normal)),
        );
        visibility.set_if_neq(Visibility::Inherited);
    } else {
        visibility.set_if_neq(Visibility::Hidden);
    }
}

/// 给预览实体提供清理时的身份检查。
#[derive(Component)]
pub(super) struct GoalPreviewRoot;

/// 隔离预览相机和玩家相机的 Transform 访问。
#[derive(Component)]
pub(super) struct GoalPreviewCamera;

/// 生成目标材料、已有印花与漆，以及不可编辑面的红叉。
fn spawn_model(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &WorldRenderAssets,
    root: Entity,
    state: ModelState,
    layer: &RenderLayers,
) -> Entity {
    use crate::game::blocks::BlockKind;
    let kind = BlockKind::material_block_kind(state.settings.material);
    let rotation = if kind.is_directional() {
        Quat::from_rotation_y(state.settings.facing.yaw())
    } else {
        Quat::IDENTITY
    };
    let blocked_mesh = state.blocked.iter().any(|blocked| *blocked).then(|| {
        (
            meshes.add(Cuboid::new(0.53, 0.058, 0.018)),
            materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.16, 0.20),
                unlit: true,
                ..default()
            }),
        )
    });
    let mut stamps = state.settings.stamps;
    let mut paints = state.settings.paints;
    for index in 0..4 {
        if state.blocked[index] {
            stamps[index] = None;
            paints[index] = None;
        }
    }
    commands
        .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(root)))
        .with_children(|model| {
            model.spawn((
                Mesh3d(assets.goal_ghost_mesh(kind)),
                MeshMaterial3d(
                    assets
                        .scene_material(kind)
                        .unwrap_or_else(|| assets.block_material(kind)),
                ),
                Transform::from_rotation(rotation),
                layer.clone(),
            ));
            spawn_goal_attachment_previews(model, assets, stamps, paints, Some(layer));
            if let Some((mesh, material)) = &blocked_mesh {
                for (face, _) in FACES
                    .into_iter()
                    .zip(state.blocked)
                    .filter(|(_, blocked)| *blocked)
                {
                    let normal = face.as_vec3();
                    let rotation = Quat::from_rotation_arc(Vec3::Z, normal);
                    for angle in [-std::f32::consts::FRAC_PI_4, std::f32::consts::FRAC_PI_4] {
                        model.spawn((
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(material.clone()),
                            Transform::from_translation(normal * 0.516)
                                .with_rotation(rotation * Quat::from_rotation_z(angle)),
                            layer.clone(),
                        ));
                    }
                }
            }
        })
        .id()
}

/// 新一轮按下清除上一次拖动对点击的抑制。
pub(super) fn preview_pressed(
    event: On<PointerPress>,
    views: Query<(), With<GoalPreviewImage>>,
    mut preview: ResMut<GoalPreview>,
) {
    if event.button == PointerButton::Primary
        && event.entity == event.original_event_target()
        && views.contains(event.entity)
    {
        preview.dragged = None;
    }
}

/// 主指针拖动控制相机绕验收器旋转。
pub(super) fn preview_dragged(
    mut event: On<PointerDrag>,
    navigation: Res<UiNavigation>,
    views: Query<(), With<GoalPreviewImage>>,
    scale: Res<UiScale>,
    mut preview: ResMut<GoalPreview>,
    mut dropdown: ResMut<OpenBlockPanelDropdown>,
) {
    if event.button != PointerButton::Primary
        || event.entity != event.original_event_target()
        || !views.contains(event.entity)
        || navigation.modal().is_some()
        || navigation.active_panel() != Some(UiPanelId::Goal)
        || preview.view != Some(event.entity)
    {
        return;
    }
    let delta = event.delta / scale.0.max(0.01);
    preview.yaw -= delta.x * 0.011;
    preview.pitch = (preview.pitch + delta.y * 0.011).clamp(-1.48, 1.48);
    preview.face = None;
    preview.dragged = Some(event.pointer.id);
    dropdown.close();
    event.propagate(false);
}

/// 用与离屏相机一致的正交射线求最先命中的立方体面。
fn pick_face(camera: Transform, uv: Vec2) -> Option<usize> {
    let ndc = uv * Vec2::new(2.0, -2.0) + Vec2::new(-1.0, 1.0);
    let origin = camera.translation
        + camera.right() * (ndc.x * VIEW_HEIGHT * WIDTH as f32 / HEIGHT as f32 * 0.5)
        + camera.up() * (ndc.y * VIEW_HEIGHT * 0.5);
    let direction = camera.forward();
    FACES
        .iter()
        .enumerate()
        .filter_map(|(index, normal)| {
            let normal = normal.as_vec3();
            let slope = direction.dot(normal);
            if slope >= -0.00001 {
                return None;
            }
            let distance = (0.5 - origin.dot(normal)) / slope;
            let point = origin + direction * distance;
            (distance >= 0.0 && point.abs().max_element() <= 0.50001).then_some((index, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(index, _)| index)
}

/// 点击外侧可编辑面时显示该面的附着选项。
pub(super) fn preview_clicked(
    mut event: On<PointerClick>,
    navigation: Res<UiNavigation>,
    world: Res<WorldBlocks>,
    views: Query<&ComputedNode, With<GoalPreviewImage>>,
    mut preview: ResMut<GoalPreview>,
    mut dropdown: ResMut<OpenBlockPanelDropdown>,
) {
    if event.button != PointerButton::Primary
        || event.entity != event.original_event_target()
        || navigation.modal().is_some()
        || navigation.active_panel() != Some(UiPanelId::Goal)
        || preview.view != Some(event.entity)
    {
        return;
    }
    let Ok(node) = views.get(event.entity) else {
        return;
    };
    event.propagate(false);
    if preview.dragged == Some(event.pointer.id) {
        return;
    }
    dropdown.close();
    preview.face = preview
        .editable_face_at(&world, event.hit.position)
        .map(|(face, uv)| (face, uv * node.size() * node.inverse_scale_factor()));
}

pub(super) const PREVIEW_ASPECT: f32 = WIDTH as f32 / HEIGHT as f32;

#[cfg(test)]
mod tests {
    use super::*;

    /// 中心点击命中相机对面的可见面，背景点击不选中。
    #[test]
    fn picks_the_visible_face_in_orthographic_view() {
        for (yaw, index) in [
            (0.0, 2),
            (std::f32::consts::FRAC_PI_2, 1),
            (std::f32::consts::PI, 0),
            (-std::f32::consts::FRAC_PI_2, 3),
        ] {
            let preview = GoalPreview {
                yaw,
                pitch: 0.2,
                ..default()
            };
            assert_eq!(
                pick_face(preview.camera_transform(), Vec2::splat(0.5)),
                Some(index)
            );
            assert_eq!(
                pick_face(preview.camera_transform(), Vec2::splat(0.01)),
                None
            );
        }
        let above = GoalPreview {
            pitch: 1.35,
            ..default()
        };
        assert_eq!(
            pick_face(above.camera_transform(), Vec2::splat(0.5)),
            Some(4)
        );
    }

    /// 鼠标悬停只高亮可点击的侧面，转到顶面、移出预览或侧面变成内部时立即隐藏。
    #[test]
    fn hover_marks_only_editable_faces() {
        use crate::game::blocks::{BlockData, BlockKind};
        use crate::game::world::direction::Facing;
        use bevy::picking::backend::HitData;
        let mut app = App::new();
        let view = app.world_mut().spawn_empty().id();
        let highlight = app
            .world_mut()
            .spawn((GoalHoverFace, Transform::IDENTITY, Visibility::Hidden))
            .id();
        app.insert_resource(GoalPreview {
            view: Some(view),
            ..default()
        })
        .init_resource::<WorldBlocks>()
        .init_resource::<UiNavigation>()
        .init_resource::<HoverMap>()
        .init_resource::<ButtonInput<MouseButton>>()
        .add_systems(Update, sync_hover_face);
        app.world_mut()
            .resource_mut::<HoverMap>()
            .entry(PointerId::Mouse)
            .or_default()
            .insert(view, HitData::new(view, 0.0, Some(Vec3::ZERO), None));
        let visible =
            |app: &App| *app.world().get::<Visibility>(highlight).unwrap() == Visibility::Inherited;
        app.update();
        assert!(visible(&app));
        assert!(
            app.world()
                .get::<Transform>(highlight)
                .unwrap()
                .translation
                .z
                > 0.5
        );
        app.world_mut().resource_mut::<GoalPreview>().pitch = 1.35;
        app.update();
        assert!(!visible(&app));
        app.world_mut().resource_mut::<GoalPreview>().pitch = 0.0;
        app.world_mut()
            .resource_mut::<WorldBlocks>()
            .insert(IVec3::Z, BlockData::new(BlockKind::Goal, Facing::North));
        app.update();
        assert!(!visible(&app));
        app.world_mut()
            .resource_mut::<WorldBlocks>()
            .remove_system(&IVec3::Z);
        app.update();
        assert!(visible(&app));
        app.world_mut().resource_mut::<HoverMap>().clear();
        app.update();
        assert!(!visible(&app));
    }

    /// 只有实际相邻的验收器会把共用面标成内部。
    #[test]
    fn adjacent_goal_blocks_only_the_shared_face() {
        use crate::game::blocks::{BlockData, BlockKind};
        use crate::game::world::direction::Facing;
        let mut world = WorldBlocks::default();
        world.insert(IVec3::ZERO, BlockData::new(BlockKind::Goal, Facing::North));
        world.insert(IVec3::X, BlockData::new(BlockKind::Goal, Facing::North));
        world.insert(IVec3::Z, BlockData::new(BlockKind::Platform, Facing::North));
        assert!(face_is_internal(&world, IVec3::ZERO, IVec3::X));
        assert!(face_is_internal(&world, IVec3::X, IVec3::NEG_X));
        assert!(!face_is_internal(&world, IVec3::ZERO, IVec3::Z));
    }
}
