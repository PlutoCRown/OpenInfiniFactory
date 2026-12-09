use bevy::prelude::*;

use super::super::types::LocalizedText;

const DEFAULT_BUTTON_SCALE: f32 = 1.2;
const DEFAULT_TEXT_SCALE: f32 = 1.5;

pub fn default_font_size(font_size: f32) -> FontSize {
    FontSize::Px(font_size * DEFAULT_TEXT_SCALE)
}

pub fn default_button_size(size: f32) -> f32 {
    size * DEFAULT_BUTTON_SCALE
}

pub fn text(value: impl Into<String>, font_size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: default_font_size(font_size),
            ..default()
        },
        TextColor(color),
    )
}

/// 绑定静态文案键，实体插入时从所属游戏实例的语言表填入文字。
pub fn localized_text(
    key: &'static str,
    font_size: f32,
    color: Color,
) -> (impl Bundle, LocalizedText) {
    (text("", font_size, color), LocalizedText { key })
}

/// 为有解释文案的表单项添加可悬停的问号。
pub fn spawn_help(parent: &mut ChildSpawnerCommands, key: &'static str) {
    let description_key = match key {
        "save_settings.sky_presets" => "save_settings.sky_presets_hint",
        "save_settings.light_direction" => "help.light_direction",
        "panel.offset" => "help.generator_offset",
        "settings.render_scale" => "help.render_scale",
        "settings.reflections" => "help.reflections",
        _ => return,
    };
    parent
        .spawn((
            Node {
                width: Val::Px(21.0),
                height: Val::Px(21.0),
                margin: UiRect::left(Val::Px(5.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::MAX,
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(super::panel::STATUS_TEXT),
            crate::game::ui::types::HoverTooltip {
                name_key: key,
                description_key,
            },
            Pickable::default(),
        ))
        .with_child((text("?", 10.0, super::panel::STATUS_TEXT), Pickable::IGNORE));
}
