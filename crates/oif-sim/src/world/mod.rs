//! 模拟世界：朝向与方块网格状态

pub mod direction;
pub mod grid;

pub use direction::Facing;
pub use grid::WorldBlocks;

/// 按首次发现顺序遍历连通分量，重复入队和环路由同一访问表处理。
pub(crate) fn connected<T: Copy + Eq + std::hash::Hash>(
    seeds: impl IntoIterator<Item = T>,
    mut visit: impl FnMut(T, &mut dyn FnMut(T)),
) -> std::collections::HashSet<T> {
    let mut seen = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    for seed in seeds {
        if seen.insert(seed) {
            queue.push_back(seed);
        }
    }
    while let Some(node) = queue.pop_front() {
        visit(node, &mut |next| {
            if seen.insert(next) {
                queue.push_back(next);
            }
        });
    }
    seen
}
