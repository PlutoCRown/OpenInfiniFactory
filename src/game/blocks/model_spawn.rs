//! 工厂零件、活动节点与电线模型共用的挂载流程。
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use oif_sim::world::direction::FACE_NORMALS;

use super::{BLOCK_SIZE, BlockId, BlockKind};
use crate::game::simulation::motion::PusherMotion;
use crate::game::world::animation::{
    AnimatedPusher, LifterDiskGlow, ScrollingConveyorBelt, SpinningDrillHead,
};
use crate::game::world::render_assets::{FactoryPartHandles, FactoryVisual, WorldRenderAssets};
use crate::game::world::rendering::JoiningBlock;
use crate::game::world::roller_animation::RollerPart;

/// 根据是否预览选择零件材质，为活动零件附加动画组件。
fn spawn_parts(
    parent: &mut ChildSpawnerCommands,
    parts: &[FactoryPartHandles],
    pose: Transform,
    preview: bool,
    mut decorate: impl FnMut(&mut EntityCommands, &FactoryPartHandles),
) {
    for part in parts {
        let material = if preview {
            &part.preview_material
        } else {
            &part.material
        };
        let mut child = parent.spawn((
            Mesh3d(part.mesh.clone()),
            MeshMaterial3d(material.clone()),
            pose,
        ));
        decorate(&mut child, part);
    }
}

/// 生成工厂 GLB，活动零件以独立节点承载自旋或伸缩。
pub fn spawn_model_parts(
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    kind: BlockKind,
    block_id: BlockId,
    pusher_animation: Option<PusherMotion>,
    duration: f32,
    icon: bool,
    preview: bool,
) {
    let Some(visual) = assets.factory_visual(kind) else {
        return;
    };
    let live = !preview && !icon;
    let spawn = |parent: &mut ChildSpawnerCommands, parts: &[FactoryPartHandles], pose| {
        spawn_parts(parent, parts, pose, preview, |child, part| {
            if icon {
                return;
            }
            if kind.is_transparent() {
                child.insert(JoiningBlock { kind, preview });
            }
            if kind == BlockKind::Drill {
                child.insert(NotShadowCaster);
            }
            if preview {
                return;
            }
            let group = part.group.as_deref().unwrap_or_default();
            if group == "Part_Belt" {
                child.insert(ScrollingConveyorBelt);
            }
            if block_id.is_none() {
                return;
            }
            match (kind, group) {
                (
                    BlockKind::Roller,
                    "Part_Signal" | "Part_Axle" | "Part_Brush" | "Part_BrushEnds",
                ) => {
                    child.insert(RollerPart {
                        block_id,
                        rotates: matches!(group, "Part_Brush" | "Part_BrushEnds"),
                        patterned: group == "Part_Brush",
                    });
                }
                (BlockKind::Lifter, "Part_Disk") => {
                    child.insert(LifterDiskGlow {
                        block_id,
                        idle: part.material.clone(),
                        lit: assets.lifter_disk_lit_material.clone(),
                    });
                }
                _ => {}
            }
        })
    };
    let (body, moving) = match visual {
        FactoryVisual::Static {
            parts,
            local_rotation,
        } => {
            return spawn(parent, parts, Transform::from_rotation(*local_rotation));
        }
        FactoryVisual::Wire { .. } => return,
        FactoryVisual::Drill { body, head } => (body, [None, Some((head, 0.0))]),
        FactoryVisual::Pusher { body, stage, head } => {
            (body, [Some((stage, 0.5)), Some((head, 1.0))])
        }
    };
    spawn(parent, body, default());
    for (parts, factor) in moving.into_iter().flatten() {
        let extension = pusher_animation.map_or(0.0, |a| a.from_extension * factor);
        let mut root = parent.spawn((
            Transform::from_translation(Vec3::NEG_Z * extension),
            Visibility::default(),
        ));
        if kind == BlockKind::Drill {
            if live {
                root.insert(SpinningDrillHead);
            }
        } else if let Some(animation) =
            pusher_animation.filter(|a| duration > 0.0 && a.from_extension != a.to_extension)
        {
            root.insert(AnimatedPusher::linear(
                PusherMotion {
                    from_extension: extension,
                    to_extension: animation.to_extension * factor,
                },
                duration,
                0.0,
            ));
        }
        root.with_children(|parent| spawn(parent, parts, default()));
    }
    // 钻头阴影由静止的立方体与低面数圆锥投射，避免随钻头旋转而抖动。
    if live && kind == BlockKind::Drill {
        let cone = Transform::from_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2))
            .with_translation(Vec3::NEG_Z * BLOCK_SIZE);
        for (mesh, pose) in [
            (assets.block.clone(), Transform::default()),
            (assets.shadow_proxy_drill_cone.clone(), cone),
        ] {
            parent.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(assets.shadow_proxy_material.clone()),
                pose,
            ));
        }
    }
}

/// 按连通面挂载电线臂与通电条，灯板侧沿法线缩短。
pub fn spawn_factory_wire_arm(
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    face: usize,
    preview: bool,
    powered: bool,
    shorten_for_panel: bool,
) {
    let Some(FactoryVisual::Wire { faces, power, .. }) = assets.factory_visual(BlockKind::Wire)
    else {
        return;
    };
    let axis = FACE_NORMALS[face].as_vec3().abs();
    let scale = if shorten_for_panel {
        Vec3::ONE - axis * 0.2
    } else {
        Vec3::ONE
    };
    let pose = Transform::from_scale(scale);
    spawn_parts(parent, &faces[face], pose, preview, |_, _| {});
    if powered {
        spawn_parts(parent, &power[face], pose, false, |_, _| {});
    }
}

/// 电线中心核填补拐角接缝。
pub fn spawn_factory_wire_core(
    parent: &mut ChildSpawnerCommands,
    assets: &WorldRenderAssets,
    preview: bool,
) {
    if let Some(FactoryVisual::Wire { core, .. }) = assets.factory_visual(BlockKind::Wire) {
        spawn_parts(parent, core, default(), preview, |_, _| {});
    }
}
