//! 通用界面资源、文字刷新与各业务显示系统。
use super::components::UiAssets;
use crate::game::ui::types::LocalizedText;
use crate::shared::i18n::I18n;
use bevy::prelude::*;

/// 准星命中方块时共用的悬浮名牌。
pub(super) mod nametag;
// 游戏内 HUD 显示系统。
mod hud;
// 浮动面板交互与层级系统。
mod panels;
// 游戏状态栏文本系统。
/// 游玩时的模拟状态卡片。
mod simulation_panel;
mod status;
pub use hud::update_hud_visibility;
pub use panels::{
    PanelCloseDeps, dismiss_dropdowns_on_outside_click, panel_close_clicked, panel_drag_ended,
    panel_drag_started, panel_dragged, update_panel_visibility,
};
pub(super) use simulation_panel::{SimulationPanel, update_simulation_panel};
pub use status::update_status_ui;

/// 启动时加载共享字体与图标。
pub fn load_ui_assets(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(UiAssets {
        font: asset_server.load("fonts/MiSansVF.ttf"),
        crosshair: asset_server.load("ui/icons/crosshair.png"),
        edit: asset_server.load("ui/icons/edit.png"),
        delete: asset_server.load("ui/icons/delete.png"),
        close: asset_server.load("ui/icons/close.png"),
        pause_resume: asset_server.load("ui/icons/pause-resume.png"),
        pause_toggle_mode: asset_server.load("ui/icons/pause-toggle-mode.png"),
        pause_save: asset_server.load("ui/icons/pause-save.png"),
        pause_save_as: asset_server.load("ui/icons/pause-save-as.png"),
        pause_export: asset_server.load("ui/icons/pause-export.png"),
        pause_reset: asset_server.load("ui/icons/pause-reset.png"),
        pause_settings: asset_server.load("ui/icons/pause-settings.png"),
        pause_scene: asset_server.load("ui/icons/pause-scene.png"),
        pause_back: asset_server.load("ui/icons/pause-back.png"),
        touch_jump: asset_server.load("ui/icons/touch-jump.png"),
        touch_place: asset_server.load("ui/icons/touch-place.png"),
        touch_inventory: asset_server.load("ui/icons/touch-inventory.png"),
        touch_menu: asset_server.load("ui/icons/touch-menu.png"),
        touch_stop: asset_server.load("ui/icons/touch-stop.png"),
        touch_step: asset_server.load("ui/icons/touch-step.png"),
        touch_fast: asset_server.load("ui/icons/touch-fast.png"),
        touch_rotate: asset_server.load("ui/icons/touch-rotate.png"),
    });
}

/// 普通文字和输入框使用相同字体，调试层保留专用字体。
pub fn apply_ui_font(
    assets: Res<UiAssets>,
    mut text_query: Query<
        &mut TextFont,
        (
            Or<(Added<Text>, Added<bevy::text::EditableText>)>,
            Without<crate::game::systems::debug::DebugText>,
        ),
    >,
) {
    for mut font in &mut text_query {
        font.font = assets.font.clone().into();
    }
}

/// 语言表更新时重新翻译现有的静态标签。
pub fn update_localized_ui(locale: Res<I18n>, mut labels: Query<(&LocalizedText, &mut Text)>) {
    if !locale.is_changed() {
        return;
    }
    for (localized, mut text) in &mut labels {
        let next = locale.t(localized.key);
        if text.0 != next {
            next.clone_into(&mut text.0);
        }
    }
}
