use crate::game::ui::components::{
    decode_ui_png,
    form::{show_if, show_page},
};
use crate::shared::i18n::I18n;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, block_on, futures_lite::future};
use bevy::ui_widgets::Button;

use super::types::*;
use crate::game::state::GameMode;
use crate::game::ui::components::{ButtonSkin, DisabledButton, disabled_with_reason};
use crate::game::ui::core::{StartMenuPage, UiNavigation};
use crate::game::ui::screens::{spawn_save_puzzle_row, spawn_save_solution_card};
use crate::game::ui::types::{HoverTooltip, LocalizedText};
use crate::shared::save::{SaveCollection, SaveKind, SaveState, read_cover_png};

use super::view::{button_meta, save_list_title, start_disabled_reason};

/// 仅在启动菜单的存档页更新列表。
pub(super) fn save_list_visible(mode: Res<State<GameMode>>, navigation: Res<UiNavigation>) -> bool {
    *mode.get() == GameMode::StartMenu && navigation.start_menu() == StartMenuPage::SaveList
}

/// 两列使用相同的实际子节点计数和随宿主销毁的行键缓存。
type RowHosts<'w, 's, K> =
    Query<'w, 's, (Entity, &'static mut SaveRows<K>, Option<&'static Children>)>;

/// 数据未变时只检查子项数量，避免每帧克隆存档名和重建节点。
fn sync_rows<K: Clone + PartialEq + Send + Sync + 'static>(
    commands: &mut Commands,
    mut hosts: RowHosts<K>,
    dirty: bool,
    rows: impl Fn() -> Vec<K>,
    spawn: impl Fn(&mut ChildSpawnerCommands, K),
) -> bool {
    let mut rebuilt = false;
    for (entity, mut cache, children) in &mut hosts {
        let stale = children.map_or(0, |c| c.len()) != cache.0.len();
        if !dirty && !cache.is_added() && !stale {
            continue;
        }
        let keys = rows();
        if !stale && cache.0 == keys {
            continue;
        }
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|parent| {
                for key in &keys {
                    spawn(parent, key.clone());
                }
            });
        cache.0 = keys;
        rebuilt = true;
    }
    rebuilt
}

/// 按同一份选择刷新左右两列、面板标题和关卡说明。
pub fn update_save_list_rows(
    locale: Res<I18n>,
    saves: Res<SaveState>,
    mut render: ResMut<SaveListRenderState>,
    mut commands: Commands,
    mut titles: Query<(&SaveLabel, &mut Text, &mut Node), Without<SaveSection>>,
    mut sections: Query<(&SaveSection, &mut Node)>,
    puzzles: RowHosts<(String, SaveKind, SaveCollection)>,
    solutions: RowHosts<Option<(String, bool)>>,
) {
    let dirty = saves.is_changed() || render.paint_buttons;
    let filter = render.filter;
    let left = sync_rows(
        &mut commands,
        puzzles,
        dirty,
        || {
            filter
                .worlds(&saves)
                .map(|e| (e.slot.puzzle.clone(), e.kind, saves.collection))
                .collect()
        },
        spawn_save_puzzle_row,
    );

    let right = sync_rows(
        &mut commands,
        solutions,
        dirty,
        || {
            if saves.selected_puzzle.is_none()
                || SaveTarget::World
                    .selected(&saves)
                    .is_some_and(|e| e.kind == SaveKind::Free)
            {
                return Vec::new();
            }
            saves
                .selected_puzzle_solutions()
                .filter_map(|e| Some(Some((e.slot.solution.clone()?, e.completed))))
                .chain([None])
                .collect()
        },
        spawn_save_solution_card,
    );
    if !dirty && !locale.is_changed() && !left && !right {
        return;
    }
    render.paint_buttons = true;
    let title = save_list_title(&locale, saves.collection);
    let selected = SaveTarget::World.selected(&saves);
    let section = if selected.is_some_and(|e| e.kind == SaveKind::Free) {
        SaveSection::FreeHint
    } else {
        SaveSection::Solutions
    };
    show_page(&mut sections, Some(&section));
    let description = saves
        .selected_puzzle
        .as_deref()
        .filter(|_| !saves.collection.allows_puzzle_editing())
        .and_then(|id| crate::shared::levels::description(id, locale.language()));
    let preview = selected.map_or_else(|| locale.t("save.preview"), |e| e.name.as_str());
    for (field, mut text, mut node) in &mut titles {
        let label = match field {
            SaveLabel::Title => title,
            SaveLabel::Preview => preview,
            SaveLabel::Description => {
                show_if(&mut node, description.is_some());
                description.as_deref().unwrap_or_default()
            }
        };
        if text.0 != label {
            label.clone_into(&mut text.0);
        }
    }
}

/// 只持有当前槽位的解码任务，重新选择时丢弃旧任务与旧贴图。
pub fn update_save_list_cover(
    mut commands: Commands,
    saves: Res<SaveState>,
    mut render: ResMut<SaveListRenderState>,
    mut images: ResMut<Assets<Image>>,
    mut hosts: Query<(Ref<ComputedNode>, &mut ImageNode), With<SaveListCoverHost>>,
    mut labels: Query<(Entity, &mut Visibility), With<SaveListCoverLoading>>,
) {
    let mut changed = false;
    if saves.is_changed() || render.paint_buttons {
        let slot = super::view::cover_slot(&saves);
        if render.cover_slot != slot {
            render.cover_slot = slot.clone();
            render.cover_image = None;
            render.cover_task = slot.map(|slot| {
                AsyncComputeTaskPool::get()
                    .spawn(async move { read_cover_png(&slot).as_deref().and_then(decode_ui_png) })
            });
            changed = true;
        }
    }
    if let Some(task) = &mut render.cover_task
        && let Some(image) = block_on(future::poll_once(task))
    {
        render.cover_task = None;
        render.cover_image = image.map(|image| images.add(image));
        changed = true;
    }
    if changed {
        let key = if render.cover_task.is_some() {
            "save.cover_loading"
        } else if render.cover_slot.is_some() {
            "save.no_cover"
        } else {
            "save.choose_preview"
        };
        for (entity, mut visibility) in &mut labels {
            *visibility = if render.cover_image.is_some() {
                Visibility::Hidden
            } else {
                commands.entity(entity).insert(LocalizedText { key });
                Visibility::Inherited
            };
        }
    }
    for (host, mut image) in &mut hosts {
        if !changed && !host.is_changed() {
            continue;
        }
        if changed {
            *image = ImageNode {
                image_mode: NodeImageMode::Stretch,
                ..default()
            };
            if let Some(handle) = &render.cover_image {
                image.image = handle.clone();
            }
        }
        // 按视口宽高比居中裁剪源图，窗口缩放不再改写布局节点。
        let Some(source) = render.cover_image.as_ref().and_then(|id| images.get(id)) else {
            continue;
        };
        let size = source.size().as_vec2();
        let bounds = host.size();
        if bounds.min_element() <= 0.0 || size.min_element() <= 0.0 {
            continue;
        }
        let crop = Rect::from_center_size(size * 0.5, bounds * (size / bounds).min_element());
        if image.rect != Some(crop) {
            image.rect = Some(crop);
        }
    }
}

/// 只遍历实际存档行的字段，普通按钮仅同步权限与选中状态。
pub fn update_save_list_styles(
    locale: Res<I18n>,
    save_state: Res<SaveState>,
    mut render_state: ResMut<SaveListRenderState>,
    mut commands: Commands,
    mut fields: Query<(&RowField, &mut Text, &mut TextColor, &mut Node), Without<Button>>,
    descendants: Query<&Children>,
    puzzles: Query<&Children, With<SaveListPuzzleRows>>,
    solutions: Query<&Children, With<SaveListSolutionRows>>,
    mut buttons: Query<
        (
            Entity,
            &SaveListAction,
            &mut ButtonSkin,
            &mut Node,
            Has<DisabledButton>,
        ),
        With<Button>,
    >,
) {
    if !render_state.paint_buttons {
        return;
    }
    // 调用处使用 chain，行创建命令已在样式系统开始前落地。
    render_state.paint_buttons = false;
    let kind = SaveTarget::World
        .selected(&save_state)
        .map(|entry| entry.kind);
    for (entity, action, mut skin, mut node, disabled) in &mut buttons {
        // 选中谜题后可能仍未选择方案，即使一直禁用也要刷新原因。
        if *action == SaveListAction::StartGame {
            if let Some(reason) = start_disabled_reason(&save_state, kind) {
                commands.entity(entity).insert(disabled_with_reason(reason));
            } else if disabled {
                commands
                    .entity(entity)
                    .remove::<(DisabledButton, HoverTooltip)>();
            }
            continue;
        }

        // 两列已按当前存档同步，事件执行时仍会复核目标是否存在。
        let access = action.access(&save_state, kind);
        let enabled = access == Some(true);
        show_if(&mut node, access.is_some());
        let selected = enabled && action.selected(&save_state);
        if skin.selected != selected {
            skin.selected = selected;
        }

        // 同步禁用标记，挡住全局 HoverButton 的按下/悬停反馈
        match (enabled, disabled) {
            (false, false) => {
                commands.entity(entity).insert(DisabledButton);
            }
            (true, true) => {
                commands.entity(entity).remove::<DisabledButton>();
            }
            _ => {}
        }
    }

    // 节点顺序与建行时的条目顺序一致，末尾的新建按钮不参加条目配对。
    let worlds = puzzles
        .iter()
        .flat_map(|host| host.iter())
        .zip(render_state.filter.worlds(&save_state));
    let cards = solutions.iter().flat_map(|host| host.iter()).zip(
        save_state
            .selected_puzzle_solutions()
            .filter(|e| e.slot.solution.is_some()),
    );
    let now = crate::shared::save::unix_now_secs();
    for (entity, entry) in worlds.chain(cards) {
        let meta = button_meta(&locale, entry, now);
        for child in descendants.iter_descendants(entity) {
            let Ok((field, mut text, mut color, mut node)) = fields.get_mut(child) else {
                continue;
            };
            let next = match field {
                RowField::Name => entry.name.as_str(),
                RowField::Meta => {
                    show_if(&mut node, meta.is_some());
                    meta.as_deref().unwrap_or_default()
                }
                RowField::Favorite => {
                    let (symbol, tint) = if entry.favorite {
                        ("★", Color::srgb(1.0, 0.78, 0.12))
                    } else {
                        ("☆", Color::srgb(0.45, 0.45, 0.47))
                    };
                    color.set_if_neq(TextColor(tint));
                    symbol
                }
            };
            if text.0 != next {
                next.clone_into(&mut text.0);
            }
        }
    }
}
