//! 把可切换的调色、补光和远景雾参数集中在同一处。

use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal};

use crate::shared::save::RenderStyle;

/// 给现有 PBR 和相机通道提供画面风格参数。
pub(crate) struct RenderStyleProfile {
    pub grading: ColorGrading,
    pub ambient_scale: f32,
    pub reflection_scale: f32,
    pub fog: DistanceFog,
}

impl RenderStyleProfile {
    /// 解析关卡风格的调色、补光和雾。
    pub(crate) fn resolve(style: RenderStyle) -> Self {
        let (exposure, saturation, ambient_scale, reflection_scale, fog_start, fog_end) =
            match style {
                RenderStyle::Industrial => (0.0, 0.88, 0.65, 1.25, 28.0, 150.0),
                RenderStyle::Painterly => (0.28, 1.13, 1.05, 0.72, 19.0, 112.0),
            };
        Self {
            grading: ColorGrading {
                global: ColorGradingGlobal {
                    exposure,
                    post_saturation: saturation,
                    ..default()
                },
                ..default()
            },
            ambient_scale,
            reflection_scale,
            fog: DistanceFog {
                color: Color::linear_rgba(0.29, 0.53, 0.80, 0.84),
                directional_light_color: Color::NONE,
                falloff: FogFalloff::Linear {
                    start: fog_start,
                    end: fog_end,
                },
                ..default()
            },
        }
    }
}
