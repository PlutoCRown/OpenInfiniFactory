//! 滚筒工作面的独立图案 UV 与复用材质，织物法线继续使用原图集。

use std::collections::HashMap;

use bevy::mesh::{UvChannel, VertexAttributeValues};
use bevy::prelude::*;

use super::FactoryVisual;
use crate::game::blocks::{BlockKind, PaintMaterialId};

/// 给滚筒保留图集 UV1，并为所有可选图案建立共享的受光织物材质。
pub(super) fn load_pattern_materials(
    models: &mut HashMap<BlockKind, FactoryVisual>,
    paints: &HashMap<PaintMaterialId, Handle<StandardMaterial>>,
    materials: &mut Assets<StandardMaterial>,
    meshes: &mut Assets<Mesh>,
) -> HashMap<PaintMaterialId, Handle<StandardMaterial>> {
    let Some(FactoryVisual::Static { parts, .. }) = models.get_mut(&BlockKind::Roller) else {
        return HashMap::new();
    };
    let Some(surface) = parts
        .iter_mut()
        .find(|part| part.group.as_deref() == Some("Part_Brush"))
    else {
        return HashMap::new();
    };
    let Some(source) = materials.get(&surface.material).cloned() else {
        return HashMap::new();
    };
    if let Some(mut mesh) = meshes.get_mut(&surface.mesh) {
        prepare_pattern_uvs(&mut mesh);
    }
    // 默认与放置预览仍显示原织物；克隆滚筒材质，避免改到同图集的机壳。
    for handle in [&mut surface.material, &mut surface.preview_material] {
        if let Some(mut material) = materials.get(&*handle).cloned() {
            use_atlas_uv1(&mut material);
            *handle = materials.add(material);
        }
    }
    paints
        .iter()
        .filter_map(|(&paint, handle)| {
            let paint_material = materials.get(handle)?;
            let mut material = source.clone();
            material.base_color = paint_material.base_color;
            material.base_color_texture = paint_material.base_color_texture.clone();
            use_atlas_uv1(&mut material);
            material.base_color_channel = UvChannel::Uv0;
            Some((paint, materials.add(material)))
        })
        .collect()
}

/// 原图集所有采样统一转到 UV1，保留织物的微表面响应。
fn use_atlas_uv1(material: &mut StandardMaterial) {
    material.base_color_channel = UvChannel::Uv1;
    material.normal_map_channel = UvChannel::Uv1;
    material.metallic_roughness_channel = UvChannel::Uv1;
    material.occlusion_channel = UvChannel::Uv1;
}

/// 圆柱横轴展开为图案 U，圆周展开为 V，原 UV 和切线留给织物 PBR。
fn prepare_pattern_uvs(mesh: &mut Mesh) {
    let Some(VertexAttributeValues::Float32x2(atlas)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        return;
    };
    let atlas = atlas.clone();
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    // 与 processing_design 的 fiber 图格（3×2，第 4 格）和共享 2.5px 留边一致。
    let gutter = 2.5 / 256.0;
    let inner = 1.0 - 2.0 * gutter;
    let pattern: Vec<[f32; 2]> = positions
        .iter()
        .zip(&atlas)
        .map(|(position, uv)| {
            let circumference = ((uv[0] * 3.0 - 1.0 - gutter) / inner).clamp(0.0, 1.0);
            [((0.31 - position[0]) / 0.62).clamp(0.0, 1.0), circumference]
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, atlas);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, pattern);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::scene_blocks::load_factory_glb;
    use crate::game::world::render_assets::FactoryPartHandles;

    /// 用最终 GLB 验证圆柱图案展开、原织物 UV、预览和机壳材质互不干扰。
    #[test]
    fn roller_pattern_uvs_preserve_fabric_and_body_materials() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/factory_blocks/roller/model.glb");
        let mut meshes = Assets::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let mut images = Assets::default();
        let raw = load_factory_glb(&path, &mut meshes, &mut materials, &mut images).unwrap();
        let parts: Vec<_> = raw
            .into_iter()
            .map(|part| FactoryPartHandles {
                mesh: part.mesh,
                preview_material: part.material.clone(),
                material: part.material,
                group: part.group,
            })
            .collect();
        let surface = parts
            .iter()
            .find(|part| part.group.as_deref() == Some("Part_Brush"))
            .unwrap();
        let VertexAttributeValues::Float32x2(atlas) = meshes
            .get(&surface.mesh)
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_UV_0)
            .unwrap()
        else {
            panic!("滚筒必须包含图集 UV")
        };
        let atlas = atlas.clone();
        let brush_mesh = surface.mesh.clone();
        assert!(
            parts
                .iter()
                .any(|part| part.group.as_deref() == Some("Part_Axle"))
        );
        assert!(
            parts
                .iter()
                .any(|part| part.group.as_deref() == Some("Part_BrushEnds"))
        );
        let mut models = HashMap::from([(
            BlockKind::Roller,
            FactoryVisual::Static {
                parts,
                local_rotation: Quat::IDENTITY,
            },
        )]);
        let texture = images.add(Image::default());
        let paints = HashMap::from([(
            PaintMaterialId(0),
            materials.add(StandardMaterial {
                base_color_texture: Some(texture.clone()),
                unlit: true,
                ..default()
            }),
        )]);
        let patterns = load_pattern_materials(&mut models, &paints, &mut materials, &mut meshes);
        let mesh = meshes.get(&brush_mesh).unwrap();
        let Some(VertexAttributeValues::Float32x2(preserved)) =
            mesh.attribute(Mesh::ATTRIBUTE_UV_1)
        else {
            panic!("原 UV 未保留")
        };
        assert_eq!(preserved, &atlas);
        let Some(VertexAttributeValues::Float32x2(pattern)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("图案 UV 未生成")
        };
        for axis in 0..2 {
            assert!(pattern.iter().all(|uv| (0.0..=1.0).contains(&uv[axis])));
            assert!(pattern.iter().any(|uv| uv[axis].abs() < 1e-5));
            assert!(pattern.iter().any(|uv| (uv[axis] - 1.0).abs() < 1e-5));
        }
        let material = materials.get(&patterns[&PaintMaterialId(0)]).unwrap();
        assert_eq!(material.base_color_texture.as_ref(), Some(&texture));
        assert!(!material.unlit);
        assert_eq!(material.base_color_channel, UvChannel::Uv0);
        assert_eq!(material.normal_map_channel, UvChannel::Uv1);
        assert_eq!(material.metallic_roughness_channel, UvChannel::Uv1);
        let FactoryVisual::Static { parts, .. } = &models[&BlockKind::Roller] else {
            unreachable!()
        };
        for part in parts {
            let expected = if part.group.as_deref() == Some("Part_Brush") {
                UvChannel::Uv1
            } else {
                UvChannel::Uv0
            };
            assert_eq!(
                materials.get(&part.material).unwrap().base_color_channel,
                expected
            );
            assert_eq!(
                materials
                    .get(&part.preview_material)
                    .unwrap()
                    .base_color_channel,
                expected
            );
        }
    }
}
