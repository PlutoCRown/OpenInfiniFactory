//! 表面与字体主题，图标绑定和通用布局。
use crate::game::ui::types::{HoverTooltip, LocalizedText};
use bevy::asset::RenderAssetUsages;
use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::TextCursorStyle;
use std::collections::HashMap;

/// 共用存档封面和天空预览的 PNG 解码规则。
pub(in crate::game::ui) fn decode_ui_png(bytes: &[u8]) -> Option<Image> {
    use bevy::image::{CompressedImageFormats, ImageFormat, ImageSampler, ImageType};
    Image::from_buffer(
        bytes,
        ImageType::Format(ImageFormat::Png),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .ok()
}

/// 构建透明容器。
pub fn transparent_node(style: Node) -> impl Bundle {
    (style, BackgroundColor(Color::NONE))
}

/// 根节点覆盖整个 UI 视口。
pub fn root_node() -> impl Bundle {
    transparent_node(overlay_node())
}

/// 铺满父级的覆盖层，调用方选择背景和拾取规则。
pub fn overlay_node() -> Node {
    Node {
        width: percent(100),
        height: percent(100),
        position_type: PositionType::Absolute,
        ..default()
    }
}

/// 浮层在首次取得定位坐标前隐藏，之后从左上角移动。
pub(in crate::game::ui) fn hidden_overlay() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::ZERO,
        top: Val::ZERO,
        display: Display::None,
        ..default()
    }
}

/// 内容列占满剩余空间，允许窄屏页内滚动。
pub(in crate::game::ui) fn page_column() -> Node {
    Node {
        width: Val::Percent(100.),
        flex_grow: 1.,
        min_height: Val::ZERO,
        flex_direction: FlexDirection::Column,
        ..default()
    }
}

/// 菜单按百分比铺满可用空间，图标控件按像素占位，内容都在中心。
pub(in crate::game::ui) fn centered_node(size: Val) -> Node {
    Node {
        width: size,
        height: size,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    }
}

/// 按窗口逻辑像素计算节点的命中范围。
pub fn ui_logical_bounds(computed: &ComputedNode, transform: &UiGlobalTransform) -> Rect {
    let inverse_scale = computed.inverse_scale_factor();
    Rect::from_center_size(
        transform.translation.trunc() * inverse_scale,
        computed.size() * inverse_scale,
    )
}

/// 把窗口逻辑像素换成 UiScale 之后的 UI 布局坐标
pub fn window_to_ui(position: Vec2, ui_scale: &UiScale) -> Vec2 {
    position / ui_scale.0.max(0.01)
}

/// 按内容排布操作按钮，只有空间不足时才整体换行。
pub fn flex_row_auto(min_height: f32, column_gap: f32) -> impl Bundle {
    transparent_node(Node {
        min_height: Val::Px(default_button_size(min_height)),
        flex_wrap: FlexWrap::Wrap,
        flex_shrink: 0.0,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        align_self: AlignSelf::Center,
        column_gap: Val::Px(column_gap),
        row_gap: Val::Px(column_gap),
        ..default()
    })
}

/// 按钮的统一尺寸倍率。
const DEFAULT_BUTTON_SCALE: f32 = 1.2;
/// 字体的统一尺寸倍率。
const DEFAULT_TEXT_SCALE: f32 = 1.5;

/// 把设计字号换成 UI 使用的像素字号。
pub fn default_font_size(font_size: f32) -> FontSize {
    FontSize::Px(font_size * DEFAULT_TEXT_SCALE)
}

/// 将控件设计尺寸转换为布局像素。
pub fn default_button_size(size: f32) -> f32 {
    size * DEFAULT_BUTTON_SCALE
}

/// 生成正文和默认字号、颜色。
pub fn text(value: impl Into<String>, font_size: f32, color: Color) -> impl Bundle {
    weighted_text(value, font_size, color, FontWeight::NORMAL)
}

/// 标题和页签在创建时直接设定字重，避免再次覆盖文字样式。
pub(in crate::game::ui) fn weighted_text(
    value: impl Into<String>,
    font_size: f32,
    color: Color,
    weight: FontWeight,
) -> impl Bundle {
    (
        Text::new(value),
        TextFont::from_font_size(default_font_size(font_size)).with_font_weight(weight),
        TextColor(color),
    )
}

/// 绑定静态文案键，实体插入时从所属游戏实例的语言表填入文字。
pub fn localized_text(
    key: &'static str,
    font_size: f32,
    color: Color,
) -> (impl Bundle, LocalizedText) {
    (text("", font_size, color), LocalizedText { key })
}

/// 表单问号支持悬停和点选，独立于背包物品的悬停提示。
#[derive(Component)]
pub(crate) struct HelpButton(pub HoverTooltip);

/// 问号外圈保留透明点击区域，方便手指点选。
pub fn spawn_help(parent: &mut ChildSpawnerCommands, key: &'static str) {
    let description_key = match key {
        "save_settings.sky_presets" => "save_settings.sky_presets_hint",
        "save_settings.light_direction" => "help.light_direction",
        "panel.offset" => "help.generator_offset",
        "settings.render_scale" => "help.render_scale",
        "settings.reflections" => "help.reflections",
        _ => return,
    };
    parent
        .spawn((
            Node {
                flex_shrink: 0.0,
                ..centered_node(px(32))
            },
            HelpButton(HoverTooltip {
                name_key: key,
                description_key,
            }),
            Pickable::default(),
        ))
        .with_children(|button| {
            button
                .spawn((
                    Node {
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::MAX,
                        ..centered_node(px(21))
                    },
                    BorderColor::all(super::panel::STATUS_TEXT),
                    Pickable::IGNORE,
                ))
                .with_child((text("?", 10.0, super::panel::STATUS_TEXT), Pickable::IGNORE));
        });
}

/// 静态标签、输入框和图标共用的界面资源。
#[derive(Resource, Clone, Default)]
pub struct UiAssets {
    pub font: Handle<Font>,
    pub crosshair: Handle<Image>,
    pub edit: Handle<Image>,
    pub delete: Handle<Image>,
    pub close: Handle<Image>,
    pub pause_resume: Handle<Image>,
    pub pause_toggle_mode: Handle<Image>,
    pub pause_save: Handle<Image>,
    pub pause_save_as: Handle<Image>,
    pub pause_export: Handle<Image>,
    pub pause_reset: Handle<Image>,
    pub pause_settings: Handle<Image>,
    pub pause_scene: Handle<Image>,
    pub pause_back: Handle<Image>,
    pub touch_jump: Handle<Image>,
    pub touch_place: Handle<Image>,
    pub touch_inventory: Handle<Image>,
    pub touch_menu: Handle<Image>,
    pub touch_stop: Handle<Image>,
    pub touch_step: Handle<Image>,
    pub touch_fast: Handle<Image>,
    pub touch_rotate: Handle<Image>,
}

/// 线性操作图标跟随按钮的前景色。
#[derive(Component)]
pub struct UiGlyph;

/// 图标在插入时绑定到当前游戏实例的资产。
#[derive(Component, Clone, Copy)]
#[require(ImageNode)]
#[component(on_insert = bind_icon)]
pub enum UiIcon {
    Edit,
    Delete,
    Close,
    Crosshair,
    PauseResume,
    PauseToggleMode,
    PauseSave,
    PauseSaveAs,
    PauseExport,
    PauseReset,
    PauseSettings,
    PauseSaveSettings,
    PauseBack,
    TouchJump,
    TouchPlace,
    TouchInventory,
    TouchMenu,
    TouchStop,
    TouchStep,
    TouchFast,
    TouchRotate,
}

/// 只写入图片句柄，保留节点自带的颜色和铺排方式。
fn bind_icon(
    mut world: bevy::ecs::world::DeferredWorld,
    context: bevy::ecs::lifecycle::HookContext,
) {
    let Some(assets) = world.get_resource::<UiAssets>() else {
        return;
    };
    let handle = match world.get::<UiIcon>(context.entity).unwrap() {
        UiIcon::Edit => &assets.edit,
        UiIcon::Delete => &assets.delete,
        UiIcon::Close => &assets.close,
        UiIcon::Crosshair => &assets.crosshair,
        UiIcon::PauseResume => &assets.pause_resume,
        UiIcon::PauseToggleMode => &assets.pause_toggle_mode,
        UiIcon::PauseSave => &assets.pause_save,
        UiIcon::PauseSaveAs => &assets.pause_save_as,
        UiIcon::PauseExport => &assets.pause_export,
        UiIcon::PauseReset => &assets.pause_reset,
        UiIcon::PauseSettings => &assets.pause_settings,
        UiIcon::PauseSaveSettings => &assets.pause_scene,
        UiIcon::PauseBack => &assets.pause_back,
        UiIcon::TouchJump => &assets.touch_jump,
        UiIcon::TouchPlace => &assets.touch_place,
        UiIcon::TouchInventory => &assets.touch_inventory,
        UiIcon::TouchMenu => &assets.touch_menu,
        UiIcon::TouchStop => &assets.touch_stop,
        UiIcon::TouchStep => &assets.touch_step,
        UiIcon::TouchFast => &assets.touch_fast,
        UiIcon::TouchRotate => &assets.touch_rotate,
    }
    .clone();
    world.get_mut::<ImageNode>(context.entity).unwrap().image = handle;
}

/// 按按钮大小补偿图标透明边缘，铅笔底线与垃圾桶盖分别向上、向下微调视觉中心。
pub(crate) fn button_glyph(image: UiIcon, button_size: f32) -> impl Bundle {
    let (ratio, offset_y) = match image {
        UiIcon::Close => (0.72, 0.),
        UiIcon::Edit => (0.62, -4.),
        UiIcon::Delete => (0.62, 2.),
        _ => (1., 0.),
    };
    let size = px((button_size * ratio * 0.5).round() * 2.);
    (
        Node {
            width: size,
            height: size,
            flex_shrink: 0.,
            ..default()
        },
        UiTransform::from_translation(Val2::percent(0., offset_y)),
        UiGlyph,
        image,
        ImageNode {
            color: CONTROL_TEXT,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// 灰色控件上的深色文字，与参考按钮和输入框保持一致。
pub const CONTROL_TEXT: Color = Color::srgb_u8(39, 48, 53);
/// 聚焦输入框的暖色底。
pub const INPUT_FOCUS_BG: Color = Color::WHITE;
/// 输入框外层表面，焦点由内部原生文本编辑器提供。
#[derive(Component)]
pub struct InputSurface;

/// 注册实验室控件的九宫格纹理更新。
pub struct UiSurfacePlugin;

impl Plugin for UiSurfacePlugin {
    /// 在布局前为有变化的切角表面安装纹理。
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (super::controls::sync_slider_parts, sync_cut_surfaces)
                .before(bevy::ui::UiSystems::Prepare),
        );
    }
}

/// 分区用一条细分隔线区分内容和面板。
pub fn recessed_surface(mut node: Node, background: Color) -> impl Bundle {
    node.border = UiRect::all(Val::Px(1.0));
    (
        node,
        BackgroundColor(background),
        BorderColor::all(Color::srgb_u8(192, 201, 197)),
    )
}

/// 可编辑表面复用凹槽外观，文本编辑和输入法仍交给原生 TextInput。
pub fn input_surface(node: Node) -> impl Bundle {
    (
        recessed_surface(node, Color::srgb_u8(235, 239, 236)),
        InputSurface,
    )
}

/// 只在焦点或挂载变化时更新输入框，聚焦后使用暖底、深色文字与琥珀色选区。
pub fn update_input_surfaces(
    focus: Option<Res<InputFocus>>,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    mut surfaces: Query<(
        Entity,
        Ref<InputSurface>,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut text: Query<(&mut TextColor, Option<&mut TextCursorStyle>)>,
) {
    let focused_surface = focus
        .as_ref()
        .and_then(|focus| focus.get())
        .and_then(|mut entity| {
            loop {
                if surfaces.contains(entity) {
                    break Some(entity);
                }
                let Ok(parent) = parents.get(entity) else {
                    break None;
                };
                entity = parent.parent();
            }
        });
    let focus_changed = focus.as_ref().is_some_and(|focus| focus.is_changed());
    for (entity, marker, mut background, mut border) in &mut surfaces {
        if !focus_changed && !marker.is_added() {
            continue;
        }
        let active = focused_surface == Some(entity);
        background.set_if_neq(BackgroundColor(if active {
            INPUT_FOCUS_BG
        } else {
            Color::srgb_u8(235, 239, 236)
        }));
        border.set_if_neq(BorderColor {
            top: Color::srgb(0.18, 0.15, 0.12),
            bottom: Color::srgb(0.65, 0.62, 0.58),
            left: if active {
                Color::srgb(0.65, 0.53, 0.36)
            } else {
                Color::srgb(0.37, 0.37, 0.37)
            },
            right: if active {
                Color::srgb(0.65, 0.53, 0.36)
            } else {
                Color::srgb(0.37, 0.37, 0.37)
            },
        });
        for child in children.iter_descendants(entity) {
            if let Ok((mut color, cursor)) = text.get_mut(child) {
                color.set_if_neq(TextColor(CONTROL_TEXT));
                if let Some(mut cursor) = cursor {
                    cursor.set_if_neq(TextCursorStyle {
                        color: CONTROL_TEXT,
                        selection_color: Color::srgba(0.39, 0.56, 0.59, 0.44),
                        unfocused_selection_color: Color::srgba(0.30, 0.26, 0.21, 0.18),
                        selected_text_color: Some(CONTROL_TEXT),
                        selection_radius: 0.1,
                    });
                }
            }
        }
    }
}

/// 表面的底色独立于矩形背景，以保留四角的透明像素。
#[derive(Component, Clone, Copy, PartialEq)]
pub struct FaceColor(pub Color);

impl From<Color> for FaceColor {
    /// 将控件状态颜色转为切角表面的填充色。
    fn from(color: Color) -> Self {
        Self(color)
    }
}

/// 控件和面板共享切角规则，九宫格缩放只拉伸直边。
#[derive(Component, Clone, Copy, Eq, Hash, PartialEq)]
pub enum CutSurface {
    Control,
    Slot,
    Panel,
}

/// 同一形状和配色只生成一张九宫格纹理，状态切换时复用。
pub(super) fn sync_cut_surfaces(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut cache: Local<HashMap<(CutSurface, [u8; 4], [u8; 4]), Handle<Image>>>,
    surfaces: Query<
        (Entity, &CutSurface, &FaceColor, &BorderColor),
        Or<(
            Changed<CutSurface>,
            Changed<FaceColor>,
            Changed<BorderColor>,
        )>,
    >,
) {
    for (entity, &shape, fill, edge) in &surfaces {
        let face = fill.0.to_srgba().to_u8_array();
        let line = edge.top.to_srgba().to_u8_array();
        let cut = match shape {
            CutSurface::Panel => 12,
            CutSurface::Control | CutSurface::Slot => 7,
        };
        let handle = cache.entry((shape, face, line)).or_insert_with(|| {
            images.add(cut_image(
                cut,
                face,
                line,
                if shape == CutSurface::Slot { 2 } else { 1 },
            ))
        });
        commands.entity(entity).insert(
            ImageNode::new(handle.clone())
                .with_visual_box(bevy::ui::VisualBox::BorderBox)
                .with_mode(NodeImageMode::Sliced(TextureSlicer {
                    border: ((cut + 6) as f32).into(),
                    ..default()
                })),
        );
    }
}

/// 按逻辑像素绘制抗锯齿斜边、窄轮廓和五像素底边。
fn cut_image(cut: usize, fill: [u8; 4], line: [u8; 4], stroke: i32) -> Image {
    let size = 2 * (cut + 6) + 1;
    let mut pixels = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let dx = x.min(size - 1 - x) as i32;
            let dy = y.min(size - 1 - y) as i32;
            let diagonal = dx + dy - cut as i32;
            let lip = y + 5 >= size || (y > size / 2 && diagonal < 5);
            let mut rgba = if lip || dx < stroke || dy < stroke || diagonal < stroke {
                line
            } else {
                fill
            };
            if diagonal < -1 {
                rgba[3] = 0;
            } else if diagonal == -1 {
                rgba = line;
                rgba[3] /= 2;
            }
            pixels.extend_from_slice(&rgba);
        }
    }
    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// 物品格与按钮使用相同的切角，边框颜色由交互系统更新。
pub fn slot_surface(node: Node) -> impl Bundle {
    (
        node,
        CutSurface::Slot,
        FaceColor(Color::srgb_u8(226, 232, 229)),
        super::controls::inset_border(),
    )
}
