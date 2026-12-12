//! 放置、删除、拖动预览与传送。
use super::EditBatchTiming;
use super::edit_ops::{
    EditRules, can_manual_rotate, can_place_block_at, change_block, pick_target_block,
    rotate_facing, wire_panel_target,
};
use super::selection::handle_selection_area_input;
use crate::game::audio::{PlaySound, SoundId};
use crate::game::blocks::{BlockData, BlockPresent};
use crate::game::edit_history::{EditKind, EditTx};
use crate::game::local_player::PlacementPlayerMut;
use crate::game::player::controller::{FlyCamera, teleport_player_preserve_offset};
use crate::game::session::EditableWorldParams;
use crate::game::simulation::markers::refresh_edited_markers;
use crate::game::state::{
    BuilderMode, EditGesture, EditGestureKind, PlacementState, SelectionBounds, SolutionState,
};
use crate::game::systems::gameplay::GameplayPlayGate;
use crate::game::ui::features::GameplayToast;
use crate::game::ui::features::block_panels::OpenBlockPanelRequest;
use crate::game::ui::{AreaKind, InventoryItem};
use crate::game::world::direction::Facing;
use crate::game::world::grid::{TargetHit, WorldBlocks};
use crate::game::world::rendering::{EditPreview, despawn_edit_previews, spawn_block_preview};
use crate::shared::config::{
    ActionKeyName, ConfigSelectionMode, GameConfig, shift_modifier_pressed,
};
use crate::shared::i18n::I18n;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

/// 放置输入所需的查询和反馈资源。
#[derive(SystemParam)]
pub struct PlacementQueries<'w, 's> {
    fly_camera: Query<'w, 's, (&'static mut FlyCamera, &'static mut Transform)>,
    input: Res<'w, crate::game::input::GameplayInputState>,
    touch: Res<'w, crate::shared::touch_profile::TouchProfile>,
    locale: Res<'w, I18n>,
    toast: ResMut<'w, GameplayToast>,
    edit_timing: ResMut<'w, EditBatchTiming>,
}

/// 处理放置和删除手势、取块、旋转与框选入口。
pub fn placement_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut edit: EditableWorldParams,
    mut solution: ResMut<SolutionState>,
    config: Res<GameConfig>,
    gate: GameplayPlayGate,
    mut player: PlacementPlayerMut,
    mut queries: PlacementQueries,
    mut sounds: MessageWriter<PlaySound>,
    mut panels: MessageWriter<OpenBlockPanelRequest>,
) {
    let input = &queries.input;
    let locale = &queries.locale;
    let placement = &mut *player.placement;
    let mode = *player.builder_mode;
    let entry = solution.entry;
    let target = placement.target.map(|t| t.pos);
    if gate.allows_active_play() && edit.render_assets.is_none() {
        return;
    }
    // 模拟和建造共用传送入口；建造时仍优先处理面板、框选和取块。
    let mut teleport = |world: &WorldBlocks| {
        let pos = target.filter(|_| mode == BuilderMode::Play && input.delete.just_pressed)?;
        let partner = world.teleport_partner(pos)?;
        if let Ok((mut camera, mut transform)) = queries.fly_camera.single_mut() {
            teleport_player_preserve_offset(pos, partner, &mut transform, &mut camera);
        }
        Some(())
    };
    if !gate.allows_world_edit() {
        placement.edit_gesture = None;
        placement.gesture_audio_cells = None;
        if gate.allows_active_play() {
            let _ = teleport(&edit.world);
        }
        return;
    }
    let mut tx = EditTx {
        history: &mut player.edit_history,
        edit: &mut edit,
    };
    let mut notify = |sound| {
        let tick = sound == SoundId::SelectionTick;
        if !tick {
            solution.dirty = true;
        }
        sounds.write(PlaySound {
            sound,
            position: None,
            gain: if tick { 0.55 } else { 1.0 },
            delay: 0.0,
            speed: 1.0,
        });
    };
    if input.cancel_edit_gesture
        && let Some(g) = &mut placement.edit_gesture
    {
        g.canceled = true;
    }
    let force = shift_modifier_pressed(&keys);
    let rules = EditRules { mode, entry, force };
    let wants_panel =
        input.open_block_config || (input.place.just_pressed && !force && !queries.touch.enabled);
    if wants_panel && let Some(pos) = target {
        let world = &tx.edit.world;
        let system = world
            .system_blocks()
            .get(&pos)
            .filter(|_| rules.unrestricted());
        if let Some(panel) = system
            .or_else(|| world.blocks().get(&pos))
            .and_then(|b| b.kind.ui_panel())
        {
            panels.write(OpenBlockPanelRequest { pos, panel });
            placement.edit_gesture = None;
            placement.selection.clear();
            return;
        }
    }
    let item = player.inventory.hotbar[placement.selected];
    if item == Some(InventoryItem::Area(AreaKind::Selection)) {
        let copy = config.chord(ActionKeyName::Copy).just_triggered(&keys);
        if handle_selection_area_input(
            &mut tx,
            input,
            copy,
            rules,
            placement,
            locale,
            &mut queries.toast,
        ) {
            notify(SoundId::UiClick);
        }
        return;
    }
    placement.selection.clear();
    if input.pick.just_pressed || (mode == BuilderMode::Play && input.alternate) {
        if let Some(pos) = target {
            if input.pick.just_pressed {
                pick_target_block(pos, &tx.edit.world, placement, &mut player.inventory);
            } else if let Some(facing) = change_block(&mut tx, pos, true, false) {
                placement.preview_facing = facing;
                notify(SoundId::UiClick);
            }
        }
        placement.edit_gesture = None;
        return;
    }

    if input.rotate {
        if let Some(g) = &mut placement.edit_gesture {
            if let EditGestureKind::Place { block } = &mut g.kind
                && can_manual_rotate(block.kind)
            {
                block.facing = rotate_facing(block.facing, force);
                placement.preview_facing = block.facing;
            }
        } else if let Some(facing) = target.and_then(|pos| change_block(&mut tx, pos, false, force))
        {
            placement.preview_facing = facing;
            notify(SoundId::UiClick);
        } else if rules
            .selected(item, placement.preview_facing)
            .is_some_and(|b| can_manual_rotate(b.kind))
        {
            placement.preview_facing = rotate_facing(placement.preview_facing, force);
        }
    }
    // 同帧按下两个键时先按删除逻辑处理，另一按键可取消已开始的手势。
    for (placing, button) in [(false, input.delete), (true, input.place)] {
        if !button.just_pressed {
            continue;
        }
        if !placing && teleport(&tx.edit.world).is_some() {
            placement.edit_gesture = None;
            return;
        }
        if !placing || item == Some(InventoryItem::LightPanel) {
            if let Some((pos, face)) = wire_panel_target(&tx.edit.world, placement.target) {
                if tx.edit.world.wire_face_panels().contains(&face) != placing {
                    tx.apply([pos], EditKind::Cells, |world, _| {
                        world.set_wire_face_panel(face, placing);
                    });
                    notify(edit_sound(placing));
                    placement.edit_gesture = None;
                    return;
                }
            } else if placing {
                queries
                    .toast
                    .show_cannot_place_on_surface(locale, locale.t("item.light_panel"));
            }
            if placing {
                placement.edit_gesture = None;
                return;
            }
        }
        if let Some(gesture) = &mut placement.edit_gesture {
            if placing != matches!(gesture.kind, EditGestureKind::Place { .. }) {
                gesture.canceled = true;
            }
            continue;
        }
        let Some(hit) = placement.target else {
            continue;
        };
        let start = if placing {
            hit.pos + hit.normal
        } else {
            hit.pos
        };
        let normal = plane_normal(hit);
        let kind = if placing {
            let Some(block) = rules.selected(item, placement.preview_facing) else {
                continue;
            };
            if block.kind.attaches_to_factory_face()
                && !tx.edit.world.can_place_sign_on_face(start - normal, normal)
            {
                queries
                    .toast
                    .show_cannot_place_on_surface(locale, locale.t(block.kind.name_key()));
            }
            EditGestureKind::Place { block }
        } else {
            EditGestureKind::Delete
        };
        placement.edit_gesture = Some(EditGesture {
            kind,
            start,
            canceled: false,
            plane_normal: normal,
        });
    }

    let Some(gesture) = placement.edit_gesture.as_ref() else {
        placement.gesture_audio_cells = None;
        return;
    };
    let normal = gesture.plane_normal;
    let (block, released) = match gesture.kind {
        EditGestureKind::Place { block } => (
            Some(attachment_place_block(block, normal)),
            input.place.just_released,
        ),
        EditGestureKind::Delete => (None, input.delete.just_released),
    };
    if gesture.canceled || released {
        placement.gesture_audio_cells = None;
    }
    let canceled = gesture.canceled;
    let started = bevy::platform::time::Instant::now();
    let bounds = gesture.bounds(&config, placement.target);
    if released {
        placement.edit_gesture = None;
    }
    if canceled {
        return;
    }
    if !released {
        let size = (bounds.max - bounds.min + IVec3::ONE).as_uvec3();
        let count = size.x as usize * size.y as usize * size.z as usize;
        if placement
            .gesture_audio_cells
            .replace(count)
            .is_some_and(|n| n != count)
        {
            notify(SoundId::SelectionTick);
        }
        return;
    }
    let eye = queries.fly_camera.single().ok().map(|(_, t)| t.translation);
    let positions: Vec<_> = match block {
        Some(b) if rules.allows(b.kind) => {
            place_cells(bounds, b, &tx.edit.world, eye, normal).collect()
        }
        Some(_) => Vec::new(),
        None => rules.delete_cells(&tx.edit.world, bounds).collect(),
    };
    if positions.is_empty() {
        if let Some(b) = block.filter(|b| b.kind.attaches_to_factory_face()) {
            queries
                .toast
                .show_cannot_place_on_surface(locale, locale.t(b.kind.name_key()));
        }
        return;
    }
    let count = tx.apply(positions.iter().copied(), EditKind::Cells, |world, _| {
        for &pos in &positions {
            if let Some(b) = block {
                world.insert(pos, b);
                if b.kind.attaches_to_factory_face()
                    && let Some(host) = world.blocks().get(&(pos - normal))
                    && let Some(sign) = world.blocks().get(&pos)
                {
                    world.attach_factory_child(sign.id, host.id, normal);
                }
            } else if world.remove(&pos).is_none() && rules.unrestricted() {
                world.remove_system(&pos);
            }
        }
    });
    let ms = started.elapsed().as_secs_f64() * 1000.;
    let (action, elapsed) = if block.is_some() {
        ("place", &mut queries.edit_timing.last_place_ms)
    } else {
        ("delete", &mut queries.edit_timing.last_delete_ms)
    };
    *elapsed = Some(ms);
    info!("{action} batch {count} cell(s) in {ms:.2}ms");
    notify(edit_sound(block.is_some()));
}

/// 空法线来自拖动求交，下一次手势默认使用水平面。
pub(super) fn plane_normal(hit: TargetHit) -> IVec3 {
    if hit.normal == IVec3::ZERO {
        IVec3::Y
    } else {
        hit.normal
    }
}

impl EditGesture {
    /// 按当前工具选择点、线或面模式。
    pub(super) fn mode(&self, config: &GameConfig) -> ConfigSelectionMode {
        match self.kind {
            EditGestureKind::Place { .. } => config.place_selection_mode,
            EditGestureKind::Delete => config.delete_selection_mode,
        }
    }

    /// 拖动射线命中网格时法线为零，首次放置则指向命中面的相邻格。
    pub(super) fn bounds(&self, config: &GameConfig, target: Option<TargetHit>) -> SelectionBounds {
        let start = self.start;
        let end = target.map_or(start, |hit| match self.kind {
            EditGestureKind::Place { .. } => hit.pos + hit.normal,
            EditGestureKind::Delete => hit.pos,
        });
        let corner = match self.mode(config) {
            ConfigSelectionMode::Point => start,
            ConfigSelectionMode::Line => {
                // 最大差值并列时按 X、Y、Z 顺序选择。
                let axis = (end - start).abs().max_position();
                let mut point = start;
                point[axis] = end[axis];
                point
            }
            ConfigSelectionMode::Plane => IVec3::new(end.x, start.y, end.z),
        };
        SelectionBounds::from_corners(start, corner)
    }
}

/// 放置和拆除分别使用对应反馈。
fn edit_sound(placing: bool) -> SoundId {
    if placing {
        SoundId::BlockPlace
    } else {
        SoundId::BlockBreak
    }
}

/// 有向附着物：朝向由贴面法线决定，不跟玩家放置朝向 / R 键
fn attachment_place_block(block: BlockData, plane_normal: IVec3) -> BlockData {
    if !(block.kind.attaches_to_factory_face() && block.kind.is_directional()) {
        return block;
    }
    // Facing 只有水平四向：侧贴跟法线；顶/底无法映射，固定 North。
    let facing = match plane_normal {
        IVec3::X => Facing::East,
        IVec3::NEG_X => Facing::West,
        IVec3::Z => Facing::South,
        _ => Facing::North,
    };
    BlockData { facing, ..block }
}

/// 预览和松手提交使用相同的格子过滤规则。
fn place_cells(
    bounds: SelectionBounds,
    block: BlockData,
    world: &WorldBlocks,
    eye: Option<Vec3>,
    normal: IVec3,
) -> impl Iterator<Item = IVec3> {
    bounds
        .positions()
        .filter(move |&pos| can_place_block_at(pos, block, world, eye, normal))
}

/// 仅在放置手势有效时显示模型，复用相同世界和相同合法格上的预览。
pub(super) fn sync_placement_preview(
    placement: Res<PlacementState>,
    mode: Res<BuilderMode>,
    solution: Res<SolutionState>,
    config: Res<GameConfig>,
    world: Res<WorldBlocks>,
    camera: Query<&Transform, With<FlyCamera>>,
    assets: Option<Res<crate::game::world::rendering::WorldRenderAssets>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    previews: Query<Entity, With<EditPreview>>,
    mut last: Local<Option<(BlockData, Vec<IVec3>)>>,
) {
    let rules = EditRules {
        mode: *mode,
        entry: solution.entry,
        force: false,
    };
    let active = placement
        .edit_gesture
        .as_ref()
        .and_then(|gesture| match gesture.kind {
            EditGestureKind::Place { block } if !gesture.canceled && rules.allows(block.kind) => {
                Some((gesture, block))
            }
            _ => None,
        });
    let (Some((gesture, block)), Some(assets)) = (active, assets.as_deref()) else {
        if last.take().is_some() {
            despawn_edit_previews(&mut commands, &previews);
        }
        return;
    };
    let normal = gesture.plane_normal;
    let block = attachment_place_block(block, normal);
    let bounds = gesture.bounds(&config, placement.target);
    let eye = camera.single().ok().map(|t| t.translation);
    let cells = || place_cells(bounds, block, &world, eye, normal);
    if !world.is_changed()
        && !previews.is_empty()
        && last
            .as_ref()
            .is_some_and(|(b, previous)| *b == block && cells().eq(previous.iter().copied()))
    {
        return;
    }
    despawn_edit_previews(&mut commands, &previews);
    let positions: Vec<_> = cells().collect();
    if positions.is_empty() {
        *last = None;
        return;
    }
    let mut preview = (*world).clone();
    for &pos in &positions {
        preview.insert(pos, block);
    }
    refresh_edited_markers(&mut preview, positions.iter().copied());
    for &pos in &positions {
        spawn_block_preview(&mut commands, &mut meshes, assets, &preview, pos, block);
    }
    *last = Some((block, positions));
}
