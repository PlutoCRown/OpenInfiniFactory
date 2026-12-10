use crate::game::block_editing::spec::Slot;
use bevy::prelude::*;

use super::preview::{self, GoalFacePopup, GoalPreview, GoalPreviewImage, PREVIEW_ASPECT};

use crate::game::ui::components::localized_text;
use crate::game::ui::features::block_panels::BlockPanelSystems;
use crate::game::world::grid::{GoalSettings, WorldBlocks};

/// 在面板顶部挂载离屏画面和按面出现的附着选项。
pub(crate) fn spawn_preview_panel(panel: &mut ChildSpawnerCommands, layer: Entity) {
    panel
        .spawn((
            ImageNode::default(),
            Node {
                width: Val::Percent(100.0),
                aspect_ratio: Some(PREVIEW_ASPECT),
                flex_shrink: 0.0,
                border_radius: BorderRadius::all(Val::Px(6.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            Pickable::default(),
            GoalPreviewImage,
        ))
        .observe(preview::preview_pressed)
        .observe(preview::preview_dragged)
        .observe(preview::preview_clicked)
        .with_children(|viewport| {
            viewport
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        width: Val::Px(180.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                        column_gap: Val::Px(12.0),
                        justify_content: JustifyContent::Center,
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.105, 0.13, 0.98)),
                    BorderColor::all(Color::srgb(0.31, 0.41, 0.47)),
                    GoalFacePopup,
                ))
                .with_children(|popup| {
                    for (key, slot) in [
                        ("panel.stamp", Slot::GoalStamp(0)),
                        ("panel.paint", Slot::GoalPaint(0)),
                    ] {
                        spawn_attachment_column(popup, key, slot, layer);
                    }
                });
        });
    panel.spawn((
        localized_text("goal.preview_hint", 12.0, Color::srgb(0.72, 0.78, 0.82)),
        Pickable::IGNORE,
    ));
}

/// 将浮层里的附着槽和对应说明垂直对齐。
fn spawn_attachment_column(
    popup: &mut ChildSpawnerCommands,
    key: &'static str,
    slot: Slot,
    layer: Entity,
) {
    popup
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|column| {
            column.spawn((localized_text(key, 12.0, Color::WHITE), Pickable::IGNORE));
            slot.spawn(column, layer);
        });
}

/// 注册验收预览与面板专用更新。
pub fn register(app: &mut App) {
    app.init_resource::<GoalPreview>().add_systems(
        Update,
        (preview::sync_preview, preview::sync_hover_face)
            .chain()
            .after(BlockPanelSystems),
    );
}

/// 相邻格的验收器属于同一验收结构，共用面位于结构内部。
pub(super) fn face_is_internal(world: &WorldBlocks, pos: IVec3, normal: IVec3) -> bool {
    world
        .system_blocks()
        .get(&(pos + normal))
        .is_some_and(|block| block.kind.accepts_material())
}

/// 校验目标材料面以及结构邻接，预览和提交入口使用同一规则。
pub(crate) fn attachment_editable(
    world: &WorldBlocks,
    pos: IVec3,
    settings: &GoalSettings,
    index: u8,
) -> bool {
    settings.accepts_attachment(index as usize)
        && !face_is_internal(world, pos, GoalSettings::ATTACHMENT_FACES[index as usize])
}
