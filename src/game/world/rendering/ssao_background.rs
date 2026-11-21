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

/// 兼容补丁必须只处理预期入口，遇到引擎版本变化时完整保留原实现。
#[cfg(test)]
mod tests {
    use super::*;

    /// 安装一次背景分支后，正深度几何代码与导入信息保持原样。
    #[test]
    fn ssao_patch_preserves_geometry_source_and_imports() {
        use bevy::asset::io::embedded::EmbeddedAssetRegistry;
        use bevy::asset::{AssetApp, AssetPlugin};
        use bevy::pbr::ScreenSpaceAmbientOcclusionPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Shader>()
            .init_asset_loader::<bevy::shader::ShaderLoader>()
            .add_plugins(ScreenSpaceAmbientOcclusionPlugin)
            .add_systems(Update, patch_ssao_background);
        let path = "bevy_pbr/ssao/ssao.wesl";
        let asset = app
            .world()
            .resource::<EmbeddedAssetRegistry>()
            .remove_asset(std::path::Path::new(path))
            .expect("缺少引擎实际使用的 SSAO 着色器");
        let source = std::str::from_utf8(asset.value()).unwrap();
        let shader = Shader::from_wesl(source.to_owned(), format!("embedded://{path}"));
        let import_path = shader.import_path.clone();
        let imports = shader.imports.clone();
        let handle = app.world_mut().resource_mut::<Assets<Shader>>().add(shader);
        app.update();
        app.update();
        let shaders = app.world().resource::<Assets<Shader>>();
        let shader = shaders.get(&handle).unwrap();
        let Source::Wesl(patched) = &shader.source else {
            panic!("shader source type changed");
        };
        assert_eq!(patched.matches(BACKGROUND_EARLY_OUT).count(), 1);
        assert_eq!(patched.replace(BACKGROUND_EARLY_OUT, ""), source);
        assert_eq!(shader.import_path, import_path);
        assert_eq!(shader.imports, imports);
    }

    /// 上游源码没有唯一的已知偏置入口时不猜测插入位置，也不重写着色器。
    #[test]
    fn ssao_patch_keeps_unknown_upstream_source_unchanged() {
        for source in [
            "fn ssao() {}".to_string(),
            format!("{DEPTH_BIAS_NEEDLE}\n{DEPTH_BIAS_NEEDLE}"),
        ] {
            let mut app = App::new();
            app.init_resource::<Assets<Shader>>()
                .add_systems(Update, patch_ssao_background);
            let handle = app
                .world_mut()
                .resource_mut::<Assets<Shader>>()
                .add(Shader::from_wesl(
                    source.clone(),
                    "embedded://bevy_pbr/ssao/ssao.wesl",
                ));
            app.update();
            let shaders = app.world().resource::<Assets<Shader>>();
            assert_eq!(shaders.get(&handle).unwrap().source.as_str(), source);
        }
    }
}
