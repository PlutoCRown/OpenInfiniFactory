//! 虚拟遥感布局编辑界面

use bevy::picking::prelude::PointerDrag;
use bevy::prelude::*;

use crate::game::ui::components::{
    BUTTON_BORDER_X, auto_width_button, localized_text, overlay_node, raised_border,
    ui_logical_bounds,
};
use crate::game::ui::core::confirm_dialog::{ConfirmProps, ConfirmResult};
use crate::game::ui::core::host::{PlayingUiRootEntity, UiRootEntity};

use crate::shared::config::{
    GameConfig, VirtualControlAnchor, VirtualControlId, VirtualControlsLayout, save_config,
};
use crate::shared::i18n::I18n;
use crate::shared::touch_profile::TouchProfile;

use super::Target;
use super::spawn::{guide, spawn_virtual_remote};

/// 布局编辑层叠在设置/主菜单之上
pub const EDITOR_Z: i32 = 50_000;
/// 最小缩放比例。
pub(super) const SCALE_MIN: f32 = 0.4;
/// 最大缩放比例。
const SCALE_MAX: f32 = 2.5;

/// 只在编辑界面存在时保存挂载位置、布局草稿和触摸状态。
#[derive(Resource)]
pub struct VirtualLayoutEditor {
    root: Entity,
    pub(super) layout: VirtualControlsLayout,
    pub(super) selected: Option<VirtualControlId>,
    dirty: bool,
    scale_origin: Option<(f32, f32)>,
    moving: bool,
}

impl VirtualLayoutEditor {
    /// 切换选中控件时结束上一次拖动。
    fn select(&mut self, selected: Option<VirtualControlId>) {
        self.selected = selected;
        self.scale_origin = None;
        self.moving = false;
    }
}

/// 选择变化时一起刷新的编辑器控件。
#[derive(Component)]
pub(super) enum EditorSection {
    Fill,
    Hint,
    Scale,
}

/// 打开遥感布局编辑
pub fn open_virtual_layout_editor(world: &mut World) {
    let touch = *world.resource::<TouchProfile>();
    if !touch.enabled {
        return;
    }
    let layout = world.resource::<GameConfig>().virtual_controls.clone();
    if let Some(mut editor) = world.get_resource_mut::<VirtualLayoutEditor>() {
        editor.layout = layout;
        editor.dirty = false;
        editor.select(None);
        return;
    }

    // 优先挂在当前 UI 根下（设置从主菜单开时用 UiRoot；游玩中用 PlayingUiRoot）
    let parent = world
        .get_resource::<PlayingUiRootEntity>()
        .map(|r| r.0)
        .or_else(|| world.get_resource::<UiRootEntity>().map(|r| r.0));

    let mut commands = world.commands();
    let mut root = commands.spawn((
        overlay_node(),
        BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.82)),
        GlobalZIndex(EDITOR_Z),
        Pickable::IGNORE,
    ));
    if let Some(parent) = parent {
        root.insert(ChildOf(parent));
    }
    let root = root
        .with_children(|parent| spawn_editor_layers(parent, &touch))
        .id();
    commands.insert_resource(VirtualLayoutEditor {
        root,
        layout,
        dirty: false,
        selected: None,
        scale_origin: None,
        moving: false,
    });
}

/// 生成编辑层、定位辅助与工具栏。
fn spawn_editor_layers(parent: &mut ChildSpawnerCommands, touch: &TouchProfile) {
    parent.spawn((overlay_node(), Target::Look, Pickable::default()));
    spawn_virtual_remote(parent, touch, true);
    spawn_crosshair(parent);
    spawn_editor_chrome(parent);

    parent.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: px(72),
            right: px(16),
            max_width: px(420),
            ..default()
        },
        localized_text("virtual.layout_hint", 16.0, Color::srgb(0.9, 0.92, 0.94)),
        Pickable::IGNORE,
        GlobalZIndex(EDITOR_Z + 20),
    ));
}

/// 三个独立图元按自身中心对齐，不额外创建全屏拾取层。
fn spawn_crosshair(parent: &mut ChildSpawnerCommands) {
    let line = Color::srgba(0.95, 0.95, 0.98, 0.55);
    for (w, h, r, color) in [
        (28., 2., 0., line),
        (2., 28., 0., line),
        (6., 6., 3., Color::srgba(1.0, 0.85, 0.35, 0.85)),
    ] {
        parent.spawn((
            guide(Val2::percent(50., 50.), Val2::px(w, h), px(r), color),
            GlobalZIndex(EDITOR_Z + 2),
        ));
    }
}

/// 创建工具栏、提示和缩放滑条。
fn spawn_editor_chrome(parent: &mut ChildSpawnerCommands) {
    let label = |key| {
        (
            localized_text(key, 14.0, Color::srgb(0.88, 0.9, 0.92)),
            Pickable::IGNORE,
        )
    };
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                // 在默认模拟按键行下方留出可拖动空间。
                top: Val::VMin(17.),
                left: px(12),
                align_items: AlignItems::Center,
                column_gap: px(10),
                padding: UiRect::all(px(6)),
                border: UiRect::all(Val::Px(BUTTON_BORDER_X)),
                border_radius: BorderRadius::all(px(8)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.12, 0.14, 0.16, 0.92)),
            raised_border(),
            GlobalZIndex(EDITOR_Z + 20),
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            for (key, action) in [
                ("virtual.layout_exit", Target::Exit),
                ("virtual.layout_save", Target::Save),
                ("virtual.layout_reset", Target::Reset),
            ] {
                bar.spawn((auto_width_button(32.0), action))
                    .with_child((localized_text(key, 14.0, Color::WHITE), Pickable::IGNORE));
            }
            bar.spawn((label("virtual.layout_select_control"), EditorSection::Hint));
            bar.spawn((
                Node {
                    display: Display::None,
                    align_items: AlignItems::Center,
                    column_gap: px(10),
                    ..default()
                },
                EditorSection::Scale,
                Pickable::IGNORE,
            ))
            .with_children(|controls| {
                controls.spawn(label("virtual.layout_scale"));
                controls
                    .spawn((
                        Node {
                            width: px(320),
                            height: px(28),
                            padding: UiRect::all(px(3)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(4)),
                            justify_content: JustifyContent::FlexStart,
                            align_items: AlignItems::Stretch,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.22, 0.24, 0.26)),
                        BorderColor::all(Color::srgb(0.4, 0.42, 0.45)),
                        Target::Scale,
                        Pickable::default(),
                    ))
                    .with_child((
                        Node {
                            width: percent(50),
                            height: percent(100),
                            border_radius: BorderRadius::all(px(2)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.32, 0.62, 0.72)),
                        EditorSection::Fill,
                        Pickable::IGNORE,
                    ));
            });
        });
}

/// 关闭布局编辑（不写盘）
pub fn exit_virtual_layout_editor(world: &mut World) {
    if let Some(editor) = world.remove_resource::<VirtualLayoutEditor>() {
        let _ = world.try_despawn(editor.root);
    }
}

/// 保存草稿并清除待保存状态。
fn save_draft_to_config(world: &mut World) {
    let Some(mut editor) = world.get_resource_mut::<VirtualLayoutEditor>() else {
        return;
    };
    editor.dirty = false;
    let layout = editor.layout.clone();
    world.resource_mut::<GameConfig>().virtual_controls = layout;
    save_config(world.resource::<GameConfig>());
}

/// 把缩放比例转换为滑条百分比。
fn scale_to_percent(scale: f32) -> f32 {
    ((scale - SCALE_MIN) / (SCALE_MAX - SCALE_MIN) * 100.0).clamp(0.0, 100.0)
}

impl VirtualLayoutEditor {
    /// 编辑时，空白、操作键和滑条均使用同一套命中目标。
    pub(super) fn press(&mut self, target: Target, x: f32, locale: &I18n, commands: &mut Commands) {
        use Target::*;
        match target {
            Look => self.select(None),
            Button(id) => self.select(Some(id)),
            Scale => {
                self.scale_origin = self.selected.map(|id| (x, self.layout.transform(id).scale))
            }
            Save => commands.queue(save_draft_to_config),
            Exit if !self.dirty => commands.queue(exit_virtual_layout_editor),
            Exit | Reset => {
                let exit = target == Exit;
                let (message, confirm) = if exit {
                    (
                        "virtual.layout_unsaved_exit",
                        "virtual.layout_save_and_exit",
                    )
                } else {
                    ("virtual.layout_reset_confirm", "virtual.layout_reset")
                };
                let props = ConfirmProps::new(
                    locale,
                    message,
                    confirm,
                    exit.then_some("virtual.layout_discard_and_exit"),
                );
                props.open(commands, move |result, world| match result {
                    ConfirmResult::Confirmed if !exit => {
                        if let Some(mut editor) = world.get_resource_mut::<VirtualLayoutEditor>() {
                            editor.layout = default();
                            editor.dirty = true;
                            editor.select(None);
                        }
                    }
                    ConfirmResult::Confirmed => {
                        save_draft_to_config(world);
                        exit_virtual_layout_editor(world);
                    }
                    ConfirmResult::Extra if exit => exit_virtual_layout_editor(world),
                    _ => {}
                });
            }
        }
    }

    /// 缩放相对于落指处计算，位移方向按按钮固定锚点换算。
    pub(super) fn drag(
        &mut self,
        target: Target,
        drag: &PointerDrag,
        node: &ComputedNode,
        ui: &UiGlobalTransform,
        unit: f32,
    ) {
        let Some(id) = self.selected else { return };
        let mut transform = self.layout.transform(id);
        if target == Target::Scale {
            let Some((x, start)) = self.scale_origin else {
                return;
            };
            let width = ui_logical_bounds(node, ui).width();
            if width <= 1.0 {
                return;
            }
            let progress = scale_to_percent(start) / 100.0 + (drag.pointer.position.x - x) / width;
            transform.scale = SCALE_MIN + progress.clamp(0.0, 1.0) * (SCALE_MAX - SCALE_MIN);
        } else if let Target::Button(key) = target {
            if key != id || !self.moving {
                self.select(Some(key));
                self.moving = true;
                return;
            }
            let delta = drag.delta / unit;
            use VirtualControlAnchor::*;
            let anchor = id.anchor();
            transform.offset_x = match anchor {
                BottomCenter => transform.offset_x + delta.x,
                TopLeft | BottomLeft => (transform.offset_x + delta.x).max(0.0),
                _ => (transform.offset_x - delta.x).max(0.0),
            };
            let dy = if matches!(anchor, TopLeft | TopRight | TopRightColumn) {
                delta.y
            } else {
                -delta.y
            };
            transform.offset_y = (transform.offset_y + dy).max(0.0);
        } else {
            return;
        }
        self.layout.set_transform(id, transform);
        self.dirty = true;
    }
}

/// 编辑器只同步工具栏，预览控件和游玩界面共用布局系统。
pub fn update_layout_editor_ui(
    editor: Option<Res<VirtualLayoutEditor>>,
    mut sections: Query<(&EditorSection, &mut Node)>,
) {
    let Some(editor) = editor else { return };
    if !editor.is_changed() {
        return;
    }
    let scale = editor
        .selected
        .map(|id| scale_to_percent(editor.layout.transform(id).scale));
    for (section, mut node) in &mut sections {
        use crate::game::ui::components::form::show_if;
        match section {
            EditorSection::Fill => node.width = percent(scale.unwrap_or_default()),
            EditorSection::Scale => show_if(&mut node, scale.is_some()),
            EditorSection::Hint => show_if(&mut node, scale.is_none()),
        }
    }
}
