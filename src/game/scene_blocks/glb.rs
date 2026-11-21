//! 同步解析场景方块 model.glb / collision.glb，以及工厂多零件 model.glb

use std::collections::HashMap;
use std::path::Path;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// 从 model.glb 解出并已写入 Assets 的外观句柄
pub struct SceneGltfHandles {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    /// 六面立方体 24 顶点 UV（供世界 AO 网格复用）；非立方体则为 None
    pub face_uvs: Option<[[f32; 2]; 24]>,
}

/// 工厂 GLB 单个 primitive 零件（可带节点分组名）
pub struct FactoryGltfPart {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    /// 来自 glTF 节点名，如 Body / Stage / Head / PosX
    pub group: Option<String>,
}

/// 同步加载 `model.glb` 并注册到 Assets
pub fn load_scene_glb(
    path: &Path,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> Result<SceneGltfHandles, String> {
    let bytes = crate::shared::asset_io::read_bytes(path)?;
    let (document, buffers, gltf_images) =
        gltf::import_slice(&bytes).map_err(|e| format!("import {}: {e}", path.display()))?;

    let primitive = document
        .meshes()
        .next()
        .and_then(|mesh| mesh.primitives().next())
        .ok_or_else(|| format!("{}: no mesh primitive", path.display()))?;

    let reader = primitive.reader(|buffer| Some(buffers.get(buffer.index())?.0.as_slice()));

    let positions: Vec<[f32; 3]> = reader
        .read_positions()
        .ok_or_else(|| format!("{}: missing POSITION", path.display()))?
        .collect();
    let normals: Vec<[f32; 3]> = reader
        .read_normals()
        .map(|iter| iter.collect())
        .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
    let uvs: Vec<[f32; 2]> = reader
        .read_tex_coords(0)
        .map(|iter| iter.into_f32().collect())
        .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
    let indices: Vec<u32> = match reader.read_indices() {
        Some(iter) => iter.into_u32().collect(),
        None => (0..positions.len() as u32).collect(),
    };

    if positions.len() != normals.len() || positions.len() != uvs.len() {
        return Err(format!(
            "{}: attribute length mismatch (pos={} nor={} uv={})",
            path.display(),
            positions.len(),
            normals.len(),
            uvs.len()
        ));
    }

    let face_uvs = <[[f32; 2]; 24]>::try_from(uvs.as_slice()).ok();

    let gltf_material = primitive.material();
    let has_normal = gltf_material.normal_texture().is_some();

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_indices(Indices::U32(indices))
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    if has_normal {
        let _ = mesh.generate_tangents();
    }

    let face_uvs = face_uvs.filter(|_| crate::game::world::rendering::has_unit_cube_faces(&mesh));
    let material = standard_material_from_gltf(&gltf_material, &gltf_images, images);

    Ok(SceneGltfHandles {
        mesh: meshes.add(mesh),
        material: materials.add(material),
        face_uvs,
    })
}

/// 同步加载工厂 `model.glb`：全部 mesh×primitive，按节点名分组
pub fn load_factory_glb(
    path: &Path,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> Result<Vec<FactoryGltfPart>, String> {
    let bytes = crate::shared::asset_io::read_bytes(path)?;
    let (document, buffers, gltf_images) =
        gltf::import_slice(&bytes).map_err(|e| format!("import {}: {e}", path.display()))?;

    // mesh 索引 → 引用该 mesh 的节点名（取第一个）
    let mut mesh_group: HashMap<usize, String> = HashMap::new();
    for node in document.nodes() {
        if let Some(mesh) = node.mesh() {
            mesh_group
                .entry(mesh.index())
                .or_insert_with(|| node.name().unwrap_or("").to_string());
        }
    }

    let mut material_cache: HashMap<usize, Handle<StandardMaterial>> = HashMap::new();
    let mut parts = Vec::new();

    for mesh in document.meshes() {
        let group = mesh_group.get(&mesh.index()).and_then(|name| {
            if name.is_empty() {
                None
            } else {
                Some(name.clone())
            }
        });
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|buffer| Some(buffers.get(buffer.index())?.0.as_slice()));
            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .ok_or_else(|| format!("{}: missing POSITION", path.display()))?
                .collect();
            if positions.is_empty() {
                continue;
            }
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|iter| iter.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|iter| iter.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
            let tangents: Option<Vec<[f32; 4]>> = reader
                .read_tangents()
                .map(|iter| iter.map(|t| [t[0], t[1], t[2], t[3]]).collect());
            let colors: Option<Vec<[f32; 4]>> = reader.read_colors(0).map(|iter| {
                iter.into_rgba_f32()
                    .map(|c| [c[0], c[1], c[2], c[3]])
                    .collect()
            });
            let indices: Vec<u32> = match reader.read_indices() {
                Some(iter) => iter.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            if positions.len() != normals.len() || positions.len() != uvs.len() {
                return Err(format!(
                    "{}: attribute length mismatch (pos={} nor={} uv={})",
                    path.display(),
                    positions.len(),
                    normals.len(),
                    uvs.len()
                ));
            }
            if let Some(ref colors) = colors {
                if colors.len() != positions.len() {
                    return Err(format!(
                        "{}: COLOR length mismatch (pos={} color={})",
                        path.display(),
                        positions.len(),
                        colors.len()
                    ));
                }
            }
            if let Some(ref tangents) = tangents {
                if tangents.len() != positions.len() {
                    return Err(format!(
                        "{}: TANGENT length mismatch (pos={} tan={})",
                        path.display(),
                        positions.len(),
                        tangents.len()
                    ));
                }
            }

            let mut bevy_mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_indices(Indices::U32(indices))
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
            if let Some(colors) = colors {
                bevy_mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
            }
            if let Some(tangents) = tangents {
                bevy_mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
            }

            let gltf_material = primitive.material();
            if gltf_material.normal_texture().is_some()
                && bevy_mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none()
            {
                let _ = bevy_mesh.generate_tangents();
            }
            let material_handle = match gltf_material.index() {
                Some(index) => {
                    if let Some(handle) = material_cache.get(&index) {
                        handle.clone()
                    } else {
                        let handle = materials.add(standard_material_from_gltf(
                            &gltf_material,
                            &gltf_images,
                            images,
                        ));
                        material_cache.insert(index, handle.clone());
                        handle
                    }
                }
                None => materials.add(standard_material_from_gltf(
                    &gltf_material,
                    &gltf_images,
                    images,
                )),
            };

            parts.push(FactoryGltfPart {
                mesh: meshes.add(bevy_mesh),
                material: material_handle,
                group: group.clone(),
            });
        }
    }

    if parts.is_empty() {
        return Err(format!("{}: no mesh primitive", path.display()));
    }
    Ok(parts)
}

/// 从 glTF 材质建 StandardMaterial（baseColor / normal / metallicRoughness / occlusion）
fn standard_material_from_gltf(
    gltf_material: &gltf::Material<'_>,
    gltf_images: &[gltf::image::Data],
    images: &mut Assets<Image>,
) -> StandardMaterial {
    let pbr = gltf_material.pbr_metallic_roughness();
    let factor = pbr.base_color_factor();
    // glTF 的底色系数已经在线性空间，只有颜色贴图需要在采样时解码 sRGB。
    let base_color = Color::linear_rgba(factor[0], factor[1], factor[2], factor[3]);
    #[cfg(target_os = "android")]
    let is_glass_material = gltf_material
        .name()
        .is_some_and(|name| name.eq_ignore_ascii_case("glass"));
    let base_color_texture = pbr.base_color_texture().and_then(|info| {
        let texture = info.texture();
        let image = gltf_images.get(texture.source().index())?;
        Some(images.add(bevy_image_from_gltf(image, &texture.sampler(), true)?))
    });
    // 法线 / ORM 必须线性色域，否则凹凸与金属度会偏
    let normal_map_texture = gltf_material.normal_texture().and_then(|info| {
        let texture = info.texture();
        let image = gltf_images.get(texture.source().index())?;
        Some(images.add(bevy_image_from_gltf(image, &texture.sampler(), false)?))
    });
    let metallic_roughness_texture = pbr.metallic_roughness_texture().and_then(|info| {
        let texture = info.texture();
        let image = gltf_images.get(texture.source().index())?;
        Some(images.add(bevy_image_from_gltf(image, &texture.sampler(), false)?))
    });
    let occlusion_texture = gltf_material.occlusion_texture().and_then(|info| {
        let texture = info.texture();
        let image = gltf_images.get(texture.source().index())?;
        Some(images.add(bevy_image_from_gltf(image, &texture.sampler(), false)?))
    });
    let alpha_mode = match gltf_material.alpha_mode() {
        gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
        gltf::material::AlphaMode::Mask => {
            AlphaMode::Mask(gltf_material.alpha_cutoff().unwrap_or(0.5))
        }
        gltf::material::AlphaMode::Blend => AlphaMode::Blend,
    };
    #[cfg(target_os = "android")]
    let alpha_mode = if is_glass_material {
        // 玻璃贴图包含半透明像素；Android 上改用不透明合成，避免透明批次整块不可见。
        AlphaMode::Opaque
    } else {
        alpha_mode
    };
    let cull_mode = if gltf_material.double_sided() {
        None
    } else {
        Some(bevy::render::render_resource::Face::Back)
    };
    let emissive = {
        let e = gltf_material.emissive_factor();
        LinearRgba::new(e[0], e[1], e[2], 1.0)
    };
    StandardMaterial {
        base_color,
        base_color_texture,
        normal_map_texture,
        metallic_roughness_texture,
        occlusion_texture,
        emissive,
        perceptual_roughness: pbr.roughness_factor(),
        metallic: pbr.metallic_factor(),
        // 非金属高光；金属主要靠 IBL，略提高以免整体发闷
        reflectance: 0.5,
        alpha_mode,
        cull_mode,
        ..default()
    }
}

/// 从 collision.glb 读出局部空间三角形（与 model 同坐标系，中心在原点）
pub fn load_collision_triangles(path: &Path) -> Result<Vec<[Vec3; 3]>, String> {
    let bytes = crate::shared::asset_io::read_bytes(path)?;
    let (document, buffers, _) =
        gltf::import_slice(&bytes).map_err(|e| format!("import {}: {e}", path.display()))?;

    let primitive = document
        .meshes()
        .next()
        .and_then(|mesh| mesh.primitives().next())
        .ok_or_else(|| format!("{}: no mesh primitive", path.display()))?;

    let reader = primitive.reader(|buffer| Some(buffers.get(buffer.index())?.0.as_slice()));
    let positions: Vec<[f32; 3]> = reader
        .read_positions()
        .ok_or_else(|| format!("{}: missing POSITION", path.display()))?
        .collect();
    let indices: Vec<u32> = match reader.read_indices() {
        Some(iter) => iter.into_u32().collect(),
        None => (0..positions.len() as u32).collect(),
    };
    if indices.len() % 3 != 0 {
        return Err(format!("{}: index count not multiple of 3", path.display()));
    }

    let mut tris = Vec::with_capacity(indices.len() / 3);
    for tri in indices.chunks_exact(3) {
        let a = positions[tri[0] as usize];
        let b = positions[tri[1] as usize];
        let c = positions[tri[2] as usize];
        tris.push([Vec3::from(a), Vec3::from(b), Vec3::from(c)]);
    }
    Ok(tris)
}

/// 按 glTF sampler 建 Bevy 贴图；`srgb` 为颜色贴图，法线等数据贴图用 false
fn bevy_image_from_gltf(
    image: &gltf::image::Data,
    sampler: &gltf::texture::Sampler<'_>,
    srgb: bool,
) -> Option<Image> {
    let rgba8 = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let (format, pixels) = match image.format {
        gltf::image::Format::R8G8B8A8 => (rgba8, image.pixels.clone()),
        gltf::image::Format::R8G8B8 => {
            let mut rgba = Vec::with_capacity(image.pixels.len() / 3 * 4);
            for chunk in image.pixels.chunks_exact(3) {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            (rgba8, rgba)
        }
        gltf::image::Format::R8 => (TextureFormat::R8Unorm, image.pixels.clone()),
        gltf::image::Format::R8G8 => (TextureFormat::Rg8Unorm, image.pixels.clone()),
        _ => return None,
    };

    let mut bevy_image = Image::new(
        Extent3d {
            width: image.width,
            height: image.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        format,
        RenderAssetUsages::default(),
    );
    bevy_image.sampler = ImageSampler::Descriptor(sampler_descriptor_from_gltf(sampler));
    super::mipmaps::build_mip_chain(&mut bevy_image);
    Some(bevy_image)
}

/// 保留 glTF 放大、缩小和环绕方式，旧方块贴图也可平滑切换 mip。
fn sampler_descriptor_from_gltf(sampler: &gltf::texture::Sampler<'_>) -> ImageSamplerDescriptor {
    use gltf::texture::{MagFilter, MinFilter, WrappingMode};

    let mag_filter = match sampler.mag_filter() {
        Some(MagFilter::Nearest) => ImageFilterMode::Nearest,
        Some(MagFilter::Linear) | None => ImageFilterMode::Linear,
    };
    let (min_filter, mipmap_filter) = match sampler.min_filter() {
        Some(MinFilter::Nearest) => (ImageFilterMode::Nearest, ImageFilterMode::Linear),
        Some(MinFilter::Linear) => (ImageFilterMode::Linear, ImageFilterMode::Linear),
        Some(MinFilter::NearestMipmapNearest) => {
            (ImageFilterMode::Nearest, ImageFilterMode::Nearest)
        }
        Some(MinFilter::LinearMipmapNearest) => (ImageFilterMode::Linear, ImageFilterMode::Nearest),
        Some(MinFilter::NearestMipmapLinear) => (ImageFilterMode::Nearest, ImageFilterMode::Linear),
        Some(MinFilter::LinearMipmapLinear) | None => {
            (ImageFilterMode::Linear, ImageFilterMode::Linear)
        }
    };
    let address = |mode: WrappingMode| match mode {
        WrappingMode::ClampToEdge => ImageAddressMode::ClampToEdge,
        WrappingMode::MirroredRepeat => ImageAddressMode::MirrorRepeat,
        WrappingMode::Repeat => ImageAddressMode::Repeat,
    };

    ImageSamplerDescriptor {
        mag_filter,
        min_filter,
        mipmap_filter,
        address_mode_u: address(sampler.wrap_s()),
        address_mode_v: address(sampler.wrap_t()),
        address_mode_w: address(sampler.wrap_s()),
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 确保带参数贴图的 glTF 材质仍按原线性底色、金属度和粗糙度参与着色。
    #[test]
    fn gltf_material_preserves_linear_factors_with_textures() {
        let source = br#"{
            "asset": {"version":"2.0"},
            "images": [{"uri":"orm.png"}],
            "textures": [{"source":0}],
            "materials": [{"pbrMetallicRoughness":{
                "baseColorFactor":[0.92,0.42,0.08,0.75],
                "metallicRoughnessTexture":{"index":0},
                "metallicFactor":0.25, "roughnessFactor":0.7
            }}]
        }"#;
        let doc = gltf::Gltf::from_slice(source).unwrap();
        let orm = gltf::image::Data {
            pixels: vec![255, 128, 64, 255],
            format: gltf::image::Format::R8G8B8A8,
            width: 1,
            height: 1,
        };
        let mut images = Assets::default();
        let material =
            standard_material_from_gltf(&doc.materials().next().unwrap(), &[orm], &mut images);
        assert_eq!(
            material.base_color.to_linear(),
            LinearRgba::new(0.92, 0.42, 0.08, 0.75)
        );
        assert!(material.metallic_roughness_texture.is_some());
        assert_eq!(material.metallic, 0.25);
        assert_eq!(material.perceptual_roughness, 0.7);
    }
}
