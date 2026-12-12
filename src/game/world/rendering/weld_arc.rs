//! 用共享的光带材质显示焊机和焊点之间的连续电弧。

use bevy::camera::primitives::Aabb;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
    SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;

/// 注册焊点与焊机共用的电弧材质。
pub(super) struct WeldArcPlugin;

impl Plugin for WeldArcPlugin {
    /// 所有光带使用同一个默认句柄，动画相位在 GPU 上按位置生成。
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<WeldArcMaterial>::default());
        app.world_mut()
            .resource_mut::<Assets<WeldArcMaterial>>()
            .insert(&Handle::default(), WeldArcMaterial {})
            .expect("the default material handle is a UUID");
    }
}

/// 电弧材质绘制连续的白芯、暖黄光晕和偶发的火星。
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct WeldArcMaterial {}

impl Material for WeldArcMaterial {
    /// 将绘制区域转向相机，并投影焊点的局部坐标轴。
    fn vertex_shader() -> ShaderRef {
        "shaders/weld_arc.wesl".into()
    }

    /// 沿光带横截面绘制亮芯和逐渐消散的光晕。
    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    /// 光带在透明阶段绘制，着色器直接输出发光颜色。
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    /// 逐通道取最大值，让相邻半段的圆头和光晕重合时不重复增亮。
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = &mut descriptor.fragment
            && let Some(Some(target)) = fragment.targets.first_mut()
        {
            target.blend = Some(BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::One,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Max,
                },
                alpha: BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
            });
        }
        Ok(())
    }

    /// 光带不写入几何预通道。
    fn enable_prepass() -> bool {
        false
    }

    /// 电弧不产生实体阴影。
    fn enable_shadows() -> bool {
        false
    }
}

/// 从格心到相邻格的公共面各画半格，包围盒覆盖光晕和向外溅出的火星。
pub(super) fn segment(mesh: Handle<Mesh>, local_offset: IVec3) -> impl Bundle {
    let axis = local_offset.as_vec3();
    let extent = Vec3::new(0.43, 0.18, 0.18);
    (
        Mesh3d(mesh),
        MeshMaterial3d::<WeldArcMaterial>::default(),
        Transform::from_translation(axis * 0.25)
            .with_rotation(Quat::from_rotation_arc(Vec3::X, axis)),
        Aabb::from_min_max(-extent, extent),
        NotShadowCaster,
    )
}
