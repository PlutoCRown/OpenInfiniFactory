use bevy::input_focus::{FocusCause, InputFocus};
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::text::{EditableText, Underline};
use bevy::ui_widgets::TextInput;

use crate::game::ui::components::CONTROL_TEXT;

/// 可编辑名称所在的稳定布局节点。
#[derive(Component, PartialEq)]
#[require(Hovered)]
pub enum NameField {
    Puzzle,
    Solution(String),
    Sign,
    Teleport,
}

/// 临时编辑器只在确认时执行业务提交。
#[derive(Component)]
struct NameEditor {
    input: Entity,
    commit: Option<Box<dyn FnOnce(String, &mut World) + Send + Sync>>,
}

/// 输入期间的清除按钮，保持与铅笔相同的图标尺寸。
#[derive(Component)]
struct ClearName;

/// 当前内联编辑器，供世界快捷键和面板关闭逻辑识别。
#[derive(Resource, Default)]
pub struct InlineTextEditState(Option<Entity>);

impl InlineTextEditState {
    /// 是否有名称或告示正在编辑。
    pub fn is_active(&self) -> bool {
        self.0.is_some()
    }

    /// 取消当前编辑，下一次界面更新会释放输入框。
    pub fn clear(&mut self) {
        self.0 = None;
    }
}

/// 以覆盖层原位编辑，沿用原文字字体，保留父布局尺寸。
pub fn edit_name(
    commands: &mut Commands,
    field: NameField,
    value: String,
    limit: Option<usize>,
    commit: impl FnOnce(String, &mut World) + Send + Sync + 'static,
) {
    commands.queue(move |world: &mut World| {
        let Some(anchor) = world
            .query::<(Entity, &NameField)>()
            .iter(world)
            .find_map(|(e, candidate)| (*candidate == field).then_some(e))
        else {
            return;
        };
        let Some(font) = world.get::<Children>(anchor).and_then(|children| {
            children
                .iter()
                .find_map(|e| world.get::<TextFont>(e).cloned())
        }) else {
            return;
        };
        if let Some(previous) = world.resource::<InlineTextEditState>().0 {
            world.despawn(previous);
        }
        let root = world
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    right: Val::ZERO,
                    top: Val::ZERO,
                    bottom: Val::ZERO,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(246, 249, 246)),
                ZIndex(10),
                ChildOf(anchor),
            ))
            .id();
        let input = world
            .spawn((
                Node {
                    flex_grow: 1.0,
                    flex_basis: Val::ZERO,
                    min_width: Val::ZERO,
                    overflow: Overflow::clip(),
                    ..default()
                },
                EditableText {
                    max_characters: limit,
                    ..EditableText::new(value)
                },
                TextInput,
                font,
                TextColor(CONTROL_TEXT),
                ChildOf(root),
            ))
            .id();
        let close = world
            .resource::<crate::game::ui::components::UiIconAssets>()
            .close
            .clone();
        world.spawn((
            Node {
                width: Val::Px(32.0),
                height: Val::Px(32.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            ClearName,
            Pickable::default(),
            ChildOf(root),
            children![(
                Node {
                    width: Val::Px(16.0),
                    height: Val::Px(16.0),
                    ..default()
                },
                ImageNode {
                    color: CONTROL_TEXT,
                    ..ImageNode::new(close)
                },
                Pickable::IGNORE
            )],
        ));
        world
            .entity_mut(root)
            .observe(|mut click: On<PointerClick>| click.propagate(false))
            .insert(NameEditor {
                input,
                commit: Some(Box::new(commit)),
            });
        world
            .resource_mut::<InputFocus>()
            .set(input, FocusCause::Pressed);
        world.resource_mut::<InlineTextEditState>().0 = Some(root);
    });
}

/// 指针离开输入区即取消，按清除图标时维持输入焦点。
fn inline_pressed(
    mut event: On<PointerPress>,
    mut state: ResMut<InlineTextEditState>,
    parents: Query<&ChildOf>,
    editors: Query<&NameEditor>,
    clear: Query<(), With<ClearName>>,
    mut inputs: Query<&mut EditableText>,
    mut focus: ResMut<InputFocus>,
) {
    let Some(root) = state.0 else { return };
    let target = event.original_event_target();
    if clear.contains(target) {
        if let Ok(editor) = editors.get(root)
            && let Ok(mut input) = inputs.get_mut(editor.input)
        {
            input.clear();
            focus.set(editor.input, FocusCause::Pressed);
        }
        event.propagate(false);
    } else if target != root && !parents.iter_ancestors(target).any(|e| e == root) {
        state.clear();
    }
}

/// 输入法组合中保留回车给候选词，失焦或 Escape 则丢弃草稿。
fn update_editors(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    mut state: ResMut<InlineTextEditState>,
    mut editors: Query<(Entity, &mut NameEditor)>,
    inputs: Query<&EditableText>,
) {
    if state.0.is_some_and(|e| !editors.contains(e)) {
        state.clear();
    }
    for (root, mut editor) in &mut editors {
        let Ok(input) = inputs.get(editor.input) else {
            continue;
        };
        let active = state.0 == Some(root);
        let focused = focus.get() == Some(editor.input);
        let submit = focused
            && active
            && !input.is_composing()
            && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter));
        if active
            && focused
            && !submit
            && (input.is_composing() || !keys.just_pressed(KeyCode::Escape))
        {
            continue;
        }
        if submit && let Some(commit) = editor.commit.take() {
            let value = input.value().to_string();
            commands.queue(move |world: &mut World| commit(value, world));
        }
        if focused {
            focus.clear();
        }
        if active {
            state.clear();
        }
        commands.entity(root).try_despawn();
    }
}

/// 文字与铅笔所在热区共享下划线反馈。
fn underline_names(
    mut commands: Commands,
    fields: Query<(Entity, &Hovered), (With<NameField>, Changed<Hovered>)>,
    children: Query<&Children>,
    labels: Query<(), With<Text>>,
) {
    for (field, hover) in &fields {
        for e in children
            .iter_descendants(field)
            .filter(|e| labels.contains(*e))
        {
            if hover.get() {
                commands.entity(e).insert(Underline);
            } else {
                commands.entity(e).try_remove::<Underline>();
            }
        }
    }
}

/// 注册输入焦点和内联编辑生命周期。
pub fn register_inline_edit(app: &mut App) {
    app.init_resource::<InlineTextEditState>()
        .add_observer(inline_pressed)
        .add_systems(PostUpdate, (update_editors, underline_names));
}

/// 只将主指针点击解释为控件操作。
pub fn primary_click(click: &mut On<PointerClick>) -> bool {
    click.button == PointerButton::Primary
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 原位输入沿用字号，失焦取消，回车提交一次。
    #[test]
    fn inline_name_keeps_font_and_commits_only_on_enter() {
        let mut app = App::new();
        register_inline_edit(&mut app);
        app.init_resource::<InputFocus>()
            .init_resource::<ButtonInput<KeyCode>>();
        app.insert_resource(crate::game::ui::components::UiIconAssets {
            rules: default(),
            edit: default(),
            close: default(),
            delete: default(),
            crosshair: default(),
        });
        let anchor = app
            .world_mut()
            .spawn((NameField::Sign, Node::default()))
            .id();
        app.world_mut().spawn((
            Text::new("old"),
            TextFont {
                font_size: FontSize::Px(27.0),
                ..default()
            },
            ChildOf(anchor),
        ));
        for submit in [false, true] {
            edit_name(
                &mut app.world_mut().commands(),
                NameField::Sign,
                "old".into(),
                Some(24),
                move |value, world| {
                    world.entity_mut(anchor).insert(Name::new(value));
                },
            );
            app.world_mut().flush();
            let input = app.world().resource::<InputFocus>().get().unwrap();
            assert_eq!(
                app.world().get::<TextFont>(input).unwrap().font_size,
                FontSize::Px(27.0)
            );
            app.world_mut()
                .get_mut::<EditableText>(input)
                .unwrap()
                .editor_mut()
                .set_text("new");
            if submit {
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::Enter);
            } else {
                app.world_mut().resource_mut::<InputFocus>().clear();
            }
            app.update();
            assert!(!app.world().resource::<InlineTextEditState>().is_active());
            assert_eq!(
                app.world().get::<Name>(anchor).map(Name::as_str),
                submit.then_some("new")
            );
        }
    }
}
