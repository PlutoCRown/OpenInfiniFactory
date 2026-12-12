//! 加载时把单位立方体按种子分割成闭合凸多面体，所有材料共享这些碎裂模板。

use super::super::scene_mesh::{CUBE_FACES, MeshBucket};
use bevy::prelude::*;

/// 钻削、光束、挤压各有两套分割，局部正 Z 指向刀轴、光轴或受力方向。
#[derive(Resource)]
pub(super) struct Templates(pub [[Handle<Mesh>; 2]; 3]);

/// 在进入场景前建好网格，实际破坏时只选取句柄。
pub(super) fn prepare(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(Templates(std::array::from_fn(|kind| {
        std::array::from_fn(|variant| meshes.add(fractured_cube(&sites(kind, variant))))
    })));
}

/// 分散的钻屑、围绕光轴的径向碎块、沿压力分层的薄片采用不同种子分布。
fn sites(kind: usize, variant: usize) -> Vec<Vec3> {
    let mut state = 21831 + variant as u32 * 197 + kind as u32;
    let mut rand = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.
    };
    let mut seeds = Vec::new();
    if kind == 1 {
        for layer in [-0.25, 0.25] {
            let phase = rand() * std::f32::consts::TAU;
            for (count, radius) in [(3, 0.105), (10, 0.405)] {
                for i in 0..count {
                    let angle =
                        phase + (i as f32 + rand() * 0.32) * std::f32::consts::TAU / count as f32;
                    let r = radius * (0.9 + rand() * 0.2);
                    seeds.push(Vec3::new(
                        r * angle.cos(),
                        r * angle.sin(),
                        layer + (rand() - 0.5) * 0.13,
                    ));
                }
            }
        }
    } else {
        let grid = if kind == 0 {
            UVec3::new(3, 3, 4)
        } else {
            UVec3::new(2, 2, 5)
        };
        for x in 0..grid.x {
            for y in 0..grid.y {
                for z in 0..grid.z {
                    let jitter = Vec3::new(rand(), rand(), rand()) * 0.82 + 0.09;
                    seeds.push((UVec3::new(x, y, z).as_vec3() + jitter) / grid.as_vec3() - 0.5);
                }
            }
        }
    }
    seeds
}

/// 面顶点按外法向逆时针排列，内部截面单独标记以便着色。
struct Polygon {
    normal: Vec3,
    points: Vec<Vec3>,
    interior: bool,
}

/// 用两个种子的中垂面裁剪当前凸体，并将交线首尾连成新的封口面。
fn clip(faces: &mut Vec<Polygon>, normal: Vec3, midpoint: Vec3) {
    let mut cap: Vec<Vec3> = Vec::new();
    faces.retain_mut(|face| {
        let mut next = Vec::new();
        let mut a = *face.points.last().unwrap();
        let mut da = (a - midpoint).dot(normal);
        for &b in &face.points {
            let db = (b - midpoint).dot(normal);
            if (da > 0.0) != (db > 0.0) {
                let hit = a.lerp(b, da / (da - db));
                next.push(hit);
                if cap.iter().all(|p| p.distance_squared(hit) > 1e-11) {
                    cap.push(hit);
                }
            }
            if db <= 0.0 {
                next.push(b);
            }
            (a, da) = (b, db);
        }
        face.points = next;
        face.points.len() >= 3
    });
    if cap.len() >= 3 {
        let center = cap.iter().copied().sum::<Vec3>() / cap.len() as f32;
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        cap.sort_by_cached_key(|p| {
            let d = *p - center;
            (d.dot(v).atan2(d.dot(u)) * 1e7) as i32
        });
        faces.push(Polygon {
            normal,
            points: cap,
            interior: true,
        });
    }
}

/// 同一碎块的顶点共用中心与随机编号，断面采用最接近的立方体面纹理。
fn fractured_cube(seeds: &[Vec3]) -> Mesh {
    let mut mesh = MeshBucket::default();
    for (id, &seed) in seeds.iter().enumerate() {
        let mut faces: Vec<_> = CUBE_FACES
            .into_iter()
            .map(|face| Polygon {
                normal: face.0.as_vec3(),
                points: face.vertices().to_vec(),
                interior: false,
            })
            .collect();
        for &other in seeds {
            if other != seed {
                let normal = (other - seed).normalize();
                let midpoint = (seed + other) * 0.5;
                if faces
                    .iter()
                    .flat_map(|f| &f.points)
                    .any(|p| (*p - midpoint).dot(normal) > 0.)
                {
                    clip(&mut faces, normal, midpoint);
                }
            }
        }
        let points = faces.iter().flat_map(|f| &f.points);
        let center = points.clone().copied().sum::<Vec3>() / points.count() as f32;
        let tag = (center + 0.5).extend((id as f32 + 1.) / 64.).to_array();
        for face in faces {
            let axis = face.normal.abs().max_position();
            let sign = face.normal[axis].signum() as i32;
            let index = super::super::scene_mesh::face_index(IVec3::AXES[axis] * sign);
            let start = mesh.positions.len() as u32;
            for (i, p) in face.points.into_iter().enumerate() {
                mesh.positions.push(p.to_array());
                mesh.normals.push(face.normal.to_array());
                mesh.colors.push(tag);
                mesh.uvs
                    .push([index as f32, if face.interior { 1. } else { 0. }]);
                if i >= 2 {
                    mesh.indices
                        .extend([start, start + i as u32 - 1, start + i as u32]);
                }
            }
        }
    }
    mesh.into_mesh()
}
