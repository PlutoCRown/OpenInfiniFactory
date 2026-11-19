//! 单通道天空背景，用预生成天气噪声构造分层远景。

use bevy::core_pipeline::{
    Core3dSystems, FullscreenShader,
    core_3d::{CORE_3D_DEPTH_FORMAT, main_opaque_pass_3d, main_transparent_pass_3d},
    schedule::Core3d,
};
use bevy::prelude::*;
use bevy::render::{
    RenderApp, RenderStartup,
    extract_component::{
        ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
        UniformComponentPlugin,
    },
    render_resource::{
        binding_types::{sampler, texture_2d, uniform_buffer},
        *,
    },
    renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
    view::{ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms},
};

use super::lighting::resolved_sun_direction;
use crate::shared::save::PuzzleLighting;

/// 随相机提取的太阳方向和高空云层缓慢平移的时间。
#[derive(Component, Clone, Copy, ExtractComponent, ShaderType)]
#[extract_app(RenderApp)]
#[extract_component_sync_target((Self, DynamicUniformIndex<ProceduralSky>))]
pub(super) struct ProceduralSky {
    pub sun_dir: Vec3,
    pub time: f32,
    pub preset: u32,
}

impl ProceduralSky {
    /// 天空圆盘与场景主光使用同一个方向。
    pub fn from_lighting(lighting: &PuzzleLighting) -> Self {
        Self {
            sun_dir: resolved_sun_direction(lighting.direction),
            time: 0.0,
            preset: lighting.sky_preset.unwrap_or_default() as u32,
        }
    }
}

/// 在不透明和透明绘制之间插入天空背景。
pub(super) struct ProceduralSkyPlugin;

impl Plugin for ProceduralSkyPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<ProceduralSky>::default(),
            UniformComponentPlugin::<ProceduralSky>::default(),
        ))
        .add_systems(PostUpdate, advance_sky_time);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, prepare_sky_pipeline)
            .add_systems(
                Core3d,
                render_procedural_sky
                    .in_set(Core3dSystems::MainPass)
                    .after(main_opaque_pass_3d)
                    .before(main_transparent_pass_3d),
            );
    }
}

/// 云层时间与相机的绘制次数无关。
fn advance_sky_time(time: Res<Time>, mut skies: Query<&mut ProceduralSky>) {
    for mut sky in &mut skies {
        sky.time = time.elapsed_secs_wrapped();
    }
}

/// 全部分辨率共用一条天空管线和一张天气纹理。
#[derive(Resource)]
struct SkyPipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
    weather: TextureView,
    sampler: Sampler,
}

/// 一次性生成周期天气噪声，供上下云层在同一次绘制中采样。
fn prepare_sky_pipeline(
    mut commands: Commands,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    asset_server: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    pipelines: Res<PipelineCache>,
) {
    let hash = |x: u32, y: u32, scale: u32| -> f32 {
        let mut n = x.wrapping_mul(1597334677)
            ^ y.wrapping_mul(3812015801)
            ^ scale.wrapping_mul(2798796415)
            ^ 0x9e3779b9;
        n = (n ^ (n >> 16)).wrapping_mul(2246822519);
        n = (n ^ (n >> 13)).wrapping_mul(3266489917);
        (n ^ (n >> 16)) as f32 / u32::MAX as f32
    };
    // 天气图使用周期多尺度噪声，边缘重复不会出现纹理接缝。
    let mut weather = Vec::with_capacity(256 * 256);
    for y in 0..256 {
        for x in 0..256 {
            let mut value = 0.0;
            let mut amplitude = 0.5;
            for cells in [4, 8, 16, 32] {
                let p = Vec2::new(x as f32, y as f32) * (cells as f32 / 256.0);
                let i = p.floor().as_uvec2();
                let f = p.fract();
                let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
                let a = hash(i.x % cells, i.y % cells, cells);
                let b = hash((i.x + 1) % cells, i.y % cells, cells);
                let c = hash(i.x % cells, (i.y + 1) % cells, cells);
                let d = hash((i.x + 1) % cells, (i.y + 1) % cells, cells);
                value +=
                    amplitude * ((a + (b - a) * u.x) * (1.0 - u.y) + (c + (d - c) * u.x) * u.y);
                amplitude *= 0.5;
            }
            weather.push((value / 0.9375 * 255.0) as u8);
        }
    }
    let weather = device
        .create_texture_with_data(
            &queue,
            &TextureDescriptor {
                label: Some("sky_weather"),
                size: Extent3d {
                    width: 256,
                    height: 256,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::R8Unorm,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            TextureDataOrder::LayerMajor,
            &weather,
        )
        .create_view(&default());
    let layout = BindGroupLayoutDescriptor::new(
        "sky_background_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer::<ProceduralSky>(true),
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let id = pipelines.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("sky_background".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: asset_server.load("shaders/sky_material.wesl"),
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        }),
        ..default()
    });
    commands.insert_resource(SkyPipeline {
        layout,
        id,
        weather,
        sampler: device.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        }),
    });
}

/// 只给远平面像素绘制背景，使透明物体能正常叠加在天空前方。
fn render_procedural_sky(
    view: ViewQuery<
        (
            &ViewTarget,
            &ViewDepthStencilTexture,
            &ViewUniformOffset,
            &DynamicUniformIndex<ProceduralSky>,
        ),
        With<ProceduralSky>,
    >,
    pipeline: Res<SkyPipeline>,
    pipelines: Res<PipelineCache>,
    views: Res<ViewUniforms>,
    skies: Res<ComponentUniforms<ProceduralSky>>,
    mut ctx: RenderContext,
) {
    let (Some(background), Some(view_binding), Some(sky_binding)) = (
        pipelines.get_render_pipeline(pipeline.id),
        views.uniforms.binding(),
        skies.uniforms().binding(),
    ) else {
        return;
    };
    let (target, depth, view_offset, sky_index) = view.into_inner();
    let group = ctx.render_device().create_bind_group(
        "sky_background_bind_group",
        &pipelines.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((
            view_binding,
            sky_binding,
            &pipeline.weather,
            &pipeline.sampler,
        )),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("sky_background"),
            color_attachments: &[Some(target.get_color_attachment())],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_pipeline(background);
    pass.set_bind_group(0, &group, &[view_offset.offset, sky_index.index()]);
    pass.draw(0..3, 0..1);
}

/// 原生 GPU 验证实际管线、远平面遮挡与窗口尺寸变化，CI 可按需执行。
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use bevy::audio::AudioPlugin;
    use bevy::camera::{Hdr, RenderTarget};
    use bevy::core_pipeline::tonemapping::Tonemapping;
    use bevy::render::{
        RenderPlugin,
        pipelined_rendering::PipelinedRenderingPlugin,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    };
    use bevy::window::ExitCondition;
    use bevy::winit::WinitPlugin;

    /// 将 GPU 回读图像保存在测试世界，验证实际像素而非只有编译结果。
    #[derive(Resource, Default)]
    struct Captures(Vec<Image>);

    /// 等待实际 GPU 截图，供尺寸变化和关闭天空后的像素检查共用。
    fn capture_image(app: &mut App, image: &Handle<Image>) -> Image {
        let count = app.world().resource::<Captures>().0.len();
        app.world_mut()
            .spawn(Screenshot::image(image.clone()))
            .observe(
                |event: On<ScreenshotCaptured>, mut captures: ResMut<Captures>| {
                    captures.0.push(event.image.clone());
                },
            );
        for _ in 0..20 {
            app.update();
            app.world()
                .resource::<RenderDevice>()
                .poll(PollType::Wait {
                    submission_index: None,
                    timeout: None,
                })
                .unwrap();
            if app.world().resource::<Captures>().0.len() > count {
                return app.world().resource::<Captures>().0.last().unwrap().clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("GPU screenshot timed out");
    }

    /// 验证天空遮挡、尺寸变化，以及关闭后透明前景不再透出残留背景。
    #[test]
    #[ignore = "需要原生 GPU；cargo test --lib sky_gpu_smoke -- --ignored --nocapture"]
    fn sky_gpu_smoke() {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .set(RenderPlugin {
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<AudioPlugin>()
                .disable::<PipelinedRenderingPlugin>(),
        )
        .add_plugins((
            ProceduralSkyPlugin,
            super::super::frame_ready::SceneReadinessPlugin,
        ))
        .init_resource::<Captures>();
        app.finish();
        app.cleanup();
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::new_target_texture(
                640,
                360,
                TextureFormat::Rgba8UnormSrgb,
                None,
            ));
        let camera_transform = Transform::default().looking_to(Vec3::new(0.0, 0.55, -1.0), Vec3::Y);
        let ui_image =
            app.world_mut()
                .resource_mut::<Assets<Image>>()
                .add(Image::new_target_texture(
                    64,
                    64,
                    TextureFormat::Rgba8UnormSrgb,
                    None,
                ));
        let ui_camera = app
            .world_mut()
            .spawn((
                Camera2d,
                RenderTarget::Image(ui_image.into()),
                Camera {
                    order: 1,
                    ..default()
                },
                super::super::frame_ready::SceneFrameReady::default(),
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Camera {
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    ..default()
                },
                Hdr,
                Msaa::Off,
                Tonemapping::TonyMcMapface,
                RenderTarget::Image(image.clone().into()),
                camera_transform,
                ProceduralSky::from_lighting(&PuzzleLighting::default()),
                super::super::frame_ready::SceneFrameReady::default(),
            ))
            .id();
        let mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::from_length(0.7));
        let material = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.0, 0.5),
                unlit: true,
                ..default()
            });
        app.world_mut().spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(camera_transform.forward() * 3.0),
        ));
        for (width, height) in [(640, 360), (801, 451)] {
            app.world_mut()
                .entity_mut(camera)
                .insert(super::super::frame_ready::SceneFrameReady::default());
            assert!(
                !app.world()
                    .get::<super::super::frame_ready::SceneFrameReady>(camera)
                    .unwrap()
                    .is_ready()
            );
            app.world_mut()
                .resource_mut::<Assets<Image>>()
                .get_mut(&image)
                .unwrap()
                .resize(Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                });
            for _ in 0..40 {
                app.update();
                app.world()
                    .resource::<RenderDevice>()
                    .poll(PollType::Wait {
                        submission_index: None,
                        timeout: None,
                    })
                    .unwrap();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(
                app.world()
                    .get::<super::super::frame_ready::SceneFrameReady>(camera)
                    .unwrap()
                    .is_ready(),
                "GPU first-frame receipt never arrived"
            );
            assert!(
                app.world()
                    .get::<super::super::frame_ready::SceneFrameReady>(ui_camera)
                    .unwrap()
                    .is_ready(),
                "2D loading-cover GPU receipt never arrived"
            );
            let render = app.sub_app(RenderApp);
            let pipeline = render.world().resource::<SkyPipeline>();
            let pipelines = render.world().resource::<PipelineCache>();
            assert!(
                pipelines.get_render_pipeline(pipeline.id).is_some(),
                "{:?}",
                pipelines.get_render_pipeline_state(pipeline.id)
            );
            let rgba = capture_image(&mut app, &image)
                .try_into_dynamic()
                .unwrap()
                .to_rgba8();
            assert_eq!(rgba.dimensions(), (width, height));
            let center = rgba.get_pixel(width / 2, height / 2);
            assert!(
                u16::from(center[0]) > 2 * u16::from(center[1]) && center[2] > center[1],
                "foreground covered: {center:?}"
            );
            let corner = rgba.get_pixel(width / 4, height / 4);
            assert!(corner[0] > 10 && corner[2] > 30, "sky missing: {corner:?}");
            if let Some(path) = std::env::var_os("OIF_SKY_TEST_IMAGE") {
                rgba.save(path).unwrap();
            }
        }
        // 检查三种星空在真实 GPU 背景中的像素差异。
        use crate::shared::save::SkyPreset;
        let mut captured_backgrounds = Vec::new();
        for (preset, name) in [
            (SkyPreset::DeepSpace, "deep_space"),
            (SkyPreset::MilkyWay, "milky_way"),
            (SkyPreset::Nebula, "nebula"),
        ] {
            app.world_mut()
                .get_mut::<ProceduralSky>(camera)
                .unwrap()
                .preset = preset as u32;
            app.update();
            let rgba = capture_image(&mut app, &image)
                .try_into_dynamic()
                .unwrap()
                .to_rgba8();
            let background: Vec<_> = rgba.pixels().step_by(47).copied().collect();
            assert!(background.iter().any(|pixel| pixel[2] > 4), "{name}");
            assert!(!captured_backgrounds.contains(&background), "{name}");
            captured_backgrounds.push(background);
            if let Some(path) = std::env::var_os("OIF_SKY_TEST_IMAGE") {
                rgba.save(std::path::Path::new(&path).with_file_name(format!("{name}.png")))
                    .unwrap();
            }
        }

        // 改为半透明前景后再关闭天空，直接检查原先漏绘制的背景像素。
        {
            let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            let mut material = materials.get_mut(&material).unwrap();
            material.base_color = Color::srgb(1.0, 0.0, 0.5).with_alpha(0.5);
            material.alpha_mode = AlphaMode::Blend;
        }
        // 关闭色调映射，避免其跨通道调色干扰黑色背景的像素断言。
        app.world_mut().entity_mut(camera).insert(Tonemapping::None);
        app.world_mut().entity_mut(camera).remove::<ProceduralSky>();
        app.update();
        let render = app.sub_app_mut(RenderApp);
        let world = render.world_mut();
        let mut skies = world.query::<&ProceduralSky>();
        assert_eq!(skies.iter(world).count(), 0);
        let mut indices = world.query::<&DynamicUniformIndex<ProceduralSky>>();
        assert_eq!(indices.iter(world).count(), 0, "stale sky GPU index");
        let rgba = capture_image(&mut app, &image)
            .try_into_dynamic()
            .unwrap()
            .to_rgba8();
        let (width, height) = rgba.dimensions();
        let corner = rgba.get_pixel(width / 4, height / 4);
        assert!(
            corner.0[..3].iter().all(|&c| c <= 1),
            "sky still visible: {corner:?}"
        );
        let center = rgba.get_pixel(width / 2, height / 2);
        assert!(
            center[0] > 10 && center[2] > 10,
            "transparent foreground missing: {center:?}"
        );
        assert!(
            center[1] <= 1,
            "sky visible through transparent foreground: {center:?}"
        );
    }
}
