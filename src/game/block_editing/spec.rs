//! 方块面板的声明、资源选择和统一编辑提交。

use super::{OpenBlockPanelDropdown, widgets::*};
use crate::game::blocks::*;
use crate::game::edit_history::{EditHistory, EditTx, apply_block_settings_with_history};
use crate::game::session::EditableWorldParams;
use crate::game::state::{SolutionState, UiPanelId};
use crate::game::ui::components::{self, PanelOptions};
use crate::game::ui::core::{
    DropdownSurface,
    text_input::{NameField, edit_name},
};
use crate::game::ui::core::{runtime::UiNavigation, text_input::primary_click};
use crate::game::ui::features::block_panels::BlockPanelSystems;
use crate::game::ui::types::{CarriedItem, HoverTooltip, PanelVisibility};
use crate::game::world::grid::{ConverterMode, SignDisplay, SignSettings, WorldBlocks};
use crate::game::world::grid::{GeneratorMode, RollerSettings, StamperSettings};
use crate::game::world::rendering::BlockIconAssets;
use crate::shared::i18n::I18n;
use bevy::picking::prelude::PointerClick;
use bevy::prelude::*;
use bevy::ui::Checked;
use bevy::ui_widgets::ValueChange;

/// 描述面板标题、控件、选择槽及专用浮层。
pub(crate) struct BlockPanelSpec {
    panel: UiPanelId,
    title: &'static str,
    controls: &'static [Control],
}

/// 每个控件同时声明行内容及自己需要的浮层。
#[derive(Clone, Copy)]
enum Control {
    Label(Field, &'static str),
    Facing(Slot),
    Pattern(Slot),
    Preview,
    Conversion,
    SignDisplay,
    Pair,
}

/// 由面板标识直接取得静态控件表，所有平台共用相同的注册顺序。
pub(crate) fn find(panel: UiPanelId) -> Option<BlockPanelSpec> {
    use Control::*;
    let (title, controls): (_, &'static [Control]) = match panel {
        UiPanelId::Generator => (
            "generator.title",
            &[
                Label(Field::Mode, "panel.mode"),
                Label(Field::Period, "panel.period"),
                Label(Field::Offset, "panel.offset"),
                Label(Field::Acceptor, "panel.acceptor"),
                Facing(Slot::Generator),
            ],
        ),
        UiPanelId::Goal => (
            "goal.title",
            &[
                Preview,
                Label(Field::AcceptorId, "panel.acceptor_id"),
                Facing(Slot::Goal),
            ],
        ),
        UiPanelId::Teleport => (
            "teleport.title",
            &[Label(Field::Teleport, "panel.name"), Pair],
        ),
        UiPanelId::Sign => (
            "sign.title",
            &[Label(Field::Sign, "panel.sign_text"), SignDisplay],
        ),
        UiPanelId::Converter => ("converter.title", &[Conversion]),
        UiPanelId::Roller => ("roller.title", &[Pattern(Slot::Roller)]),
        UiPanelId::Stamper => ("stamper.title", &[Pattern(Slot::Stamper)]),
        _ => return None,
    };
    Some(BlockPanelSpec {
        panel,
        title,
        controls,
    })
}

impl BlockPanelSpec {
    /// 控件自行挂载对应的菜单，统一使用面板外的根层，避免内容裁剪。
    pub fn spawn(&self, root: &mut ChildSpawnerCommands) {
        let layer = root.target_entity();
        components::spawn_panel(
            root,
            PanelOptions::new(Val::Auto, self.title).closable(),
            PanelVisibility::Bound(self.panel),
            |panel| {
                for &control in self.controls {
                    match control {
                        Control::Preview => goal::spawn_preview_panel(panel, layer),
                        Control::Label(field, label) => field.spawn(panel, label),
                        Control::Facing(slot) => slot.spawn_facing(panel, layer),
                        Control::Conversion => converter::content(panel, layer),
                        Control::SignDisplay => {
                            Row::Centered.spawn(panel, "panel.sign_display", (), |row| {
                                Slot::Sign.spawn(row, layer)
                            })
                        }
                        Control::Pair => Row::Property
                            .spawn(panel, "panel.pair", (), |row| Slot::Pair.spawn(row, layer)),
                        Control::Pattern(slot) => {
                            Row::Pattern
                                .spawn(panel, "panel.pattern", (), |row| slot.spawn(row, layer))
                        }
                    }
                }
            },
        );
    }
}

/// 表单中有独立下拉菜单的资源槽。
#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub(crate) enum Slot {
    Generator,
    Goal,
    GoalStamp(u8),
    GoalPaint(u8),
    Sign,
    Input,
    Output,
    Stamper,
    Roller,
    Pair,
}

/// 资源选择槽对应的悬浮列表。
#[derive(Component, Clone, Copy)]
pub(crate) struct List(pub Slot);

/// 点击槽位时切换下拉，点击选项时写入值。
#[derive(Component, Clone, Copy)]
pub(crate) enum Action {
    Name(Field),
    Step(Field, bool),
    SetPair(Option<IVec3>),
    Toggle(Slot),
    Select(Slot, Value),
    Face(Slot, Facing),
}

/// 槽位图标、提示和写入动作共用的强类型资源值。
#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub(crate) enum Value {
    Clear,
    Material(MaterialBlockId),
    Stamp(StampMaterialId),
    Paint(PaintMaterialId),
}

impl Value {
    /// 材料槽的空选项不对应任何方块。
    fn material(self) -> Option<MaterialBlockId> {
        match self {
            Self::Material(id) => Some(id),
            Self::Clear => None,
            _ => unreachable!("only material slots may read a material"),
        }
    }

    /// 解析界面图标。
    fn icon(self, icons: &BlockIconAssets) -> Option<Handle<Image>> {
        match self {
            Self::Clear => None,
            Self::Material(id) => icons.get(BlockKind::Material(id)),
            Self::Stamp(id) => icons.get(BlockKind::Stamp(id)),
            Self::Paint(id) => icons.paint(id),
        }
    }
    /// 解析本地化悬停提示。
    pub(super) fn tip(self) -> Option<HoverTooltip> {
        let (name_key, description_key) = match self {
            Self::Clear => return None,
            Self::Material(id) => {
                let def = material_def(id);
                (def.name_key, def.description_key)
            }
            Self::Stamp(id) => {
                let def = stamp_def(id);
                (def.name_key, def.description_key)
            }
            Self::Paint(id) => {
                let def = paint_def(id);
                (def.name_key, def.description_key)
            }
        };
        Some(HoverTooltip {
            name_key,
            description_key,
        })
    }
}

impl Slot {
    /// 仅在槽位所属面板响应输入并同步内容。
    fn panel(self) -> UiPanelId {
        match self {
            Self::Generator => UiPanelId::Generator,
            Self::Goal | Self::GoalStamp(_) | Self::GoalPaint(_) => UiPanelId::Goal,
            Self::Sign => UiPanelId::Sign,
            Self::Input | Self::Output => UiPanelId::Converter,
            Self::Stamper => UiPanelId::Stamper,
            Self::Roller => UiPanelId::Roller,
            Self::Pair => UiPanelId::Teleport,
        }
    }

    /// 对应验收器的附着面，其余槽位不依赖面选择。
    pub(crate) fn face(self) -> Option<u8> {
        match self {
            Self::GoalStamp(face) | Self::GoalPaint(face) => Some(face),
            _ => None,
        }
    }

    /// 只有材料槽能直接接收手持方块。
    fn accepts_material(self) -> bool {
        matches!(
            self,
            Self::Generator | Self::Goal | Self::Sign | Self::Input | Self::Output
        )
    }

    /// 四个面复用同一类附着列表，写入时使用实际打开的槽位。
    fn target(self, open: &OpenBlockPanelDropdown) -> Option<Self> {
        open.0
            .filter(|slot| std::mem::discriminant(slot) == std::mem::discriminant(&self))
    }

    /// 判断普通槽或已选中的验收面是否允许写入。
    pub(crate) fn editable(self, world: &WorldBlocks, pos: IVec3) -> bool {
        self.face().is_none_or(|face| {
            goal::attachment_editable(world, pos, &world.goal_settings(pos), face)
        })
    }

    /// 由槽位类型决定候选目录，传送配对菜单按实际拓扑动态填充。
    pub fn spawn(self, row: &mut ChildSpawnerCommands, layer: Entity) {
        if self == Self::Pair {
            spawn_text_dropdown_toggle(row);
        } else {
            spawn_icon(row, (self, DropdownSurface), None);
        }
        row.commands()
            .spawn((
                dropdown_list(self != Self::Pair),
                List(self),
                ChildOf(layer),
            ))
            .with_children(|list| {
                if self.face().is_some() || matches!(self, Self::Generator | Self::Goal) {
                    list.spawn((
                        components::slot_button(54.0),
                        MaterialIconSlot,
                        Action::Select(self, Value::Clear),
                    ))
                    .with_child((
                        components::localized_text("empty", 14., components::CONTROL_TEXT),
                        Pickable::IGNORE,
                    ));
                }
                let mut add = |value: Value| {
                    spawn_icon(list, (value, Action::Select(self, value)), value.tip())
                };
                match self {
                    Self::Pair => {}
                    Self::Stamper | Self::GoalStamp(_) => stamp_catalog()
                        .iter()
                        .for_each(|(id, _)| add(Value::Stamp(id))),
                    Self::Roller | Self::GoalPaint(_) => paint_catalog()
                        .iter()
                        .for_each(|(id, _)| add(Value::Paint(id))),
                    _ => material_catalog()
                        .iter()
                        .filter(|(_, def)| def.string_id != FALLBACK_MATERIAL_STRING_ID)
                        .for_each(|(id, _)| add(Value::Material(id))),
                }
            });
    }

    /// 为生成器和验收器绑定材料朝向。
    fn spawn_facing(self, panel: &mut ChildSpawnerCommands, layer: Entity) {
        Row::Property.spawn(panel, "panel.material", (), |row| self.spawn(row, layer));
        Row::Property.spawn(panel, "panel.rotation", Field::Facing(self), |row| {
            for (facing, label) in [
                (Facing::North, "0"),
                (Facing::East, "90"),
                (Facing::South, "180"),
                (Facing::West, "270"),
            ] {
                row.spawn((
                    components::auto_width_button(32.0),
                    Action::Face(self, facing),
                ))
                .with_children(|button| {
                    button.spawn((
                        components::text(label, 14.0, Color::WHITE),
                        TextLayout::no_wrap(),
                    ));
                });
            }
        });
    }

    /// 从当前世界读取资源值。
    fn read(self, w: &WorldBlocks, pos: IVec3) -> Option<Value> {
        Some(match self {
            Self::Pair => return None,
            Self::Generator => Value::Material(w.generator_settings(pos).material?),
            Self::Goal => Value::Material(w.goal_settings(pos).material?),
            Self::GoalStamp(i) => Value::Stamp(w.goal_settings(pos).stamps[i as usize]?),
            Self::GoalPaint(i) => Value::Paint(w.goal_settings(pos).paints[i as usize]?),
            Self::Sign => match w.sign_settings(pos).display {
                Some(SignDisplay::Material(id)) => Value::Material(id),
                _ => return None,
            },
            Self::Input => Value::Material(w.converter_settings(pos).input),
            Self::Output => Value::Material(w.converter_settings(pos).output),
            Self::Stamper => Value::Stamp(w.stamper_settings(pos).stamp),
            Self::Roller => Value::Paint(w.roller_settings(pos).paint),
        })
    }

    /// 只替换绑定字段，保留其他设置和各方块的联动逻辑。
    fn write(self, w: &mut WorldBlocks, pos: IVec3, value: Value) {
        match (self, value) {
            (Self::Generator, Value::Material(_) | Value::Clear) => {
                let mut settings = w.generator_settings(pos);
                settings.material = value.material();
                w.set_generator_settings(pos, settings);
            }
            (Self::Goal, Value::Material(_) | Value::Clear) => {
                let mut settings = w.goal_settings(pos);
                settings.material = value.material();
                w.set_goal_settings(pos, settings);
            }
            (Self::GoalStamp(_) | Self::GoalPaint(_), value) => {
                let mut settings = w.goal_settings(pos);
                // 再次选中同一图案时清空当前面。
                let value = if self.read(w, pos) == Some(value) {
                    Value::Clear
                } else {
                    value
                };
                match (self, value) {
                    (Self::GoalStamp(i), Value::Stamp(id)) => {
                        settings.stamps[i as usize] = Some(id)
                    }
                    (Self::GoalStamp(i), Value::Clear) => settings.stamps[i as usize] = None,
                    (Self::GoalPaint(i), Value::Paint(id)) => {
                        settings.paints[i as usize] = Some(id)
                    }
                    (Self::GoalPaint(i), Value::Clear) => settings.paints[i as usize] = None,
                    _ => unreachable!("attachment kind and value must match"),
                }
                w.set_goal_settings(pos, settings);
            }
            (Self::Sign, Value::Material(id)) => w.set_sign_settings(
                pos,
                SignSettings {
                    text: None,
                    display: Some(SignDisplay::Material(id)),
                },
            ),
            (Self::Input | Self::Output, Value::Material(id)) => {
                let mut settings = w.converter_settings(pos);
                if self == Self::Input {
                    settings.input = id;
                    settings.mode = ConverterMode::SpecificInput;
                } else {
                    settings.output = id;
                }
                w.set_converter_settings(pos, settings);
            }
            (Self::Stamper, Value::Stamp(stamp)) => {
                w.set_stamper_settings(pos, StamperSettings { stamp })
            }
            (Self::Roller, Value::Paint(paint)) => {
                w.set_roller_settings(pos, RollerSettings { paint })
            }
            _ => unreachable!("slot and option come from the same panel spec"),
        }
    }
}

/// 只注册一次共享的槽位动作与界面同步系统。
pub(crate) fn register(app: &mut App) {
    app.add_observer(on_click)
        .add_observer(select_generator_mode)
        .add_systems(Update, (sync, sync_fields).in_set(BlockPanelSystems));
    goal::register(app);
}

/// 生成器模式分段，选项只表示触发方式，不携带周期或连接坐标。
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum ModeChoice {
    Period,
    Link,
}

impl ModeChoice {
    /// 从生成器的当前设置确定选中的分段。
    fn current(mode: GeneratorMode) -> Self {
        match mode {
            GeneratorMode::Period { .. } => Self::Period,
            GeneratorMode::Link { .. } => Self::Link,
        }
    }
}

/// 只处理新选中的模式，重复选择保留已有周期、偏移和连接目标。
fn select_generator_mode(
    change: On<ValueChange<bool>>,
    choices: Query<&ModeChoice>,
    nav: Res<UiNavigation>,
    mut open: ResMut<OpenBlockPanelDropdown>,
    mut solution: ResMut<SolutionState>,
    mut history: ResMut<EditHistory>,
    mut world: EditableWorldParams,
) {
    let Ok(&choice) = choices.get(change.source) else {
        return;
    };
    if !change.value || nav.modal().is_some() || nav.active_panel() != Some(UiPanelId::Generator) {
        return;
    }
    let Some(pos) = nav.active_block_pos() else {
        return;
    };
    if ModeChoice::current(world.world.generator_settings(pos).mode) == choice {
        return;
    }
    open.close();
    let mut tx = EditTx {
        history: &mut history,
        edit: &mut world,
    };
    if tx.settings(pos, |w| {
        generator::step(w, pos, Field::Mode, choice == ModeChoice::Link)
    }) {
        solution.dirty = true;
    }
}

/// 统一处理下拉开关、手持材料、撤销和脏标记。
fn on_click(
    mut click: On<PointerClick>,
    nav: Res<UiNavigation>,
    mut open: ResMut<OpenBlockPanelDropdown>,
    mut carried: ResMut<CarriedItem>,
    mut solution: ResMut<SolutionState>,
    mut history: ResMut<EditHistory>,
    mut world: EditableWorldParams,
    actions: Query<&Action>,
    slots: Query<&Slot>,
) {
    let Ok(action) = actions
        .get(click.entity)
        .copied()
        .or_else(|_| slots.get(click.entity).copied().map(Action::Toggle))
    else {
        return;
    };
    let panel = match action {
        Action::Toggle(slot) | Action::Select(slot, _) | Action::Face(slot, _) => slot.panel(),
        Action::Step(field, _) | Action::Name(field) => field.panel(),
        Action::SetPair(_) => UiPanelId::Teleport,
    };
    if nav.modal().is_some() || !primary_click(&mut click) || nav.active_panel() != Some(panel) {
        return;
    }
    click.propagate(false);
    let Some(pos) = nav.active_block_pos() else {
        return;
    };
    let mut tx = EditTx {
        history: &mut history,
        edit: &mut world,
    };
    let edit = match action {
        Action::Select(slot, value) => {
            let Some(target) = slot.target(&open) else {
                return;
            };
            open.close();
            if !target.editable(&tx.edit.world, pos) {
                return;
            }
            Action::Select(target, value)
        }
        Action::Toggle(slot) => {
            if !slot.editable(&tx.edit.world, pos) {
                return;
            }
            // 再点已打开的槽只收起菜单，手持非材料时仅取消手持。
            if slot.accepts_material()
                && open.0 != Some(slot)
                && let Some(item) = carried.item()
            {
                carried.clear();
                let Some(id) = item
                    .block()
                    .and_then(BlockKind::material_id)
                    .filter(|id| *id != fallback_material_id())
                else {
                    return;
                };
                Action::Select(slot, Value::Material(id))
            } else {
                open.toggle(slot);
                return;
            }
        }
        Action::Name(field) => {
            field.edit(&mut tx.edit.commands, &tx.edit.world, pos);
            return;
        }
        Action::SetPair(partner) => {
            if tx.pair(pos, partner, None) {
                solution.dirty = true;
            }
            open.close();
            return;
        }
        Action::Face(..) | Action::Step(..) => action,
    };
    if tx.settings(pos, |w| match edit {
        Action::Select(slot, value) => slot.write(w, pos, value),
        Action::Step(field, forward) => generator::step(w, pos, field, forward),
        Action::Face(Slot::Generator, facing) => {
            let mut settings = w.generator_settings(pos);
            settings.facing = facing;
            w.set_generator_settings(pos, settings);
        }
        Action::Face(Slot::Goal, facing) => {
            let mut settings = w.goal_settings(pos);
            settings.facing = facing;
            w.set_goal_settings(pos, settings);
        }
        _ => unreachable!("only bound controls may write settings"),
    }) {
        solution.dirty = true;
    }
}

/// 同步菜单位置；仅在资源变化或节点重挂时重绘图标及提示。
fn sync(
    mut commands: Commands,
    nav: Res<UiNavigation>,
    mut open_dropdown: ResMut<OpenBlockPanelDropdown>,
    world: Res<WorldBlocks>,
    block_icons: Option<Res<BlockIconAssets>>,
    locale: Res<I18n>,
    ui_scale: Res<UiScale>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    slots: Query<(
        Entity,
        Ref<Slot>,
        &Children,
        &ComputedNode,
        &UiGlobalTransform,
        Has<MaterialIconSlotBlocked>,
    )>,
    options: Query<(Ref<Value>, &Children)>,
    mut icons: Query<&mut ImageNode>,
    mut lists: Query<(
        Entity,
        Ref<List>,
        &mut Node,
        &mut Visibility,
        &ComputedNode,
        Option<&Children>,
    )>,
    actions: Query<&Action>,
    mut pair_cache: Local<Option<(IVec3, u64)>>,
) {
    let panel = nav.active_panel();
    let Some(pos) = nav.active_block_pos() else {
        return;
    };
    let assets = block_icons.as_ref();
    if let Some(assets) = assets {
        for (value, children) in &options {
            if value.is_added() || assets.is_changed() {
                update_slot_icon(children, value.icon(assets), &mut icons);
            }
        }
    }
    let changed = world.is_changed() || nav.is_changed() || assets.is_some_and(|a| a.is_changed());
    let mut trigger = None;
    for (entity, slot, children, node, transform, blocked) in &slots {
        if panel != Some(slot.panel()) {
            continue;
        }
        if *slot != Slot::Pair && (changed || slot.is_changed()) {
            let should_block = !slot.editable(&world, pos);
            if should_block != blocked {
                if !should_block {
                    commands.entity(entity).remove::<MaterialIconSlotBlocked>();
                } else {
                    commands.entity(entity).insert(MaterialIconSlotBlocked);
                }
            }
            if should_block && open_dropdown.0 == Some(*slot) {
                open_dropdown.close();
            }
            if let Some(assets) = assets {
                let value = slot.read(&world, pos);
                update_slot_icon(children, value.and_then(|v| v.icon(assets)), &mut icons);
                if should_block {
                    commands.entity(entity).insert(HoverTooltip {
                        name_key: "goal.face_not_attachable",
                        description_key: "",
                    });
                } else if let Some(tip) = value.and_then(Value::tip) {
                    commands.entity(entity).insert(tip);
                } else {
                    commands.entity(entity).remove::<HoverTooltip>();
                }
            }
        }
        if open_dropdown.0 == Some(*slot) && !node.is_empty() {
            trigger = Some((node, transform));
        }
    }
    let viewport = windows
        .single()
        .map(|w| components::window_to_ui(w.size(), &ui_scale))
        .unwrap_or_default();
    for (entity, list, mut style, mut visibility, node, children) in &mut lists {
        let open = panel == Some(list.0.panel()) && list.0.target(&open_dropdown).is_some();
        if open && list.0 == Slot::Pair {
            let key = (pos, world.topology_revision());
            if pair_cache.replace(key) != Some(key)
                || open_dropdown.is_changed()
                || locale.is_changed()
                || list.is_added()
            {
                // 只替换配对候选，保留菜单边框等装饰，等新布局完成再定位。
                for child in children.into_iter().flat_map(|c| c.iter()) {
                    if matches!(actions.get(child), Ok(Action::SetPair(_))) {
                        commands.entity(child).despawn();
                    }
                }
                commands.entity(entity).with_children(|parent| {
                    teleport::spawn_pairs(parent, &world, pos, locale.t("teleport.none"));
                });
                style.display = Display::Flex;
                visibility.set_if_neq(Visibility::Hidden);
                continue;
            }
        }
        DropdownSurface::sync(
            open,
            &mut style,
            &mut visibility,
            node,
            trigger,
            viewport,
            false,
        );
    }
}

/// 行和文本共用字段标记；字段没有值时隐藏对应行。
#[derive(Component, Clone, Copy)]
pub(crate) enum Field {
    Mode,
    Period,
    Offset,
    Acceptor,
    AcceptorId,
    Sign,
    Teleport,
    Pair,
    Facing(Slot),
}

impl Field {
    /// 将编辑操作和刷新范围限定到当前面板。
    fn panel(self) -> UiPanelId {
        match self {
            Self::Mode | Self::Period | Self::Offset | Self::Acceptor => UiPanelId::Generator,
            Self::Facing(slot) => slot.panel(),
            Self::Sign => UiPanelId::Sign,
            Self::Teleport | Self::Pair => UiPanelId::Teleport,
            Self::AcceptorId => UiPanelId::Goal,
        }
    }
    /// 生成名称、只读编号或步进控件。
    pub fn spawn(self, panel: &mut ChildSpawnerCommands, label: &'static str) {
        let style = if matches!(self, Self::Sign) {
            Row::Centered
        } else {
            Row::Property
        };
        style.spawn(panel, label, self, |row| match self {
            Self::Sign => spawn_name_field(row, NameField::Sign, self, "-", 16.0),
            Self::Teleport => spawn_name_field(row, NameField::Teleport, self, "", 18.0),
            Self::AcceptorId => {
                row.spawn((components::text("-", 18.0, components::CONTROL_TEXT), self));
            }
            Self::Mode => {
                row.spawn(Node {
                    width: px(180),
                    ..default()
                })
                .with_children(|container| {
                    container
                        .spawn(components::segmented())
                        .with_children(|group| {
                            group.spawn((
                                components::localized_segment("generator.mode_period"),
                                ModeChoice::Period,
                            ));
                            group.spawn((
                                components::localized_segment("generator.mode_link"),
                                ModeChoice::Link,
                            ));
                        });
                });
            }
            Self::Period | Self::Offset | Self::Acceptor => {
                spawn_stepper(row, self, matches!(self, Self::Period | Self::Offset));
            }
            Self::Pair | Self::Facing(_) => {}
        });
    }
    /// 在原位编辑名称，保留告示清空与传送口禁止空名的不同约束。
    fn edit(self, commands: &mut Commands, blocks: &WorldBlocks, pos: IVec3) {
        const TELEPORT_NAME_LIMIT: usize = 24;
        let (field, current, limit) = match self {
            Self::Sign if blocks.blocks().contains_key(&pos) => (
                NameField::Sign,
                blocks.sign_settings(pos).text.unwrap_or_default(),
                None,
            ),
            Self::Teleport => (
                NameField::Teleport,
                blocks.teleport_settings(pos).name,
                Some(TELEPORT_NAME_LIMIT),
            ),
            _ => return,
        };
        edit_name(commands, field, current, limit, move |requested, world| {
            let trimmed = requested.trim();
            if matches!(self, Self::Teleport) {
                if trimmed.is_empty() {
                    return;
                }
                // 传送口仅改名，不重建场景。
                let changed = world.resource_scope(|world, mut history: Mut<EditHistory>| {
                    let mut blocks = world.resource_mut::<WorldBlocks>();
                    apply_block_settings_with_history(&mut history, &mut blocks, pos, |world| {
                        let mut portal = world.teleport_settings(pos);
                        portal.name = trimmed.chars().take(TELEPORT_NAME_LIMIT).collect();
                        world.set_teleport_settings(pos, portal);
                    })
                });
                if changed {
                    world.resource_mut::<SolutionState>().dirty = true;
                }
            } else {
                let text = (!trimmed.is_empty()).then(|| trimmed.to_owned());
                world
                    .commands()
                    .run_system_cached_with(commit_sign_text, (pos, text));
            }
        });
    }

    /// 按模式显示生成器参数，名称占位符只用于展示。
    fn value(self, world: &WorldBlocks, pos: IVec3, locale: &I18n) -> Option<String> {
        let acceptor = |anchor: Option<IVec3>| {
            anchor
                .and_then(|p| world.acceptor_id_at(p))
                .map(|id| format!("#{}", id.0))
                .unwrap_or_else(|| "-".to_owned())
        };
        Some(match self {
            Self::Sign => world
                .sign_settings(pos)
                .text
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "-".to_owned()),
            Self::Teleport => world.teleport_settings(pos).name,
            Self::Pair => world
                .teleport_partner(pos)
                .map(|pair| world.teleport_settings(pair).name)
                .unwrap_or_else(|| locale.t("teleport.none").to_owned()),
            Self::AcceptorId => acceptor(Some(pos)),
            Self::Mode => return None,
            Self::Period | Self::Offset | Self::Acceptor => {
                match (self, world.generator_settings(pos).mode) {
                    (Self::Period, GeneratorMode::Period { period, .. }) => period.to_string(),
                    (Self::Offset, GeneratorMode::Period { offset, .. }) => offset.to_string(),
                    (Self::Acceptor, GeneratorMode::Link { anchor }) => acceptor(anchor),
                    _ => return None,
                }
            }
            Self::Facing(_) => return None,
        })
    }
}

/// 仅在面板挂载、切换语言或世界更新时写入当前字段。
fn sync_fields(
    mut commands: Commands,
    choices: Query<(Entity, &ModeChoice, Has<Checked>)>,
    nav: Res<UiNavigation>,
    world: Res<WorldBlocks>,
    locale: Res<I18n>,
    mut fields: Query<(Ref<Field>, &mut Node, Option<&mut Text>)>,
    mut buttons: Query<(&Action, &mut components::ButtonSkin)>,
) {
    let Some(pos) = nav.active_block_pos() else {
        return;
    };
    let changed = nav.is_changed() || world.is_changed() || locale.is_changed();
    for (field, mut node, text) in &mut fields {
        if nav.active_panel() != Some(field.panel()) || !(changed || field.is_added()) {
            continue;
        }
        if matches!(*field, Field::Mode) {
            let active = ModeChoice::current(world.generator_settings(pos).mode);
            for (entity, choice, checked) in &choices {
                if (*choice == active) != checked {
                    if checked {
                        commands.entity(entity).remove::<Checked>();
                    } else {
                        commands.entity(entity).insert(Checked);
                    }
                }
            }
            continue;
        }
        let visible = if let Field::Facing(slot) = *field {
            let (material, facing) = match slot {
                Slot::Generator => {
                    let s = world.generator_settings(pos);
                    (s.material, s.facing)
                }
                Slot::Goal => {
                    let s = world.goal_settings(pos);
                    (s.material, s.facing)
                }
                _ => continue,
            };
            let directional = material.is_some_and(|id| BlockKind::Material(id).is_directional());
            if directional {
                for (action, mut skin) in &mut buttons {
                    if let Action::Face(owner, angle) = action
                        && *owner == slot
                        && skin.selected != (*angle == facing)
                    {
                        skin.selected = *angle == facing;
                    }
                }
            }
            directional
        } else {
            let value = field.value(&world, pos, &locale);
            if let Some(mut text) = text {
                if let Some(value) = value {
                    text.set_if_neq(Text::new(value));
                }
                continue;
            }
            value.is_some()
        };
        components::show_if(&mut node, visible);
    }
}

/// 提交告示文字时将图标清空，使用同一次编辑结果刷新并标脏。
fn commit_sign_text(
    In((pos, text)): In<(IVec3, Option<String>)>,
    mut history: ResMut<EditHistory>,
    mut world: EditableWorldParams,
    mut solution: ResMut<SolutionState>,
) {
    let mut tx = EditTx {
        history: &mut history,
        edit: &mut world,
    };
    if tx.settings(pos, |world| {
        world.set_sign_settings(
            pos,
            SignSettings {
                text,
                display: None,
            },
        )
    }) {
        solution.dirty = true;
    }
}
