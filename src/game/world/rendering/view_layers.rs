//! 程序化天空和编辑框共享主通道的 HDR 颜色、深度及动态参数绑定。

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
    render_phase::TrackedRenderPass,
    render_resource::{
        binding_types::{sampler, texture_2d, uniform_buffer},
        *,
    },
    renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
    view::{ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms},
};

use super::lighting::resolved_sun_direction;
use crate::shared::save::PuzzleLighting;

use crate::game::state::SelectionBounds;

/// 单个编辑框的格子范围、线性 RGB 颜色与整体不透明度。
#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
pub(crate) struct EditBounds {
    min: Vec3,
    opacity: f32,
    size: Vec3,
    tint: Vec3,
}

impl EditBounds {
    /// 普通选区使用青色。
    pub(crate) const SELECTION_COLOR: Vec3 = Vec3::new(0.305, 0.644, 0.610);
    /// 删除范围和无法放置的选区使用红色。
    pub(crate) const DELETE_COLOR: Vec3 = Vec3::new(1.0, 0.013, 0.007);
    /// 配置复制来源使用绿色。
    pub(crate) const COPY_COLOR: Vec3 = Vec3::new(0.045, 0.80, 0.14);

    /// 将包含末格的范围换算为统一绘制的长方体边界。
    pub(crate) fn new(bounds: SelectionBounds, tint: Vec3, opacity: f32) -> Self {
        Self {
            min: bounds.min.as_vec3(),
            size: (bounds.max - bounds.min + IVec3::ONE).as_vec3(),
            tint,
            opacity,
        }
    }
}

/// 游玩相机可同时绘制编辑范围和配置来源框。
#[derive(Component, Clone, Copy, PartialEq, ExtractComponent, ShaderType)]
#[extract_app(RenderApp)]
#[extract_component_sync_target((Self, DynamicUniformIndex<EditBoundsOverlay>))]
pub(crate) struct EditBoundsOverlay {
    boxes: [EditBounds; 2],
}

impl EditBoundsOverlay {
    /// 连续排列可见的框，空闲时卸下相机叠层。
    pub(crate) fn new(edit: Option<EditBounds>, copy: Option<EditBounds>) -> Option<Self> {
        let mut visible = [edit, copy].into_iter().flatten();
        Some(Self {
            boxes: [visible.next()?, visible.next().unwrap_or_default()],
        })
    }
}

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

/// 编辑框叠加渲染管线（透明混合、双面、共面偏移）。
#[derive(Resource)]
struct EditBoundsPipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

/// 程序化天空背景渲染管线（全屏三角形 + 周期天气噪声）。
#[derive(Resource)]
struct SkyPipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
    weather: TextureView,
    sampler: Sampler,
}

/// 在透明物体之前绘制天空，之后再叠加编辑框。
pub(super) struct ViewLayersPlugin;

impl Plugin for ViewLayersPlugin {
    /// 提取两类视图参数并在渲染子应用中安装对应的绘制顺序。
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<EditBoundsOverlay>::default(),
            UniformComponentPlugin::<EditBoundsOverlay>::default(),
            ExtractComponentPlugin::<ProceduralSky>::default(),
            UniformComponentPlugin::<ProceduralSky>::default(),
        ))
        .add_systems(PostUpdate, advance_sky_time);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(
                RenderStartup,
                (prepare_edit_bounds_pipeline, prepare_sky_pipeline),
            )
            .add_systems(
                Core3d,
                (
                    draw_procedural_sky
                        .after(main_opaque_pass_3d)
                        .before(bevy::pbr::main_transmissive_pass_3d)
                        .before(main_transparent_pass_3d),
                    draw_edit_bounds.after(main_transparent_pass_3d),
                )
                    .in_set(Core3dSystems::MainPass),
            );
    }
}

/// 云层时间与相机的绘制次数无关。
fn advance_sky_time(time: Res<Time>, mut skies: Query<&mut ProceduralSky>) {
    for mut sky in &mut skies {
        sky.time = time.elapsed_secs_wrapped();
    }
}

/// 一次性生成周期天气噪声，供云层和星空预设采样。
fn weather_texture(device: &RenderDevice, queue: &RenderQueue) -> TextureView {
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
    device
        .create_texture_with_data(
            queue,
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
        .create_view(&default())
}

/// 共用主视图只读深度管线构造，编辑框额外启用双面混合与共面偏移。
fn compile_layer_pipeline(
    pipelines: &PipelineCache,
    label: &'static str,
    layout: &BindGroupLayoutDescriptor,
    vertex: VertexState,
    shader: Handle<Shader>,
    overlay: bool,
) -> CachedRenderPipelineId {
    pipelines.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some(label.into()),
        layout: vec![layout.clone()],
        vertex,
        fragment: Some(FragmentState {
            shader,
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: overlay.then_some(BlendState::ALPHA_BLENDING),
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        primitive: if overlay {
            PrimitiveState {
                cull_mode: None,
                ..default()
            }
        } else {
            default()
        },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: default(),
            bias: DepthBiasState {
                constant: if overlay {
                    super::depth_bias::OVERLAY as i32
                } else {
                    0
                },
                ..default()
            },
        }),
        ..default()
    })
}

/// 注册编辑框渲染管线。
fn prepare_edit_bounds_pipeline(
    mut commands: Commands,
    assets: Res<AssetServer>,
    pipelines: Res<PipelineCache>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "edit_bounds_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::VERTEX_FRAGMENT,
            (
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer::<EditBoundsOverlay>(true),
            ),
        ),
    );
    let shader = assets.load("shaders/edit_bounds.wesl");
    let vertex = VertexState {
        shader: shader.clone(),
        ..default()
    };
    let id = compile_layer_pipeline(&pipelines, "edit_bounds", &layout, vertex, shader, true);
    commands.insert_resource(EditBoundsPipeline { layout, id });
}

/// 注册程序化天空管线并预生成周期天气纹理。
fn prepare_sky_pipeline(
    mut commands: Commands,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    pipelines: Res<PipelineCache>,
) {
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
    let sampler = device.create_sampler(&SamplerDescriptor {
        address_mode_u: AddressMode::Repeat,
        address_mode_v: AddressMode::Repeat,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    let id = compile_layer_pipeline(
        &pipelines,
        "sky_background",
        &layout,
        fullscreen.to_vertex_state(),
        assets.load("shaders/sky_material.wesl"),
        false,
    );
    commands.insert_resource(SkyPipeline {
        layout,
        id,
        weather: weather_texture(&device, &queue),
        sampler,
    });
}

/// 启动与主场景共享 HDR 颜色与深度附件的渲染通道。
fn begin_layer_pass<'a>(
    ctx: &'a mut RenderContext,
    label: &'static str,
    target: &'a ViewTarget,
    depth: &'a ViewDepthStencilTexture,
    compiled: &'a RenderPipeline,
    group: &'a BindGroup,
    offsets: &[u32],
) -> TrackedRenderPass<'a> {
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(compiled);
    pass.set_bind_group(0, group, offsets);
    pass
}

/// 绘制程序化天空背景。
fn draw_procedural_sky(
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
    uniforms: Res<ComponentUniforms<ProceduralSky>>,
    mut ctx: RenderContext,
) {
    let (Some(compiled), Some(view_binding), Some(sky_binding)) = (
        pipelines.get_render_pipeline(pipeline.id),
        views.uniforms.binding(),
        uniforms.uniforms().binding(),
    ) else {
        return;
    };
    let (target, depth, view_offset, sky_index) = view.into_inner();
    let layout = pipelines.get_bind_group_layout(&pipeline.layout);
    let group = ctx.render_device().create_bind_group(
        "sky_background",
        &layout,
        &BindGroupEntries::sequential((
            view_binding,
            sky_binding,
            &pipeline.weather,
            &pipeline.sampler,
        )),
    );
    let mut pass = begin_layer_pass(
        &mut ctx,
        "sky_background",
        target,
        depth,
        compiled,
        &group,
        &[view_offset.offset, sky_index.index()],
    );
    pass.draw(0..3, 0..1);
}

/// 绘制编辑选区与复制来源半透明框。
fn draw_edit_bounds(
    view: ViewQuery<
        (
            &ViewTarget,
            &ViewDepthStencilTexture,
            &ViewUniformOffset,
            &DynamicUniformIndex<EditBoundsOverlay>,
            &EditBoundsOverlay,
        ),
        With<EditBoundsOverlay>,
    >,
    pipeline: Res<EditBoundsPipeline>,
    pipelines: Res<PipelineCache>,
    views: Res<ViewUniforms>,
    uniforms: Res<ComponentUniforms<EditBoundsOverlay>>,
    mut ctx: RenderContext,
) {
    let (Some(compiled), Some(view_binding), Some(bounds_binding)) = (
        pipelines.get_render_pipeline(pipeline.id),
        views.uniforms.binding(),
        uniforms.uniforms().binding(),
    ) else {
        return;
    };
    let (target, depth, view_offset, bounds_index, overlay) = view.into_inner();
    let layout = pipelines.get_bind_group_layout(&pipeline.layout);
    let group = ctx.render_device().create_bind_group(
        "edit_bounds",
        &layout,
        &BindGroupEntries::sequential((view_binding, bounds_binding)),
    );
    let instances = 1 + u32::from(overlay.boxes[1].opacity > 0.0);
    let mut pass = begin_layer_pass(
        &mut ctx,
        "edit_bounds",
        target,
        depth,
        compiled,
        &group,
        &[view_offset.offset, bounds_index.index()],
    );
    pass.draw(0..36, 0..instances);
}
