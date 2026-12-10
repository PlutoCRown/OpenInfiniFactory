//! 共面叠层用的 `depth_bias` 约定（详见 `docs/spec/depth_bias.md`）
//!
//! 普通方块本体为隐式 `0`（`StandardMaterial` 默认），此处只列需显式写入的档位。
//!
//! Bevy 会把该值 `(as i32)` 写入 `wgpu::DepthBiasState::constant`（深度纹素单位），
//! 同时半透明排序用 `distance + depth`。`1`/`2` 在 GPU 上几乎看不出，需用百～千量级。

use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::AlphaMode;
use bevy::render::render_resource::{RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

/// 验收器游玩态目标材料虚影（画在本体「后面」一侧，避免压过真材料）
pub const GOAL_GHOST: f32 = -1000.0;
/// 谜题系统壳（生成器/验收器等满格立方体）：压过邻接工厂/材料共面，替代旧 1.05 放大
pub const SYSTEM_SHELL: f32 = 500.0;
/// 安卓上避免系统外壳与同格材料共面的显示缩放。
#[cfg(target_os = "android")]
pub const SYSTEM_SHELL_SCALE: f32 = 1.004;

/// 传送门半透明立方体（满格 1×1×1，靠 bias 抗共面，勿再缩小 mesh）
pub const PORTAL: f32 = 1000.0;

/// 滚刷漆等零厚度面贴片（灯面板用默认 0，勿套此档）
pub const PAINT: f32 = 1000.0;

/// 瞄准面高亮、选区/删除框、结构悬停线框等编辑叠层
pub const OVERLAY: f32 = 2000.0;

/// Bevy `GizmoConfig::depth_bias` 取值在 `[-1, 1]`：越负越靠前。
/// 结构悬停线框对应叠层语义（等同 [`OVERLAY`]），用略负值压过方块避免 z-fight。
pub const GIZMO_OVERLAY: f32 = -0.0001;

/// 传送门与验收器只绘制表面，共用深度排序和 GPU 偏移规则。
macro_rules! overlay_material {
    ($ty:ty, $shader:literal, $bias:ident, $opaque:expr) => {
        impl Material for $ty {
            /// 使用该叠层自己的片元着色器。
            fn fragment_shader() -> ShaderRef {
                $shader.into()
            }

            /// Android 验收器改用不透明合成，避免部分设备整块丢弃。
            fn alpha_mode(&self) -> AlphaMode {
                if $opaque {
                    AlphaMode::Opaque
                } else {
                    AlphaMode::Blend
                }
            }

            /// 指定半透明排序偏移。
            fn depth_bias(&self) -> f32 {
                $bias
            }

            /// 叠层不参与预通道。
            fn enable_prepass() -> bool {
                false
            }

            /// 叠层不投射阴影。
            fn enable_shadows() -> bool {
                false
            }

            /// 关闭深度写入，只有透明合成才需要额外写入硬件偏移。
            fn specialize(
                _pipeline: &MaterialPipeline,
                descriptor: &mut RenderPipelineDescriptor,
                _layout: &MeshVertexBufferLayoutRef,
                _key: MaterialPipelineKey<Self>,
            ) -> Result<(), SpecializedMeshPipelineError> {
                if let Some(depth) = &mut descriptor.depth_stencil {
                    depth.depth_write_enabled = Some(false);
                    if !$opaque {
                        depth.bias.constant = $bias as i32;
                    }
                }
                Ok(())
            }
        }
    };
}

// 所有平台的传送门都混合显示。
overlay_material!(
    super::PortalMaterial,
    "shaders/portal_material.wesl",
    PORTAL,
    false
);
// 验收器在安卓使用不透明回退，仍保留扫光着色器。
overlay_material!(
    super::GoalGhostMaterial,
    "shaders/goal_ghost_material.wesl",
    GOAL_GHOST,
    cfg!(target_os = "android")
);
