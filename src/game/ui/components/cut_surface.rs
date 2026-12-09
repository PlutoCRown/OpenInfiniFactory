use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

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
        super::button::inset_border(),
    )
}
