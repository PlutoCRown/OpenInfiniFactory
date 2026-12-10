//! 场景、预览与动态方块共用立方体面坐标、邻域和网格缓冲。

use crate::game::{
    blocks::BlockKind,
    world::{
        direction::Facing,
        grid::{WorldBlocks, grid_to_world},
        render_assets::WorldRenderAssets,
    },
};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// 立方体面由法向、画面向右与向上的格向量定义。
#[derive(Clone, Copy)]
pub(super) struct Face(pub IVec3, pub IVec3, pub IVec3);

/// 六面按 +Z、-Z、+X、-X、+Y、-Y 排列，和模型的顶点顺序一致。
pub(super) const CUBE_FACES: [Face; 6] = [
    Face(IVec3::Z, IVec3::X, IVec3::Y),
    Face(IVec3::NEG_Z, IVec3::NEG_X, IVec3::Y),
    Face(IVec3::X, IVec3::NEG_Z, IVec3::Y),
    Face(IVec3::NEG_X, IVec3::Z, IVec3::Y),
    Face(IVec3::Y, IVec3::X, IVec3::NEG_Z),
    Face(IVec3::NEG_Y, IVec3::X, IVec3::Z),
];

impl Face {
    /// 把三个局部格向量转到世界空间，不引入浮点误差。
    pub fn rotated(self, facing: Facing) -> Self {
        let inverse = match facing {
            Facing::East => Facing::West,
            Facing::West => Facing::East,
            other => other,
        };
        let turn = |v| inverse.inverse_rotate_offset(v);
        Self(turn(self.0), turn(self.1), turn(self.2))
    }

    /// 从左下逆时针列出顶点相邻的两条边，供 AO 和顶点生成共用。
    fn sides(self) -> [(IVec3, IVec3); 4] {
        let Self(_, r, u) = self;
        [(-r, -u), (r, -u), (r, u), (-r, u)]
    }

    /// 返回二倍局部顶点坐标，单位格的每个分量为正负一。
    pub fn corners(self) -> [IVec3; 4] {
        self.sides().map(|(r, u)| self.0 + r + u)
    }

    /// 将标准顶点还原到边长为一的立方体。
    pub fn vertices(self) -> [Vec3; 4] {
        self.corners().map(|p| p.as_vec3() * 0.5)
    }
}

/// 按轴对齐法向查询标准面号。
pub(super) fn face_index(normal: IVec3) -> usize {
    CUBE_FACES
        .iter()
        .position(|f| f.0 == normal)
        .expect("axis-aligned cube face")
}

/// 枚举包含中心的三维闭区间，供区块和动态材质共用。
pub(super) fn cells(min: IVec3, max: IVec3) -> impl Iterator<Item = IVec3> {
    (min.x..=max.x).flat_map(move |x| {
        (min.y..=max.y).flat_map(move |y| (min.z..=max.z).map(move |z| IVec3::new(x, y, z)))
    })
}

/// 同种相邻方块或不透明场景块会遮盖外侧面，AO 只考虑后者。
pub(super) fn covered(
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    pos: IVec3,
    kind: Option<BlockKind>,
) -> bool {
    world
        .blocks()
        .get(&pos)
        .is_some_and(|b| Some(b.kind) == kind || assets.scene_occludes_faces(b.kind))
}

/// 单个网格的顶点属性与索引，供区块合批和独立方块共用。
#[derive(Default)]
pub(super) struct MeshBucket {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl MeshBucket {
    /// 只给参与环境遮蔽的模型写入颜色属性。
    pub fn into_mesh(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_indices(Indices::U32(self.indices))
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        if !self.colors.is_empty() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        }
        mesh
    }

    /// 按统一顶点顺序追加一个面，沿遮蔽较弱的对角线三角化。
    fn append(&mut self, face: Face, center: Vec3, uv: &[[f32; 2]], ao: Option<[f32; 4]>) {
        let base = self.positions.len() as u32;
        self.positions
            .extend(face.vertices().map(|p| (p + center).to_array()));
        self.normals.extend([face.0.as_vec3().to_array(); 4]);
        self.uvs.extend_from_slice(uv);
        let mut triangles = [0, 1, 2, 0, 2, 3];
        if let Some([a, b, c, d]) = ao {
            self.colors.extend([a, b, c, d].map(|v| [v, v, v, 1.]));
            if a + c > b + d {
                triangles = [0, 1, 3, 1, 2, 3];
            }
        }
        self.indices.extend(triangles.map(|offset| base + offset));
    }

    /// 采样面外侧邻格生成顶点 AO，区块内可同时剔除被遮挡面。
    pub fn append_cube(
        &mut self,
        pos: IVec3,
        world: &WorldBlocks,
        assets: &WorldRenderAssets,
        uvs: &[[f32; 2]; 24],
        origin: Vec3,
        cull: Option<BlockKind>,
    ) {
        let center = grid_to_world(pos) - origin;
        for (face, uv) in CUBE_FACES.into_iter().zip(uvs.chunks_exact(4)) {
            let outside = pos + face.0;
            if cull.is_some() && covered(world, assets, outside, cull) {
                continue;
            }
            let solid = |offset| covered(world, assets, outside + offset, None);
            let ao = face.sides().map(|(a, b)| {
                let sides = usize::from(solid(a)) + usize::from(solid(b));
                if sides == 2 {
                    0.55
                } else {
                    [1., 0.85, 0.7][sides + usize::from(solid(a + b))]
                }
            });
            self.append(face, center, uv, Some(ao));
        }
    }
}

/// 生成带顶点 AO 的独立方块网格。
pub(super) fn scene_block_mesh(
    pos: IVec3,
    world: &WorldBlocks,
    assets: &WorldRenderAssets,
    uvs: &[[f32; 2]; 24],
) -> Mesh {
    let mut bucket = MeshBucket::default();
    bucket.append_cube(pos, world, assets, uvs, grid_to_world(pos), None);
    bucket.into_mesh()
}

/// 预览和连接纹理立方体使用全部六面，无需写入 AO。
pub(super) fn cube_with_uvs(uvs: [[f32; 2]; 24]) -> Mesh {
    let mut bucket = MeshBucket::default();
    for (face, uv) in CUBE_FACES.into_iter().zip(uvs.chunks_exact(4)) {
        bucket.append(face, Vec3::ZERO, uv, None);
    }
    bucket.into_mesh()
}
