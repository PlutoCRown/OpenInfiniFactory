//! Bevy 0.20 兼容：跳过背景采样，并在高分辨率下交错采样超高档 SSAO。

use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::shader::{Shader, Source};

/// 只匹配已核对过的 SSAO 深度偏置位置，版本变化时保留引擎原实现。
const DEPTH_BIAS_NEEDLE: &str = "    pixel_depth += 0.00001; // Avoid depth precision issues";
/// 邻域深度边缘已写入，背景只需输出无遮蔽值而无需执行几何采样循环。
const BACKGROUND_EARLY_OUT: &str = "    // OIF: 背景没有几何表面，不参与环境遮蔽采样。\n    if pixel_depth <= 0.0 {\n        textureStore(ambient_occlusion, pixel_coordinates, vec4<f32>(1.0, 0.0, 0.0, 0.0));\n        return;\n    }\n\n";

/// 超高档将九个方向分成三组，邻近像素和连续帧轮流取样，沿用引擎的边缘降噪与 TAA。
const INTERLEAVED_NOISE: &str = r#"
    var noise = load_noise(pixel_coordinates);
    @if(TEMPORAL_JITTER) {
        if (slice_count == 9.0 && view.viewport.z * view.viewport.w >= 4000000.0) {
            let phase = (global_id.x + 2u * global_id.y + globals.frame_count) % 3u;
            noise.x = (noise.x + f32(phase)) / 3.0;
            slice_count = 3.0;
        }
    }
"#;

/// 有渲染世界时等待引擎 SSAO 资产首次加载，在提取前安装精确背景分支。
pub(super) fn install_ssao_background_filter(app: &mut App) {
    if app.get_sub_app(RenderApp).is_some() {
        app.add_systems(Update, patch_ssao_background);
    }
}

/// 只修改原着色器源码，保持引擎声明的导入、宏定义和依赖句柄不变。
fn patch_ssao_background(mut shaders: ResMut<Assets<Shader>>, mut finished: Local<bool>) {
    if *finished {
        return;
    }
    let Some((id, shader)) = shaders
        .iter()
        .find(|(_, shader)| shader.path.ends_with("ssao/ssao.wesl"))
    else {
        return;
    };
    *finished = true;
    let Source::Wesl(source) = &shader.source else {
        warn!(
            "SSAO background optimization skipped: {} is no longer WESL",
            shader.path
        );
        return;
    };
    if source.matches(DEPTH_BIAS_NEEDLE).count() != 1 {
        warn!(
            "SSAO background optimization skipped: {} has an unrecognized depth-bias implementation",
            shader.path
        );
        return;
    }
    let patched = source.replacen(
        DEPTH_BIAS_NEEDLE,
        &format!("{BACKGROUND_EARLY_OUT}{DEPTH_BIAS_NEEDLE}"),
        1,
    );
    // 方向数量同时用于采样间隔和结果归一化，必须一起修改。
    let count = "let slice_count = f32(constants::SLICE_COUNT);";
    let noise = "let noise = load_noise(pixel_coordinates);";
    let patched = if patched.matches(count).count() == 1 && patched.matches(noise).count() == 1 {
        patched
            .replacen(count, "var slice_count = f32(constants::SLICE_COUNT);", 1)
            .replacen(noise, INTERLEAVED_NOISE, 1)
    } else {
        warn!("SSAO interleaving skipped: unexpected shader source");
        patched
    };
    let path = shader.path.clone();
    shaders.get_mut(id).unwrap().source = Source::Wesl(patched.into());
    info!("SSAO background optimization installed for {path}");
}
