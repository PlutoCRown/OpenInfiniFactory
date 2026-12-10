//! 滚筒工作面的独立图案 UV 与复用材质，织物法线继续使用原图集。

use bevy::mesh::{UvChannel, VertexAttributeValues};
use bevy::prelude::*;

use super::{FactoryVisual, PaintMaterials};

/// 给滚筒保留图集 UV1，并为所有可选图案建立共享的受光织物材质。
pub(super) fn load_pattern_materials(
    roller: Option<&mut FactoryVisual>,
    paints: &PaintMaterials,
    materials: &mut Assets<StandardMaterial>,
    meshes: &mut Assets<Mesh>,
) -> PaintMaterials {
    let Some(FactoryVisual::Static { parts, .. }) = roller else {
        return PaintMaterials::new();
    };
    let Some(surface) = parts
        .iter_mut()
        .find(|part| part.group.as_deref() == Some("Part_Brush"))
    else {
        return PaintMaterials::new();
    };
    // 只为刷面复制两份图集材质，机壳仍沿用 GLB 的原始 UV。
    let Some(mut source) = materials.get(&surface.material).cloned() else {
        return PaintMaterials::new();
    };
    if let Some(mut mesh) = meshes.get_mut(&surface.mesh) {
        prepare_pattern_uvs(&mut mesh);
    }
    use_atlas_uv1(&mut source);
    surface.material = materials.add(source.clone());
    if let Some(mut preview) = materials.get(&surface.preview_material).cloned() {
        use_atlas_uv1(&mut preview);
        surface.preview_material = materials.add(preview);
    }
    source.base_color_channel = UvChannel::Uv0;
    paints
        .iter()
        .filter_map(|(&paint, handle)| {
            let color = materials.get(handle)?;
            let pattern = StandardMaterial {
                base_color: color.base_color,
                base_color_texture: color.base_color_texture.clone(),
                ..source.clone()
            };
            Some((paint, materials.add(pattern)))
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
