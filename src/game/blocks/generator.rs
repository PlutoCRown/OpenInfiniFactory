use crate::game::block_editing::spec::Field;
use crate::game::world::grid::{GeneratorMode, WorldBlocks};
use bevy::prelude::*;

/// 修改模式及步进值，周期缩短时将偏移归一到新周期内。
pub(crate) fn step(world: &mut WorldBlocks, pos: IVec3, field: Field, forward: bool) {
    use GeneratorMode::{Link, Period};
    let mut settings = world.generator_settings(pos);
    let anchors = || {
        world
            .stored_acceptor_structures()
            .iter()
            .filter_map(|structure| structure.positions.first().copied())
    };
    let advance = |value: u64| {
        if forward {
            value + 1
        } else {
            value.saturating_sub(1)
        }
    };
    match (field, &mut settings.mode) {
        (Field::Mode, Period { .. }) if forward => {
            settings.mode = Link {
                anchor: anchors().next(),
            }
        }
        (Field::Mode, Link { .. }) if !forward => {
            settings.mode = Period {
                period: crate::game::blocks::DEFAULT_GENERATOR_PERIOD,
                offset: 0,
            }
        }
        (Field::Period, Period { period, offset }) => {
            *period = advance(*period).clamp(1, 120);
            *offset %= *period;
        }
        (Field::Offset, Period { period, offset }) => *offset = advance(*offset) % (*period).max(1),
        (Field::Acceptor, Link { anchor }) => {
            let candidates: Vec<_> = anchors().collect();
            let len = candidates.len();
            let current = candidates.iter().position(|pos| Some(*pos) == *anchor);
            let next = current.map_or(0, |i| {
                if forward {
                    (i + 1) % len
                } else {
                    (i + len - 1) % len
                }
            });
            *anchor = candidates.get(next).copied();
        }
        _ => return,
    }
    world.set_generator_settings(pos, settings);
}
