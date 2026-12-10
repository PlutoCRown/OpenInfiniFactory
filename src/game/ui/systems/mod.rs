//! 通用界面资源、文字刷新与各业务显示系统。
use super::components::{UiAssets, create_ui_rules};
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
mod status;
pub use hud::update_hud_visibility;
pub use panels::{
    PanelCloseDeps, dismiss_dropdowns_on_outside_click, panel_close_clicked, panel_drag_ended,
    panel_drag_started, panel_dragged, update_panel_visibility,
};
pub use status::update_status_ui;

/// 启动时加载共享字体、图标与列表底纹。
pub fn load_ui_assets(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
) {
    commands.insert_resource(UiAssets {
        font: asset_server.load("fonts/MiSansVF.ttf"),
        rules: create_ui_rules(&mut images),
        crosshair: asset_server.load("ui/icons/crosshair.png"),
        edit: asset_server.load("ui/icons/edit.png"),
        delete: asset_server.load("ui/icons/delete.png"),
        close: asset_server.load("ui/icons/close.png"),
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
