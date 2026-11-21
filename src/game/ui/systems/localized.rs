use bevy::prelude::*;

use crate::game::ui::types::LocalizedText;
use crate::shared::i18n::I18n;

/// 语言表更新时重新翻译现有的静态标签。
pub fn update_localized_ui(locale: Res<I18n>, mut labels: Query<(&LocalizedText, &mut Text)>) {
    if !locale.is_changed() {
        return;
    }
    for (localized, mut text) in &mut labels {
        let next = locale.t(localized.key);
        if text.0 != next {
            text.0.clear();
            text.0.push_str(next);
        }
    }
}

/// 多个游戏实例挂载同一个标签时应当立即显示各自的语言。
#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::i18n::Language;

    /// 不建立 UI 作用域也能初始化文案，并响应本实例语言表的替换。
    #[test]
    fn labels_use_their_own_world_on_insert_and_language_change() {
        let mut chinese = App::new();
        let mut english = App::new();
        let label = |app: &mut App, language| {
            app.insert_resource(I18n::new(language))
                .add_systems(Update, update_localized_ui);
            app.world_mut()
                .spawn((
                    Text::default(),
                    LocalizedText {
                        key: "button.cancel",
                    },
                ))
                .id()
        };
        let a = label(&mut chinese, Language::ChineseSimplified);
        let b = label(&mut english, Language::English);
        let english_text = english.world().get::<Text>(b).unwrap().0.clone();
        assert_eq!(
            english_text,
            english.world().resource::<I18n>().t("button.cancel")
        );
        assert_eq!(
            chinese.world().get::<Text>(a).unwrap().as_str(),
            chinese.world().resource::<I18n>().t("button.cancel")
        );
        assert_ne!(
            chinese.world().get::<Text>(a).unwrap().as_str(),
            english_text
        );
        chinese
            .insert_resource(I18n::new(Language::English))
            .update();
        assert_eq!(
            chinese.world().get::<Text>(a).unwrap().as_str(),
            english_text
        );
    }
}
