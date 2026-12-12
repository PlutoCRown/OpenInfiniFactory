//! 碎块动画与声音共用接触时刻和破坏方向。

use super::{BlockAnimationKind, BlockMotion, grid_to_world, rotate_world_pos_y};
use crate::game::simulation::{BreakCause, BreakDebris, core::TurnOutput};
use bevy::prelude::*;

/// 破坏面沿 normal 向材料内部推进，起止时间是回合进度。
#[derive(Component, Clone, Copy)]
pub(crate) struct Fracture {
    pub event: BreakDebris,
    pub motion: Option<BlockMotion>,
    pub normal: Vec3,
    pub start: f32,
    pub end: f32,
    tool: Option<BlockMotion>,
    stationary: bool,
}

/// 取样运动中任意一格的中心，钻头随底座绕同一轴心转动。
fn center(target: IVec3, motion: Option<BlockMotion>, t: f32) -> Vec3 {
    let end = grid_to_world(target);
    let Some(motion) = motion else { return end };
    match motion.kind {
        BlockAnimationKind::Rotate { pivot, clockwise } => {
            rotate_world_pos_y(end, pivot, !clockwise, 1.0 - t)
        }
        _ => end + (motion.from_pos - motion.to_pos).as_vec3() * (1.0 - t),
    }
}

impl Fracture {
    /// 按材料相对刀具的轨迹求接触面，横穿光束时只计算垂直于光线的距离。
    pub fn new(event: BreakDebris, output: &TurnOutput) -> Self {
        let pos = event.pos;
        let motion = output
            .animations
            .get(&pos)
            .copied()
            .filter(|m| m.block_id == event.block.id);
        let (axis, tool, laser) = match event.cause {
            BreakCause::Crush { direction } => {
                return Self {
                    event,
                    motion: None,
                    normal: direction.as_vec3().normalize(),
                    start: 0.0,
                    end: 0.46,
                    tool: None,
                    stationary: true,
                };
            }
            BreakCause::Drill { axis } => (
                axis.as_vec3(),
                output.animations.get(&(pos - axis)).copied(),
                false,
            ),
            BreakCause::Laser { direction, .. } => (direction.as_vec3(), None, true),
        };
        let relative = |t| {
            let delta = center(pos, motion, t) - center(pos, tool, t);
            if laser {
                delta - axis * delta.dot(axis)
            } else {
                delta
            }
        };
        let delta = relative(0.0);
        let moving = delta.abs().max_element() > 0.001;
        // 钻头模型从底座前伸 0.98 格，侧向半径约 0.44 格；光线穿过格心。
        let extent = if laser {
            Vec3::splat(0.5)
        } else {
            Vec3::splat(0.94) + axis.abs() * 0.04
        };
        // 直线进料直接求接触比例，只有绕轴运动需要沿弧线查找。
        let distance = (delta.abs() / extent).max_element();
        let mut start = 0.0;
        if distance > 1.0 {
            let rotates = |m: BlockMotion| matches!(m.kind, BlockAnimationKind::Rotate { .. });
            if motion.is_some_and(rotates) || tool.is_some_and(rotates) {
                let mut outside = 0.0;
                start = 1.0;
                for _ in 0..10 {
                    let mid = (outside + start) * 0.5;
                    if relative(mid).abs().cmpgt(extent).any() {
                        outside = mid;
                    } else {
                        start = mid;
                    }
                }
            } else {
                start = 1.0 - distance.recip();
            }
        }
        let at_contact = relative(start);
        let normal = if moving {
            let i = at_contact.abs().max_position();
            Vec3::AXES[i] * at_contact[i].signum()
        } else {
            axis
        };
        let end = if let BreakCause::Laser { distance, .. } = event.cause {
            start = start.max(Self::beam_arrival(distance as f32));
            if moving { 1.0 } else { (start + 0.50).min(1.0) }
        } else if moving {
            1.0
        } else {
            0.78
        };
        Self {
            event,
            motion,
            normal,
            start,
            end,
            tool,
            stationary: !moving,
        }
    }

    /// 把从接触到完全裂开的局部进度换算到整回合。
    pub fn time_at(&self, progress: f32) -> f32 {
        self.start + (self.end - self.start) * progress
    }

    /// 光束前沿先逐格穿透，远距离光程压缩到回合前三分之二内。
    pub fn beam_arrival(distance: f32) -> f32 {
        0.68 * distance / (distance + 4.0)
    }

    /// 钻头随底座转向，激光使用命中材料的最后一段光路。
    pub fn axis(&self, p: f32) -> Vec3 {
        match self.event.cause {
            BreakCause::Drill { axis } => {
                let axis = axis.as_vec3();
                if let Some(BlockMotion {
                    kind: BlockAnimationKind::Rotate { clockwise, .. },
                    ..
                }) = self.tool
                {
                    let angle = (1.0 - self.time_at(p)) * std::f32::consts::FRAC_PI_2;
                    Quat::from_rotation_y(if clockwise { angle } else { -angle }) * axis
                } else {
                    axis
                }
            }
            BreakCause::Laser { direction, .. } => direction.as_vec3(),
            BreakCause::Crush { .. } => self.normal,
        }
    }

    /// 取钻头所在格中心或光轴落点；原地生成时让钻尖从入射面开始进刀。
    pub fn tool_center(&self, p: f32) -> Vec3 {
        let t = self.time_at(p);
        let pos = self.event.pos;
        let axis = self.axis(p);
        let material = center(pos, self.motion, t);
        match self.event.cause {
            BreakCause::Drill { .. } if self.stationary => material - axis * (0.98 * (1.0 - p)),
            BreakCause::Drill { .. } => center(pos, self.tool, t),
            BreakCause::Laser { .. } => {
                let origin = grid_to_world(pos);
                origin + axis * (material - origin).dot(axis)
            }
            BreakCause::Crush { .. } => material + self.normal * (0.5 * t),
        }
    }

    /// 将破坏声放在钻刃、光轴或挤压面上。
    pub fn contact(&self, progress: f32) -> Vec3 {
        let origin = self.tool_center(progress);
        if !matches!(self.event.cause, BreakCause::Drill { .. }) {
            return origin;
        }
        let axis = self.axis(progress);
        if axis.dot(self.normal) > 0.5 {
            origin + axis * 0.48
        } else {
            origin - axis * 0.2 + self.normal * 0.38
        }
    }
}
