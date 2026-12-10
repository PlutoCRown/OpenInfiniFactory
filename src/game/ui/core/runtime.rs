use bevy::prelude::*;

use crate::game::state::UiPanelId;

/// 主菜单当前页面。
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StartMenuPage {
    #[default]
    Main,
    SaveList,
}

/// 游玩期间可叠加在 HUD 上的标准覆盖层。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiOverlay {
    Inventory,
    Pause,
}

/// 覆盖层关闭结果；功能插件各自处理关闭后的业务。
#[derive(Event)]
pub struct OverlayClosed(pub UiOverlay);

/// 当前唯一允许打开的模态框种类。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiModal {
    LevelComplete,
    ConfirmNextLevel,
    Confirm,
    TextPrompt,
}

/// 导航栈中的面板会话。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct UiPanelSession {
    panel: UiPanelId,
    block: Option<IVec3>,
    entity: Entity,
}

/// 教程面板当前展示到的位置。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TutorialSession {
    pub tutorial: String,
    pub step: usize,
}

/// UI 宿主持有的实体挂载登记；页面意图仅由 UiNavigation 决定。
#[derive(Resource, Default)]
pub struct UiMountState {
    pub main_menu: Option<Entity>,
    pub save_list: Option<Entity>,
    pub session_busy: Option<Entity>,
    pub pause: Option<Entity>,
    /// 教程的全屏遮罩和可拖动面板。
    pub tutorial: Option<(Entity, Entity)>,
}

/// UI 唯一权威导航状态；实体挂载只是它的渲染结果。
#[derive(Resource, Debug, Default)]
pub struct UiNavigation {
    start_menu: StartMenuPage,
    overlay: Option<UiOverlay>,
    panels: Vec<UiPanelSession>,
    modal: Option<UiModal>,
    tutorial: Option<TutorialSession>,
}

impl UiNavigation {
    pub fn start_menu(&self) -> StartMenuPage {
        self.start_menu
    }

    pub fn show_start_menu(&mut self, page: StartMenuPage) {
        self.start_menu = page;
    }

    pub fn is_paused(&self) -> bool {
        self.overlay == Some(UiOverlay::Pause)
    }

    pub fn is_inventory_open(&self) -> bool {
        self.overlay == Some(UiOverlay::Inventory)
    }

    pub fn open_pause(&mut self) {
        self.overlay = Some(UiOverlay::Pause);
    }

    pub fn close_pause(&mut self) {
        self.close_overlay(UiOverlay::Pause);
    }

    pub fn toggle_pause(&mut self) -> bool {
        if self.is_paused() {
            self.close_pause();
            false
        } else {
            self.open_pause();
            true
        }
    }

    pub fn open_inventory(&mut self) {
        self.overlay = Some(UiOverlay::Inventory);
    }

    pub fn close_inventory(&mut self) {
        self.close_overlay(UiOverlay::Inventory);
    }

    pub fn active_play(&self) -> bool {
        self.overlay.is_none()
            && self.tutorial.is_none()
            && self.panels.is_empty()
            && self.modal.is_none()
    }

    /// 每类面板只保留最上层的实例，同时替换导航和挂载实体。
    pub(crate) fn mount_panel(
        &mut self,
        commands: &mut Commands,
        root: Option<Entity>,
        panel: UiPanelId,
        block: Option<IVec3>,
        build: impl FnOnce(&mut ChildSpawnerCommands),
    ) {
        let Some(root) = root else { return };
        if let Some(index) = self
            .panels
            .iter()
            .position(|s| s.panel.is_settings() == panel.is_settings())
        {
            self.remove_panel(commands, index);
        }
        let entity = super::host::mount_view(commands, root, build);
        self.panels.push(UiPanelSession {
            panel,
            block,
            entity,
        });
    }

    /// 销毁指定层面板和它的全部浮层。
    fn remove_panel(&mut self, commands: &mut Commands, index: usize) {
        commands
            .entity(self.panels.remove(index).entity)
            .try_despawn();
    }

    /// 关闭当前顶层面板。
    pub(crate) fn close_panel(&mut self, commands: &mut Commands) {
        if let Some(index) = self.top_modal_layer() {
            self.remove_panel(commands, index);
        }
    }

    pub fn active_panel(&self) -> Option<UiPanelId> {
        self.panels.last().map(|session| session.panel)
    }

    /// 普通设置可以从主菜单或暂停页打开。
    pub fn is_settings_open(&self) -> bool {
        self.active_panel() == Some(UiPanelId::Settings)
    }

    /// 存档草稿独立绑定自己的设置页。
    pub fn is_save_settings_open(&self) -> bool {
        self.active_panel() == Some(UiPanelId::SaveSettings)
    }

    /// 只有方块面板绑定世界坐标。
    pub fn active_block_pos(&self) -> Option<IVec3> {
        self.panels.last()?.block
    }

    pub fn panel_layer(&self, panel: UiPanelId) -> Option<usize> {
        self.panels
            .iter()
            .position(|session| session.panel == panel)
    }

    pub fn top_modal_layer(&self) -> Option<usize> {
        self.panels.len().checked_sub(1)
    }

    /// 命名时把快捷键交由文本编辑器处理。
    pub fn prompt_open(&self) -> bool {
        self.modal == Some(UiModal::TextPrompt)
    }

    pub fn modal(&self) -> Option<UiModal> {
        self.modal
    }

    pub fn open_modal(&mut self, modal: UiModal) {
        self.modal = Some(modal);
    }

    pub fn close_modal(&mut self) {
        self.modal = None;
    }

    pub fn tutorial(&self) -> Option<&TutorialSession> {
        self.tutorial.as_ref()
    }

    pub fn open_tutorial(&mut self, tutorial: impl Into<String>) {
        self.overlay = None;
        self.tutorial = Some(TutorialSession {
            tutorial: tutorial.into(),
            step: 0,
        });
    }

    pub fn set_tutorial_step(&mut self, step: usize) {
        if let Some(tutorial) = self.tutorial.as_mut() {
            tutorial.step = step;
        }
    }

    pub fn close_tutorial(&mut self) {
        self.tutorial = None;
    }

    /// 仅关闭当前可见的背包或暂停层，教程单独维护进度。
    fn close_overlay(&mut self, overlay: UiOverlay) {
        if self.overlay == Some(overlay) {
            self.overlay = None;
        }
    }
}
