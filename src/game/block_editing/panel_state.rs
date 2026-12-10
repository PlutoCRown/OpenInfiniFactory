use super::spec::Slot;
use bevy::prelude::*;

/// 当前打开的方块下拉框，直接保留目标槽及对应附着面。
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub struct OpenBlockPanelDropdown(pub(crate) Option<Slot>);

impl OpenBlockPanelDropdown {
    /// 同一个槽位再次点击时收起菜单。
    pub(crate) fn toggle(&mut self, slot: Slot) {
        self.0 = (self.0 != Some(slot)).then_some(slot);
    }

    /// 关闭当前面板的下拉菜单。
    pub fn close(&mut self) {
        self.0 = None;
    }
}
