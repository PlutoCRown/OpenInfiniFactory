//! MC 风格传送门：半透明紫红立方体 + 中心螺旋流动；传送成功时自发光闪一下

use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use std::collections::HashSet;

/// 待闪烁的传送口格（表现层写入，本插件消费）
#[derive(Resource, Default)]
pub struct PortalFlashQueue {
    pub positions: HashSet<IVec3>,
}

/// 与 WGSL `PortalUniform` 对齐
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct PortalUniform {
    pub base_color: Vec4,
    pub flow_color: Vec4,
    /// x: 转速；y: 径向密度；z: 臂数；w: 闪烁
    pub params: Vec4,
}

/// 半透明螺旋传送门
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct PortalMaterial {
    #[uniform(0)]
    pub uniform: PortalUniform,
}

/// 传送门视觉实体（pos 用于定位闪烁）
#[derive(Component, Clone, Copy, Debug)]
pub struct TeleportPortalVisual {
    pub pos: IVec3,
}

/// 默认深紫传送门色（比先前更深、螺旋更疏）
pub fn default_portal_material() -> PortalMaterial {
    PortalMaterial {
        uniform: PortalUniform {
            base_color: Vec4::new(0.22, 0.02, 0.42, 0.62),
            flow_color: Vec4::new(0.55, 0.12, 0.85, 0.95),
            // 转速 / 径向密度（疏） / 螺旋臂数 / 闪烁
            params: Vec4::new(0.55, 2.2, 2.0, 0.0),
        },
    }
}

/// 新门先取得独立材质，再与已有门一起采样当帧闪光，未闪烁的材质不写回。
pub(super) fn update_portal_flashes(
    time: Res<Time>,
    mut queue: ResMut<PortalFlashQueue>,
    assets: Option<Res<crate::game::world::render_assets::WorldRenderAssets>>,
    mut portals: Query<(
        Ref<TeleportPortalVisual>,
        &mut MeshMaterial3d<PortalMaterial>,
    )>,
    mut materials: ResMut<Assets<PortalMaterial>>,
) {
    let step = time.delta_secs() * 2.8;
    for (visual, mut handle) in &mut portals {
        if visual.is_added()
            && let Some(assets) = &assets
            && handle.id() == assets.portal_material_handle().id()
            && let Some(template) = materials.get(&handle.0).cloned()
        {
            handle.0 = materials.add(template);
        }
        let flash = if queue.positions.contains(&visual.pos) {
            1.0
        } else if let Some(material) = materials.get(&handle.0) {
            material.uniform.params.w
        } else {
            continue;
        };
        if flash > 0.0
            && let Some(mut material) = materials.get_mut(&handle.0)
        {
            material.uniform.params.w = (flash - step).max(0.0);
        }
    }
    queue.positions.clear();
}
