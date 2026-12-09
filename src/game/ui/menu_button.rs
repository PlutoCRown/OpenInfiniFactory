//! 同质菜单按钮：声明式 `label_key` + `on_click`，spawn 与 handler 共用同一张表。

use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;

use crate::game::ui::access::ui_font;
use crate::game::ui::components::{
    ButtonKind, ButtonSkin, CONTROL_TEXT, default_font_size, full_width_button,
};
use crate::game::ui::core::text_input::primary_click;
use crate::game::ui::types::LocalizedText;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Message)]
pub struct MenuButtonClick {
    pub set: MenuButtonSet,
    pub index: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MenuButtonSet {
    StartMenu,
    PauseMenu,
}

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub struct MenuButtonMarker {
    pub set: MenuButtonSet,
    pub index: u8,
}

/// 主菜单使用宽大粗体操作按钮，暂停菜单继续使用紧凑尺寸。
pub fn spawn_menu_button(
    parent: &mut ChildSpawnerCommands,
    set: MenuButtonSet,
    index: u8,
    label_key: &'static str,
) {
    let is_main = set == MenuButtonSet::StartMenu;
    let quit = label_key == "button.quit_game";
    let height = if is_main && !quit { 50.0 } else { 34.0 };
    let kind = if quit {
        ButtonKind::Destructive
    } else if index == 0 {
        ButtonKind::Positive
    } else {
        ButtonKind::Standard
    };

    parent
        .spawn((
            full_width_button(height),
            MenuButtonMarker { set, index },
            ButtonSkin { kind, ..default() },
        ))
        .with_children(|button| {
            if !is_main {
                let symbol = match label_key {
                    "button.resume" => "▷",
                    "button.toggle_builder_mode" => "⇄",
                    "button.save_world" => "▣",
                    "button.export_as_puzzle" | "button.save_as_new_puzzle" => "↗",
                    "button.reset_solution" => "↺",
                    "button.settings" => "⚙",
                    "button.save_settings" => "◩",
                    _ => "←",
                };
                button.spawn((
                    crate::game::ui::components::text(symbol, 16.0, CONTROL_TEXT),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(14.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            button.spawn((
                Text::default(),
                TextFont {
                    font: ui_font().into(),
                    font_size: default_font_size(if is_main { 18.0 } else { 16.0 }),
                    weight: if is_main {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    },
                    ..default()
                },
                TextColor(CONTROL_TEXT),
                LocalizedText { key: label_key },
            ));
        });
}

pub fn on_menu_button_click(
    mut click: On<PointerClick>,
    mut writer: MessageWriter<MenuButtonClick>,
    navigation: Res<crate::game::ui::core::UiNavigation>,
    markers: Query<&MenuButtonMarker>,
) {
    if navigation.modal().is_some() || !primary_click(&mut click) {
        return;
    }
    let Ok(marker) = markers.get(click.entity) else {
        return;
    };
    click.propagate(false);
    writer.write(MenuButtonClick {
        set: marker.set,
        index: marker.index,
    });
}

pub fn register_menu_button_clicks(app: &mut App) {
    app.add_message::<MenuButtonClick>()
        .add_observer(on_menu_button_click);
}
