use bevy::prelude::*;

use super::layout::transparent_node;

/// UI 通用图标句柄（白色图标 + 透明底，可按需染色）
#[derive(Resource, Clone)]
pub struct UiIconAssets {
    /// 存档列表空白区域延续的横向槽线。
    pub rules: Handle<Image>,
    pub crosshair: Handle<Image>,
    pub edit: Handle<Image>,
    pub delete: Handle<Image>,
    pub close: Handle<Image>,
}

/// 列表空白区继续平铺行槽线，保持参考图中连续内嵌列表的层次。
pub fn create_ui_rules(images: &mut Assets<Image>) -> Handle<Image> {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let pixels = (0..34)
        .flat_map(|y| {
            let color = match y {
                0 => [205, 214, 210, 255],
                1 => [234, 238, 235, 255],
                33 => [225, 231, 227, 255],
                _ => [240, 243, 239, 255],
            };
            (0..4).flat_map(move |_| color)
        })
        .collect();
    images.add(Image::new(
        Extent3d {
            width: 4,
            height: 34,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ))
}

/// 线性操作图标跟随按钮的前景色。
#[derive(Component)]
pub struct UiGlyph;

/// 挂载固定尺寸的 UI 图标图
pub fn spawn_ui_icon(parent: &mut ChildSpawnerCommands, image: Handle<Image>, size: f32) {
    parent.spawn((
        transparent_node(Node {
            width: Val::Px(size),
            height: Val::Px(size),
            flex_shrink: 0.0,
            ..default()
        }),
        UiGlyph,
        ImageNode {
            color: super::surface::CONTROL_TEXT,
            ..ImageNode::new(image)
        },
        Pickable::IGNORE,
    ));
}
