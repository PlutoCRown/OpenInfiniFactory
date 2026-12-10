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

    let mut grid = world_to_grid(point);
    let mut end = match mode {
        EditSelectionMode::Plane => {
            let normal = (0..2).find(|&i| plane_normal[i] != 0).unwrap_or(2);
            grid[normal] = start[normal];
            grid
        }
        EditSelectionMode::Line => {
            grid[axis] = start[axis];
            let delta = (grid - start).abs();
            let strongest = (0..3).find(|&i| delta[i] == delta.max_element()).unwrap();
            let mut end = start;
            end[strongest] = grid[strongest];
            end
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
        let crossed = crossing_times.cmpeq(Vec3::splat(distance)).bitmask() as u8;
        // 同时跨越多轴时检查所有接触格，保留闭合棱角及并列面优先级。
        for subset in 1..8 {
            if subset & !crossed == 0
                && let Some(next) = step_cell(cell, step, subset)
            {
                ray.check_boundary_cells(next, parallel_boundaries);
            }
        }
        let Some(next) = step_cell(cell, step, crossed) else {
            break;
        };
        cell = next;
    }
    ray.closest.map(|(_, hit)| hit)
}

/// 按轴掩码安全移动候选格，越过整数网格边界时跳过该格。
fn step_cell(mut cell: IVec3, step: IVec3, axes: u8) -> Option<IVec3> {
    for axis in 0..3 {
        if axes & (1 << axis) != 0 {
            cell[axis] = cell[axis].checked_add(step[axis])?;
        }
    }
    Some(cell)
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
            if subset & !boundary_axes == 0
                && let Some(candidate) = step_cell(cell, IVec3::NEG_ONE, subset)
            {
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
        let near_normal = -[IVec3::X, IVec3::Y, IVec3::Z][axis] * inv_dir.signum() as i32;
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
