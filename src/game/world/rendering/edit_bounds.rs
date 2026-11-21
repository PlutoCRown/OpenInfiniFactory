//! 用游玩相机的主颜色与深度附件绘制编辑框，顶点完全由格子边界生成。

use bevy::core_pipeline::{
    Core3dSystems,
    core_3d::{CORE_3D_DEPTH_FORMAT, main_transparent_pass_3d},
    schedule::Core3d,
};
use bevy::prelude::*;
use bevy::render::{
    RenderApp, RenderStartup,
    extract_component::{
        ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
        UniformComponentPlugin,
    },
    render_resource::{binding_types::uniform_buffer, *},
    renderer::{RenderContext, ViewQuery},
    view::{ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms},
};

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

/// 只在带有编辑框的相机主通道注册绘制。
pub(super) struct EditBoundsPlugin;

impl Plugin for EditBoundsPlugin {
    /// 提取边界参数，在场景透明物体绘制完毕后叠加提示。
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<EditBoundsOverlay>::default(),
            UniformComponentPlugin::<EditBoundsOverlay>::default(),
        ));
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .add_systems(RenderStartup, prepare_pipeline)
                .add_systems(
                    Core3d,
                    draw_bounds
                        .in_set(Core3dSystems::MainPass)
                        .after(main_transparent_pass_3d),
                );
        }
    }
}

/// 所有尺寸和颜色共用同一条无顶点缓冲区的绘制管线。
#[derive(Resource)]
struct BoundsPipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

/// 采用与游玩相机一致的 HDR 格式，读取场景深度并保留共面叠层的偏移。
fn prepare_pipeline(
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
    let id = pipelines.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("edit_bounds".into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: shader.clone(),
            ..default()
        },
        fragment: Some(FragmentState {
            shader,
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: Some(BlendState::ALPHA_BLENDING),
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        primitive: PrimitiveState {
            cull_mode: None,
            ..default()
        },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: default(),
            bias: DepthBiasState {
                constant: super::depth_bias::OVERLAY as i32,
                ..default()
            },
        }),
        ..default()
    });
    commands.insert_resource(BoundsPipeline { layout, id });
}

/// 一次绘制六个面，阴影和几何预通道都不执行这次绘制。
fn draw_bounds(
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
    pipeline: Res<BoundsPipeline>,
    pipelines: Res<PipelineCache>,
    views: Res<ViewUniforms>,
    bounds: Res<ComponentUniforms<EditBoundsOverlay>>,
    mut ctx: RenderContext,
) {
    let (Some(compiled), Some(view_binding), Some(bounds_binding)) = (
        pipelines.get_render_pipeline(pipeline.id),
        views.uniforms.binding(),
        bounds.uniforms().binding(),
    ) else {
        return;
    };
    let (target, depth, view_offset, bounds_index, overlay) = view.into_inner();
    let group = ctx.render_device().create_bind_group(
        "edit_bounds_bindings",
        &pipelines.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((view_binding, bounds_binding)),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("edit_bounds"),
            color_attachments: &[Some(target.get_color_attachment())],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_pipeline(compiled);
    pass.set_bind_group(0, &group, &[view_offset.offset, bounds_index.index()]);
    pass.draw(0..36, 0..1 + u32::from(overlay.boxes[1].opacity > 0.0));
}
