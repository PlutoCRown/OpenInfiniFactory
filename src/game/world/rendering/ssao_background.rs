//! Bevy 0.20 兼容：跳过 SSAO 中没有不透明几何覆盖的背景采样。

use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::shader::{Shader, Source};

/// 只匹配已核对过的 SSAO 深度偏置位置，版本变化时保留引擎原实现。
const DEPTH_BIAS_NEEDLE: &str = "    pixel_depth += 0.00001; // Avoid depth precision issues";
/// 邻域深度边缘已写入，背景只需输出无遮蔽值而无需执行几何采样循环。
const BACKGROUND_EARLY_OUT: &str = "    // OIF: 背景没有几何表面，不参与环境遮蔽采样。\n    if pixel_depth <= 0.0 {\n        textureStore(ambient_occlusion, pixel_coordinates, vec4<f32>(1.0, 0.0, 0.0, 0.0));\n        return;\n    }\n\n";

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
    let path = shader.path.clone();
    shaders.get_mut(id).unwrap().source = Source::Wesl(patched.into());
    info!("SSAO background optimization installed for {path}");
}
