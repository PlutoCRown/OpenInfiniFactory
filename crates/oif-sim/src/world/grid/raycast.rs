//! 网格坐标转换与射线检测

use glam::{IVec3, Vec3};

use super::{REACH, WorldBlocks};

/// 网格遍历与精确方盒求交共用平行轴阈值，避免候选格规则发生偏差。
const RAY_PARALLEL_EPSILON: f32 = 0.0001;

/// 射线命中的格子与法线
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TargetHit {
    pub pos: IVec3,
    pub normal: IVec3,
}

/// 射线与无限平面求交（距离不超过 REACH）
pub fn raycast_infinite_plane(
    origin: Vec3,
    dir: Vec3,
    plane_point: Vec3,
    plane_normal: Vec3,
) -> Option<Vec3> {
    let normal = plane_normal.normalize_or_zero();
    if normal == Vec3::ZERO {
        return None;
    }
    let denom = dir.dot(normal);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (plane_point - origin).dot(normal) / denom;
    if t < 0.0 || t > REACH {
        return None;
    }
    Some(origin + dir * t)
}

/// 世界坐标转格子坐标（向下取整）
pub fn world_to_grid(pos: Vec3) -> IVec3 {
    pos.floor().as_ivec3()
}

/// 编辑框选模式（与配置层同构，避免 oif-sim 依赖主 crate）
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EditSelectionMode {
    #[default]
    Point,
    Line,
    Plane,
}

/// 远侧面焦点优先级惩罚（世界单位 / 格）：远交点须再远这么多才能压过近交点
pub const FAR_FACE_PRIORITY_PENALTY: f32 = 5.0;

/// 编辑拖拽框选：线/面模式落到格子（起始格 min/max 面求交，远面带距离惩罚）
pub fn raycast_edit_drag_grid(
    origin: Vec3,
    dir: Vec3,
    start: IVec3,
    mode: EditSelectionMode,
    plane_normal: IVec3,
) -> Option<IVec3> {
    if mode == EditSelectionMode::Point {
        return None;
    }
    let dir = dir.normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }

    // 起始格虚拟立方体：挡住射线穿透，穿出之后的平面交点一律丢掉
    let t_occlude = ray_aabb(
        origin,
        dir,
        start.as_vec3(),
        start.as_vec3() + Vec3::ONE,
        REACH,
    )
    .map(|(_, t_exit, _)| t_exit)
    .unwrap_or(REACH);

    // 每轴对格的 min/max 面求交；与玩家分居格心两侧的为远面（score = t - 5）
    let mut best: Option<(f32, Vec3, usize)> = None;
    for axis in 0..3 {
        let d = dir[axis];
        if d.abs() < 1e-6 {
            continue;
        }
        let min = start[axis] as f32;
        let center = min + 0.5;
        // 附着法线指向外侧时，丢掉朝宿主内侧的那张面（如西面放置不交东侧面）
        let skip_plane = if plane_normal[axis] > 0 {
            Some(min)
        } else if plane_normal[axis] < 0 {
            Some(min + 1.0)
        } else {
            None
        };
        for plane in [min, min + 1.0] {
            if skip_plane == Some(plane) {
                continue;
            }
            let t = (plane - origin[axis]) / d;
            if !(1e-6..REACH).contains(&t) || t > t_occlude + 1e-4 {
                continue;
            }
            let far = (plane - center) * (origin[axis] - center) < 0.0;
            let score = if far {
                t - FAR_FACE_PRIORITY_PENALTY
            } else {
                t
            };
            if best.map_or(true, |(best_score, _, _)| score > best_score) {
                best = Some((score, origin + dir * t, axis));
            }
        }
    }
    let (_, point, axis) = best?;

    let mut end = match mode {
        EditSelectionMode::Plane => snap_plane_on_normal(point, start, plane_normal),
        EditSelectionMode::Line => {
            let mut raw = world_to_grid(point);
            raw[axis] = start[axis];
            let delta = raw - start;
            if delta == IVec3::ZERO {
                start
            } else {
                snap_line_on_plane(point, start, strongest_axis_vec(delta))
            }
        }
        EditSelectionMode::Point => unreachable!(),
    };
    // 终点不得沿法线反方向越过起点（线选沿轴拉回宿主时钳回）
    for axis in 0..3 {
        let n = plane_normal[axis];
        if n != 0 && (end[axis] - start[axis]) * n < 0 {
            end[axis] = start[axis];
        }
    }
    Some(end)
}

fn snap_plane_on_normal(hit: Vec3, start: IVec3, normal: IVec3) -> IVec3 {
    let grid = world_to_grid(hit);
    if normal.x.abs() != 0 {
        IVec3::new(start.x, grid.y, grid.z)
    } else if normal.y.abs() != 0 {
        IVec3::new(grid.x, start.y, grid.z)
    } else {
        IVec3::new(grid.x, grid.y, start.z)
    }
}

fn strongest_axis_vec(delta: IVec3) -> IVec3 {
    if delta.x.abs() >= delta.y.abs() && delta.x.abs() >= delta.z.abs() {
        IVec3::X
    } else if delta.y.abs() >= delta.z.abs() {
        IVec3::Y
    } else {
        IVec3::Z
    }
}

fn snap_line_on_plane(hit: Vec3, start: IVec3, axis: IVec3) -> IVec3 {
    let grid = world_to_grid(hit);
    if axis.x != 0 {
        IVec3::new(grid.x, start.y, start.z)
    } else if axis.y != 0 {
        IVec3::new(start.x, grid.y, start.z)
    } else {
        IVec3::new(start.x, start.y, grid.z)
    }
}

/// 格子坐标转世界中心点
pub fn grid_to_world(pos: IVec3) -> Vec3 {
    pos.as_vec3() + Vec3::splat(0.5)
}

/// 沿有限射线遍历接触的网格，只对候选格做精确 AABB 检测。
pub fn raycast_blocks(origin: Vec3, dir: Vec3, world: &WorldBlocks) -> Option<TargetHit> {
    let dir = dir.normalize_or_zero();
    if dir == Vec3::ZERO || !origin.is_finite() {
        return None;
    }

    let mut ray = GridRaycast {
        origin,
        dir,
        world,
        closest: None,
    };
    let mut cell = world_to_grid(origin);
    let mut start_boundaries = 0u8;
    let mut parallel_boundaries = 0u8;
    let mut step = IVec3::ZERO;
    for axis in 0..3 {
        let on_boundary = origin[axis] == cell[axis] as f32;
        if on_boundary {
            start_boundaries |= 1 << axis;
        }
        // 与精确 AABB 共用近零判定，避免几乎平行的射线跨进不应命中的格。
        if dir[axis].abs() < RAY_PARALLEL_EPSILON {
            if on_boundary {
                parallel_boundaries |= 1 << axis;
            }
        } else {
            step[axis] = if dir[axis] > 0.0 { 1 } else { -1 };
        }
    }

    // AABB 使用闭区间：起点正好在格面、棱或角上时，所有接触格都可能命中。
    ray.check_boundary_cells(cell, start_boundaries);
    if let Some((_, hit)) = ray.closest {
        return Some(hit);
    }
    for axis in 0..3 {
        if step[axis] < 0 && start_boundaries & (1 << axis) != 0 {
            cell[axis] = cell[axis].checked_sub(1)?;
        }
    }

    // 单位方向在 REACH 内最多跨越各轴位移之和再加三个边界，循环与世界大小无关。
    let max_crossings = (REACH * dir.abs().element_sum()).ceil() as usize + 3;
    for _ in 0..max_crossings {
        let mut crossing_times = Vec3::splat(f32::INFINITY);
        for axis in 0..3 {
            if step[axis] != 0 {
                let boundary = cell[axis] as f32 + if step[axis] > 0 { 1.0 } else { 0.0 };
                // 每步由原点重算，避免累加误差改变穿过棱角时的并列关系。
                crossing_times[axis] = (boundary - origin[axis]) * dir[axis].recip();
            }
        }
        let distance = crossing_times.min_element();
        if distance > REACH || ray.closest.is_some_and(|(closest, _)| closest < distance) {
            break;
        }
        let mut crossed_axes = 0u8;
        for axis in 0..3 {
            if crossing_times[axis] == distance {
                crossed_axes |= 1 << axis;
            }
        }
        // 同时跨越多轴时检查所有接触格，不能只检查斜对角，否则会穿过闭合棱角。
        for subset in 1u8..8 {
            if subset & !crossed_axes != 0 {
                continue;
            }
            let mut candidate = cell;
            let mut valid = true;
            for axis in 0..3 {
                if subset & (1 << axis) != 0 {
                    if let Some(next) = candidate[axis].checked_add(step[axis]) {
                        candidate[axis] = next;
                    } else {
                        valid = false;
                        break;
                    }
                }
            }
            if valid {
                ray.check_boundary_cells(candidate, parallel_boundaries);
            }
        }
        for axis in 0..3 {
            if crossed_axes & (1 << axis) != 0 {
                let Some(next) = cell[axis].checked_add(step[axis]) else {
                    return ray.closest.map(|(_, hit)| hit);
                };
                cell[axis] = next;
            }
        }
    }

    ray.closest.map(|(_, hit)| hit)
}

/// 当前射线的候选格和最近命中，只借用世界，不创建空间索引或临时集合。
struct GridRaycast<'a> {
    origin: Vec3,
    dir: Vec3,
    world: &'a WorldBlocks,
    closest: Option<(f32, TargetHit)>,
}

impl GridRaycast<'_> {
    /// 贴着平面行进时同时检查两侧，贴着棱行进时检查四侧。
    fn check_boundary_cells(&mut self, cell: IVec3, boundary_axes: u8) {
        for subset in 0u8..8 {
            if subset & !boundary_axes != 0 {
                continue;
            }
            let mut candidate = cell;
            let mut valid = true;
            for axis in 0..3 {
                if subset & (1 << axis) != 0 {
                    if let Some(previous) = candidate[axis].checked_sub(1) {
                        candidate[axis] = previous;
                    } else {
                        valid = false;
                        break;
                    }
                }
            }
            if valid {
                self.check_cell(candidate);
            }
        }
    }

    /// 保留非碰撞方块的可选中性，同时跳过生成标记并兼顾重叠的系统层。
    fn check_cell(&mut self, pos: IVec3) {
        let selectable = self
            .world
            .blocks
            .get(&pos)
            .into_iter()
            .chain(self.world.system_blocks.get(&pos))
            .any(|block| !block.kind.is_generated_marker());
        if !selectable {
            return;
        }
        let center = grid_to_world(pos);
        if let Some((distance, _, normal)) = ray_aabb(
            self.origin,
            self.dir,
            center - Vec3::splat(0.5),
            center + Vec3::splat(0.5),
            REACH,
        ) {
            if self.closest.is_none_or(|(closest, _)| distance < closest) {
                self.closest = Some((distance, TargetHit { pos, normal }));
            }
        }
    }
}

/// 精确求射线与闭合方盒交点，保留起点在盒内时的零法线。
fn ray_aabb(
    origin: Vec3,
    dir: Vec3,
    min: Vec3,
    max: Vec3,
    max_distance: f32,
) -> Option<(f32, f32, IVec3)> {
    let mut t_enter = 0.0;
    let mut t_exit = max_distance;
    let mut normal = IVec3::ZERO;

    for axis in 0..3 {
        let origin_axis = origin[axis];
        let dir_axis = dir[axis];
        let min_axis = min[axis];
        let max_axis = max[axis];

        if dir_axis.abs() < RAY_PARALLEL_EPSILON {
            if origin_axis < min_axis || origin_axis > max_axis {
                return None;
            }
            continue;
        }

        let inv_dir = 1.0 / dir_axis;
        let mut near = (min_axis - origin_axis) * inv_dir;
        let mut far = (max_axis - origin_axis) * inv_dir;
        let near_normal = if inv_dir >= 0.0 {
            -axis_vec(axis)
        } else {
            axis_vec(axis)
        };

        if near > far {
            std::mem::swap(&mut near, &mut far);
        }

        if near > t_enter {
            t_enter = near;
            normal = near_normal;
        }
        t_exit = t_exit.min(far);
        if t_enter > t_exit {
            return None;
        }
    }

    if t_exit < 0.0 {
        None
    } else {
        Some((t_enter.max(0.0), t_exit, normal))
    }
}

/// 返回坐标轴单位向量，供交点面法线共用。
fn axis_vec(axis: usize) -> IVec3 {
    match axis {
        0 => IVec3::X,
        1 => IVec3::Y,
        _ => IVec3::Z,
    }
}

/// 对照旧扫描验证网格遍历，覆盖闭区间边界、系统重叠和浮点方向。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::{BlockData, BlockKind};
    use crate::world::Facing;

    /// 旧版全世界扫描仅用于测试，保留所有等距最近命中以避开 HashMap 随机顺序。
    fn scan_reference(origin: Vec3, dir: Vec3, world: &WorldBlocks) -> Vec<TargetHit> {
        let dir = dir.normalize_or_zero();
        if dir == Vec3::ZERO {
            return Vec::new();
        }
        let mut closest = f32::INFINITY;
        let mut hits = Vec::new();
        for (pos, block) in world.blocks.iter().chain(&world.system_blocks) {
            if block.kind.is_generated_marker() {
                continue;
            }
            let center = grid_to_world(*pos);
            let Some((distance, _, normal)) = ray_aabb(
                origin,
                dir,
                center - Vec3::splat(0.5),
                center + Vec3::splat(0.5),
                REACH,
            ) else {
                continue;
            };
            if distance < closest {
                closest = distance;
                hits.clear();
            }
            if distance == closest {
                hits.push(TargetHit { pos: *pos, normal });
            }
        }
        hits
    }

    /// 唯一命中严格相等，棱角等距时允许旧版随机顺序可能选中的任一合法结果。
    fn assert_matches_scan(origin: Vec3, dir: Vec3, world: &WorldBlocks) {
        let expected = scan_reference(origin, dir, world);
        let actual = raycast_blocks(origin, dir, world);
        match actual {
            Some(hit) => assert!(
                expected.contains(&hit),
                "origin={origin:?}, dir={dir:?}, actual={hit:?}, expected={expected:?}"
            ),
            None => assert!(
                expected.is_empty(),
                "origin={origin:?}, dir={dir:?}, missed={expected:?}"
            ),
        }
    }

    /// 六个朝向均保留正确法线，盒内和表面起点沿用零法线。
    #[test]
    fn voxel_raycast_preserves_face_normals_and_inside_hits() {
        let mut world = WorldBlocks::default();
        let pos = IVec3::new(-2, 3, 4);
        world.insert(pos, BlockData::new(BlockKind::Platform, Facing::North));
        let center = grid_to_world(pos);
        for normal in [
            IVec3::X,
            IVec3::NEG_X,
            IVec3::Y,
            IVec3::NEG_Y,
            IVec3::Z,
            IVec3::NEG_Z,
        ] {
            assert_eq!(
                raycast_blocks(center + normal.as_vec3() * 3.0, -normal.as_vec3(), &world),
                Some(TargetHit { pos, normal })
            );
            assert_eq!(
                raycast_blocks(center + normal.as_vec3() * 0.5, normal.as_vec3(), &world),
                Some(TargetHit {
                    pos,
                    normal: IVec3::ZERO
                })
            );
        }
        assert_eq!(
            raycast_blocks(center, Vec3::X, &world),
            Some(TargetHit {
                pos,
                normal: IVec3::ZERO
            })
        );
    }

    /// 起点落在格面、贴面和穿棱角时不能漏掉只被边界接触的方块。
    #[test]
    fn voxel_raycast_covers_parallel_faces_edges_and_corner_crossings() {
        let origins = [
            Vec3::new(0.5, 1.0, 1.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(0.5, 0.5, 0.5),
            Vec3::new(-0.5, -0.5, -0.5),
            Vec3::new(1.9999, 0.5, 0.5),
        ];
        let directions = [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(0.00009, 1.0, 0.0),
            Vec3::new(0.00011, 1.0, 0.0),
        ];
        // 每次只放一个格，确保同一棱角的其它命中不会掩盖漏格。
        for x in -3..=3 {
            for y in -3..=3 {
                for z in -3..=3 {
                    let mut world = WorldBlocks::default();
                    world.insert(
                        IVec3::new(x, y, z),
                        BlockData::new(BlockKind::Platform, Facing::North),
                    );
                    for origin in origins {
                        for dir in directions {
                            assert_matches_scan(origin, dir, &world);
                        }
                    }
                }
            }
        }
    }

    /// 生成标记不可选中，非碰撞告示仍可选中，同格系统块也不能被标记遮蔽。
    #[test]
    fn voxel_raycast_preserves_marker_and_overlapping_layer_rules() {
        let mut world = WorldBlocks::default();
        world.blocks.insert(
            IVec3::X,
            BlockData::new(BlockKind::WeldPoint, Facing::North),
        );
        world.blocks.insert(
            IVec3::X * 2,
            BlockData::new(BlockKind::DrillHead, Facing::North),
        );
        world.system_blocks.insert(
            IVec3::X * 2,
            BlockData::new(BlockKind::Generator, Facing::North),
        );
        world
            .blocks
            .insert(IVec3::X * 3, BlockData::new(BlockKind::Sign, Facing::North));
        let origin = Vec3::splat(0.5);
        assert_eq!(
            raycast_blocks(origin, Vec3::X, &world),
            Some(TargetHit {
                pos: IVec3::X * 2,
                normal: IVec3::NEG_X
            })
        );
        world.system_blocks.clear();
        assert_eq!(
            raycast_blocks(origin, Vec3::X, &world),
            Some(TargetHit {
                pos: IVec3::X * 3,
                normal: IVec3::NEG_X
            })
        );
    }

    /// 距离上限包含恰好接触的端点，同时拒绝超距、零方向和非法原点。
    #[test]
    fn voxel_raycast_respects_reach_and_empty_rays() {
        let mut world = WorldBlocks::default();
        world.insert(
            IVec3::new(12, 0, 0),
            BlockData::new(BlockKind::Platform, Facing::North),
        );
        let origin = Vec3::new(0.0, 0.5, 0.5);
        assert_matches_scan(origin, Vec3::X, &world);
        assert!(raycast_blocks(origin, Vec3::X, &world).is_some());
        world.remove(&IVec3::new(12, 0, 0));
        world.insert(
            IVec3::new(13, 0, 0),
            BlockData::new(BlockKind::Platform, Facing::North),
        );
        assert!(raycast_blocks(origin, Vec3::X, &world).is_none());
        assert!(raycast_blocks(origin, Vec3::ZERO, &world).is_none());
        assert!(raycast_blocks(Vec3::NAN, Vec3::X, &world).is_none());
    }

    /// 固定种子的多层稀疏世界对照旧扫描，覆盖不同相机位置与倾斜方向。
    #[test]
    fn voxel_raycast_matches_scan_in_sparse_worlds() {
        let mut world = WorldBlocks::default();
        for x in -6i32..=6 {
            for y in -6i32..=6 {
                for z in -6i32..=6 {
                    let hash = x.wrapping_mul(73856093)
                        ^ y.wrapping_mul(19349663)
                        ^ z.wrapping_mul(83492791);
                    let pos = IVec3::new(x, y, z);
                    if hash.rem_euclid(7) == 0 {
                        world
                            .blocks
                            .insert(pos, BlockData::new(BlockKind::Platform, Facing::North));
                    }
                    if hash.rem_euclid(11) == 0 {
                        world
                            .system_blocks
                            .insert(pos, BlockData::new(BlockKind::Generator, Facing::North));
                    }
                }
            }
        }
        let mut seed = 0x51a3_b27du32;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 0x00ff_ffffu32 as f32
        };
        for index in 0..2048 {
            let mut origin = Vec3::new(next(), next(), next()) * 20.0 - Vec3::splat(10.0);
            let mut dir = Vec3::new(next(), next(), next()) * 2.0 - Vec3::ONE;
            if index % 3 == 0 {
                origin = origin.floor();
            }
            if index % 5 == 0 {
                dir[index % 3] = 0.0;
            }
            assert_matches_scan(origin, dir, &world);
        }
    }
}
