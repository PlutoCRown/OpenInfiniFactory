//! 同步解析场景方块 model.glb / collision.glb，以及工厂多零件 model.glb

use std::collections::HashMap;
use std::path::Path;

use bevy::gltf::vertex_attributes::convert_attribute;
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

/// glTF 缓冲按所有权交给 Bevy 属性转换器，碰撞和渲染共享同一套局部坐标。
struct Glb {
    document: gltf::Document,
    buffers: Vec<Vec<u8>>,
    images: Vec<gltf::image::Data>,
}

impl Glb {
    /// 从文件系统、存档或 APK 读取嵌入式模型。
    fn read(path: &Path) -> Result<Self, String> {
        let bytes = crate::shared::asset_io::read_bytes(path)?;
        let (document, buffers, images) =
            gltf::import_slice(&bytes).map_err(|e| format!("import {}: {e}", path.display()))?;
        Ok(Self {
            document,
            buffers: buffers.into_iter().map(|data| data.0).collect(),
            images,
        })
    }

    /// 场景外观和碰撞都取首个网格的首个图元。
    fn first(&self, path: &Path) -> Result<gltf::Primitive<'_>, String> {
        self.document
            .meshes()
            .next()
            .and_then(|mesh| mesh.primitives().next())
            .ok_or_else(|| format!("{}: no mesh primitive", path.display()))
    }

    /// 原样保留局部坐标，未索引的图元按顶点顺序补齐索引。
    fn geometry(
        &self,
        path: &Path,
        primitive: &gltf::Primitive<'_>,
    ) -> Result<(Vec<[f32; 3]>, Vec<u32>), String> {
        let reader = primitive.reader(|buffer| self.buffers.get(buffer.index()).map(Vec::as_slice));
        let positions: Vec<_> = reader
            .read_positions()
            .ok_or_else(|| format!("{}: missing POSITION", path.display()))?
            .collect();
        let indices = match reader.read_indices() {
            Some(iter) => iter.into_u32().collect(),
            None => (0..positions.len() as u32).collect(),
        };
        Ok((positions, indices))
    }

    /// 由 Bevy 处理归一化、分量补齐与格式校验，工厂额外保留顶点色及烘焙切线。
    fn mesh(
        &self,
        path: &Path,
        primitive: &gltf::Primitive<'_>,
        factory: bool,
    ) -> Result<Mesh, String> {
        use gltf::Semantic::{Colors, Normals, Tangents, TexCoords};
        let (positions, indices) = self.geometry(path, primitive)?;
        let count = positions.len();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_indices(Indices::U32(indices))
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        let custom = default();
        for (semantic, accessor) in primitive.attributes() {
            match semantic {
                Normals | TexCoords(0) => (),
                Colors(0) | Tangents if factory => (),
                _ => continue,
            }
            let (attr, values) =
                convert_attribute(semantic, accessor, &self.buffers, &custom, false)
                    .map_err(|err| format!("{}: {err}", path.display()))?;
            if values.len() != count {
                return Err(format!(
                    "{}: {} length mismatch (pos={count} actual={})",
                    path.display(),
                    attr.name,
                    values.len()
                ));
            }
            mesh.insert_attribute(attr, values);
        }
        if !mesh.contains_attribute(Mesh::ATTRIBUTE_NORMAL) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; count]);
        }
        if !mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; count]);
        }
        if primitive.material().normal_texture().is_some()
            && !mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT)
        {
            let _ = mesh.generate_tangents();
        }
        Ok(mesh)
    }
}

/// 共享材质的场景模型只需要网格，不创建独立材质和贴图句柄。
pub(crate) fn load_scene_geometry(path: &Path) -> Result<Mesh, String> {
    let glb = Glb::read(path)?;
    glb.mesh(path, &glb.first(path)?, false)
}

/// 同步加载 `model.glb` 并注册到 Assets
pub fn load_scene_glb(
    path: &Path,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> Result<SceneGltfHandles, String> {
    let glb = Glb::read(path)?;
    let primitive = glb.first(path)?;
    let mesh = glb.mesh(path, &primitive, false)?;
    let face_uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs))
            if uvs.len() == 24 && crate::game::world::rendering::has_unit_cube_faces(&mesh) =>
        {
            uvs.as_slice().try_into().ok()
        }
        _ => None,
    };
    let material = glb_material(
        primitive.material(),
        &glb.images,
        images,
        &mut HashMap::new(),
    );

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
    let glb = Glb::read(path)?;
    // 同一网格由多个节点引用时只用首个节点的分组名。
    let mut groups = HashMap::new();
    for node in glb.document.nodes() {
        if let Some(mesh) = node.mesh() {
            groups.entry(mesh.index()).or_insert(node.name());
        }
    }
    let mut cache = HashMap::new();
    let mut textures = HashMap::new();
    let mut parts = Vec::new();
    for mesh in glb.document.meshes() {
        let group = groups
            .get(&mesh.index())
            .copied()
            .flatten()
            .filter(|name| !name.is_empty());
        for primitive in mesh.primitives() {
            let mesh = glb.mesh(path, &primitive, true)?;
            if mesh.count_vertices() == 0 {
                continue;
            }
            let material = primitive.material();
            let index = material.index();
            let create =
                || materials.add(glb_material(material, &glb.images, images, &mut textures));
            let material = match index {
                Some(index) => cache.entry(index).or_insert_with(create).clone(),
                None => create(),
            };
            parts.push(FactoryGltfPart {
                mesh: meshes.add(mesh),
                material,
                group: group.map(str::to_owned),
            });
        }
    }
    if parts.is_empty() {
        return Err(format!("{}: no mesh primitive", path.display()));
    }
    Ok(parts)
}

/// 从 glTF 材质建 StandardMaterial（baseColor / normal / metallicRoughness / occlusion）
fn glb_material(
    gltf_material: gltf::Material<'_>,
    gltf_images: &[gltf::image::Data],
    images: &mut Assets<Image>,
    textures: &mut HashMap<(usize, bool), Option<Handle<Image>>>,
) -> StandardMaterial {
    let pbr = gltf_material.pbr_metallic_roughness();
    let [r, g, b, a] = pbr.base_color_factor();
    // glTF 的底色系数已经在线性空间，只有颜色贴图需要在采样时解码 sRGB。
    let base_color = Color::linear_rgba(r, g, b, a);
    // glTF 纹理索引包含采样器，ORM 共用同一份线性贴图，颜色需单独解码。
    let mut load = |texture: gltf::Texture<'_>, srgb| {
        textures
            .entry((texture.index(), srgb))
            .or_insert_with(|| {
                let data = gltf_images.get(texture.source().index())?;
                Some(images.add(bevy_image_from_gltf(data, &texture.sampler(), srgb)?))
            })
            .clone()
    };
    let alpha_mode = match gltf_material.alpha_mode() {
        gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
        gltf::material::AlphaMode::Mask => {
            AlphaMode::Mask(gltf_material.alpha_cutoff().unwrap_or(0.5))
        }
        gltf::material::AlphaMode::Blend => AlphaMode::Blend,
    };
    #[cfg(target_os = "android")]
    let alpha_mode = if gltf_material
        .name()
        .is_some_and(|name| name.eq_ignore_ascii_case("glass"))
    {
        // 玻璃贴图包含半透明像素；Android 上改用不透明合成，避免透明批次整块不可见。
        AlphaMode::Opaque
    } else {
        alpha_mode
    };
    let [r, g, b] = gltf_material.emissive_factor();
    StandardMaterial {
        base_color,
        base_color_texture: pbr
            .base_color_texture()
            .and_then(|t| load(t.texture(), true)),
        normal_map_texture: gltf_material
            .normal_texture()
            .and_then(|t| load(t.texture(), false)),
        metallic_roughness_texture: pbr
            .metallic_roughness_texture()
            .and_then(|t| load(t.texture(), false)),
        occlusion_texture: gltf_material
            .occlusion_texture()
            .and_then(|t| load(t.texture(), false)),
        emissive: LinearRgba::new(r, g, b, 1.0),
        perceptual_roughness: pbr.roughness_factor(),
        metallic: pbr.metallic_factor(),
        // 非金属高光；金属主要靠 IBL，略提高以免整体发闷
        reflectance: 0.5,
        alpha_mode,
        cull_mode: (!gltf_material.double_sided())
            .then_some(bevy::render::render_resource::Face::Back),
        ..default()
    }
}

/// 从 collision.glb 读出局部空间三角形（与 model 同坐标系，中心在原点）
pub fn load_collision_triangles(path: &Path) -> Result<Vec<[Vec3; 3]>, String> {
    let glb = Glb::read(path)?;
    let (positions, indices) = glb.geometry(path, &glb.first(path)?)?;
    if indices.len() % 3 != 0 {
        return Err(format!("{}: index count not multiple of 3", path.display()));
    }

    indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|indices| {
            let [Some(a), Some(b), Some(c)] =
                indices.map(|i| positions.get(i as usize).copied().map(Vec3::from))
            else {
                return Err(format!("{}: collision index out of range", path.display()));
            };
            Ok([a, b, c])
        })
        .collect()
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
        default(),
    );
    bevy_image.sampler = ImageSampler::Descriptor(sampler_descriptor_from_gltf(sampler));
    super::mipmaps::build_mip_chain(&mut bevy_image);
    Some(bevy_image)
}

/// 保留 glTF 放大、缩小和环绕方式，旧方块贴图也可平滑切换 mip。
fn sampler_descriptor_from_gltf(sampler: &gltf::texture::Sampler<'_>) -> ImageSamplerDescriptor {
    use gltf::texture::{MagFilter, MinFilter, WrappingMode};

    let mut descriptor = ImageSamplerDescriptor::linear();
    if sampler.mag_filter() == Some(MagFilter::Nearest) {
        descriptor.mag_filter = ImageFilterMode::Nearest;
    }
    if let Some(filter) = sampler.min_filter() {
        use MinFilter::*;
        if matches!(filter, Nearest | NearestMipmapNearest | NearestMipmapLinear) {
            descriptor.min_filter = ImageFilterMode::Nearest;
        }
        if matches!(filter, NearestMipmapNearest | LinearMipmapNearest) {
            descriptor.mipmap_filter = ImageFilterMode::Nearest;
        }
    }
    let address = |mode: WrappingMode| match mode {
        WrappingMode::ClampToEdge => ImageAddressMode::ClampToEdge,
        WrappingMode::MirroredRepeat => ImageAddressMode::MirrorRepeat,
        WrappingMode::Repeat => ImageAddressMode::Repeat,
    };

    ImageSamplerDescriptor {
        address_mode_u: address(sampler.wrap_s()),
        address_mode_v: address(sampler.wrap_t()),
        address_mode_w: address(sampler.wrap_s()),
        ..descriptor
    }
}
