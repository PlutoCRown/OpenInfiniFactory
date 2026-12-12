//! 验收器面板的离屏预览、轨道相机与面拾取。

use bevy::camera::{RenderTarget, ScalingMode, visibility::RenderLayers};
use bevy::light::{AmbientLight, NotShadowCaster};
use bevy::picking::hover::HoverMap;
use bevy::picking::{
    pointer::{PointerButton, PointerId},
    prelude::{PointerClick, PointerDrag, PointerPress},
};
use bevy::prelude::*;

use crate::game::block_editing::{OpenBlockPanelDropdown, spec::Slot};
use crate::game::cameras::{GameplayCamera, new_gameplay_view_image};
use crate::game::state::UiPanelId;
use crate::game::ui::core::runtime::UiNavigation;
use crate::game::world::{
    grid::{GoalSettings, WorldBlocks, grid_to_world},
    rendering::{
        GameplayScene, WorldRenderAssets,
        spawn::{AttachmentView, preview_mesh, spawn_goal_attachment_previews},
    },
};

use super::ui::{attachment_editable, face_is_internal};

/// 只用于验收器面板的渲染层与固定离屏尺寸。
const PREVIEW_LAYER: usize = 7;
/// 离屏纹理宽度。
const WIDTH: u32 = 512;
/// 离屏纹理高度。
const HEIGHT: u32 = 288;
/// 正交视锥的可见高度。
const VIEW_HEIGHT: f32 = 1.85;
/// 依次检查四个可编辑侧面和上下底面。
const FACES: [IVec3; 6] = [
    GoalSettings::ATTACHMENT_FACES[0],
    GoalSettings::ATTACHMENT_FACES[1],
    GoalSettings::ATTACHMENT_FACES[2],
    GoalSettings::ATTACHMENT_FACES[3],
    IVec3::Y,
    IVec3::NEG_Y,
];

/// 接收面板内点击和拖动的渲染图像。
#[derive(Component)]
pub(super) struct GoalPreviewImage;

/// 四个侧面共用的印花、喷漆浮层。
#[derive(Component)]
pub(super) struct GoalFacePopup;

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
    model: Option<(Entity, ModelState)>,
    yaw: f32,
    pitch: f32,
    dragged: Option<PointerId>,
    face: Option<(u8, Vec2)>,
}

impl GoalPreview {
    /// 仅直接命中当前预览的主指针可以拖动和选择，忽略浮层冒泡。
    fn accepts(
        &self,
        nav: &UiNavigation,
        button: PointerButton,
        target: Entity,
        original: Entity,
    ) -> bool {
        button == PointerButton::Primary
            && target == original
            && self.view == Some(target)
            && nav.modal().is_none()
            && nav.active_panel() == Some(UiPanelId::Goal)
    }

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
    fn editable_face_at(&self, hit: Option<Vec3>) -> Option<(u8, Vec2)> {
        let uv = hit?.truncate() + Vec2::splat(0.5);
        let index = pick_face(self.camera_transform(), uv)?;
        let (_, model) = self.model?;
        (index < GoalSettings::ATTACHMENT_FACES.len() && !model.blocked[index])
            .then_some((index as u8, uv))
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
    mut popups: Query<(&mut Node, &ComputedNode), With<GoalFacePopup>>,
) {
    let item = navigation
        .active_block_pos()
        .filter(|_| navigation.active_panel() == Some(UiPanelId::Goal))
        .filter(|pos| {
            world
                .system_blocks()
                .get(pos)
                .is_some_and(|block| block.kind.accepts_material())
        })
        .zip(assets.as_ref());
    let active = item.zip(views.single_mut().ok());
    if let Some(root) = preview.root
        && !active.as_ref().is_some_and(|((pos, _), (view, _, _))| {
            preview.pos == *pos && preview.view == Some(*view) && commands.get_entity(root).is_ok()
        })
    {
        commands.entity(root).try_despawn();
        *preview = GoalPreview::default();
    }
    let Some(((pos, assets), (view_entity, mut image, view_node))) = active else {
        return;
    };
    let layer = RenderLayers::layer(PREVIEW_LAYER);
    if preview.root.is_none() {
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
            .spawn((Transform::IDENTITY, Visibility::Inherited, GameplayScene))
            .id();
        commands.spawn((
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
        ));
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
    }
    if let Ok(mut camera) = cameras.single_mut() {
        camera.set_if_neq(preview.camera_transform());
    }
    // 旋转相机仅变更观察角度，模型和拾取共用一份可编辑面快照。
    if preview.model.is_none() || world.is_changed() || assets.is_changed() {
        let mut settings = world.goal_settings(pos);
        let blocked = std::array::from_fn(|index| {
            if index >= GoalSettings::ATTACHMENT_FACES.len() {
                return face_is_internal(&world, pos, FACES[index]);
            }
            let blocked = !attachment_editable(&world, pos, &settings, index as u8);
            if blocked {
                settings.stamps[index] = None;
                settings.paints[index] = None;
            }
            blocked
        });
        let state = ModelState { settings, blocked };
        if preview.model.is_none_or(|(_, previous)| previous != state) {
            if let Some((entity, _)) = preview.model {
                commands.entity(entity).despawn();
            }
            if preview.face.is_some_and(|(face, _)| blocked[face as usize]) {
                preview.face = None;
            }
            let root = preview.root.expect("preview root initialized");
            let entity = spawn_model(
                &mut commands,
                &mut meshes,
                &mut materials,
                assets,
                root,
                state,
                &layer,
            );
            preview.model = Some((entity, state));
        }
    }
    let view_size = view_node.size() * view_node.inverse_scale_factor();
    for (mut node, computed) in &mut popups {
        if let Some((_, local)) = preview.face {
            let size = computed.size() * computed.inverse_scale_factor();
            let size = if size == Vec2::ZERO {
                Vec2::new(180.0, 110.0)
            } else {
                size
            };
            let margin = Vec2::splat(6.0);
            let max = (view_size - size - margin).max(margin);
            let after = local + Vec2::splat(9.0);
            let before = local - size - Vec2::splat(9.0);
            let position = Vec2::select(after.cmple(max), after, before).clamp(margin, max);
            let next = Node {
                display: Display::Flex,
                left: Val::Px(position.x),
                top: Val::Px(position.y),
                ..node.clone()
            };
            node.set_if_neq(next);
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
    navigation: Res<UiNavigation>,
    hover: Res<HoverMap>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut highlights: Query<(&mut Transform, &mut Visibility), With<GoalHoverFace>>,
) {
    let Ok((mut transform, mut visibility)) = highlights.single_mut() else {
        return;
    };
    let dragging = preview.dragged == Some(PointerId::Mouse) && buttons.pressed(MouseButton::Left);
    let face = preview
        .view
        .filter(|_| navigation.modal().is_none() && !dragging)
        .and_then(|view| hover.get(&PointerId::Mouse)?.get(&view))
        .and_then(|hit| preview.editable_face_at(hit.position));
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
    let Some(material) = state.settings.material else {
        return commands
            .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(root)))
            .id();
    };
    let kind = BlockKind::Material(material);
    let rotation = if kind.is_directional() {
        Quat::from_rotation_y(state.settings.facing.yaw())
    } else {
        Quat::IDENTITY
    };
    commands
        .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(root)))
        .with_children(|model| {
            model.spawn((
                preview_mesh(assets, kind),
                Transform::from_rotation(rotation),
                layer.clone(),
            ));
            spawn_goal_attachment_previews(
                model,
                assets,
                state.settings.stamps,
                state.settings.paints,
                AttachmentView::Panel(layer),
            );
            if !state.blocked.contains(&true) {
                return;
            }
            let mesh = meshes.add(Cuboid::new(0.53, 0.058, 0.018));
            let material = materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.16, 0.20),
                unlit: true,
                ..default()
            });
            for (face, blocked) in FACES.into_iter().zip(state.blocked) {
                if !blocked {
                    continue;
                }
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
        })
        .id()
}

/// 新一轮按下清除上一次拖动对点击的抑制。
pub(super) fn preview_pressed(event: On<PointerPress>, mut preview: ResMut<GoalPreview>) {
    if event.button == PointerButton::Primary
        && event.entity == event.original_event_target()
        && preview.view == Some(event.entity)
    {
        preview.dragged = None;
    }
}

/// 主指针拖动控制相机绕验收器旋转。
pub(super) fn preview_dragged(
    mut event: On<PointerDrag>,
    navigation: Res<UiNavigation>,
    scale: Res<UiScale>,
    mut preview: ResMut<GoalPreview>,
    mut dropdown: ResMut<OpenBlockPanelDropdown>,
) {
    if !preview.accepts(
        &navigation,
        event.button,
        event.entity,
        event.original_event_target(),
    ) {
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
        + camera.right() * (ndc.x * VIEW_HEIGHT * PREVIEW_ASPECT * 0.5)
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
    mut slots: Query<&mut Slot>,
    mut preview: ResMut<GoalPreview>,
    mut dropdown: ResMut<OpenBlockPanelDropdown>,
) {
    if !preview.accepts(
        &navigation,
        event.button,
        event.entity,
        event.original_event_target(),
    ) {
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
        .editable_face_at(event.hit.position)
        .filter(|&(face, _)| {
            !world.is_changed()
                || attachment_editable(&world, preview.pos, &world.goal_settings(preview.pos), face)
        })
        .map(|(face, uv)| (face, uv * node.size() * node.inverse_scale_factor()));
    // 四个侧面共用一个浮层，切面只替换两个槽的目标。
    if let Some((face, _)) = preview.face {
        for mut slot in &mut slots {
            match *slot {
                Slot::GoalStamp(_) => slot.set_if_neq(Slot::GoalStamp(face)),
                Slot::GoalPaint(_) => slot.set_if_neq(Slot::GoalPaint(face)),
                _ => continue,
            };
        }
    }
}

/// 面板图片使用离屏纹理的宽高比。
pub(super) const PREVIEW_ASPECT: f32 = WIDTH as f32 / HEIGHT as f32;
