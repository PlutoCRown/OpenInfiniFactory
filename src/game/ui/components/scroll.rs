use bevy::input::mouse::MouseScrollPixelsPerLine;
use bevy::prelude::*;
use bevy::ui_widgets::{ScrollArea, Slider, TextInput};

/// 横向列表把普通鼠标滚轮映射到横轴，布局和裁剪仍由 Bevy 负责。
#[derive(Component)]
#[require(ScrollPosition)]
pub struct HorizontalWheelScroll;

/// 占满父级剩余高度的原生纵向滚动容器。
pub fn scroll_container() -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_height: Val::Px(0.0),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollArea,
    )
}

/// 普通文档流中的滚动内容列，内容尺寸由布局引擎计算。
pub fn scroll_content(horizontal_padding: f32) -> impl Bundle {
    Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(8.0),
        padding: UiRect::horizontal(Val::Px(horizontal_padding)),
        flex_shrink: 0.0,
        ..default()
    }
}

/// 横向列表同时支持触控板横滑与鼠标纵向滚轮。
pub fn horizontal_scroll(
    mut event: On<PointerScroll>,
    conversion: Res<MouseScrollPixelsPerLine>,
    mut areas: Query<(&ComputedNode, &mut ScrollPosition), With<HorizontalWheelScroll>>,
) {
    let Ok((node, mut position)) = areas.get_mut(event.entity) else {
        return;
    };
    let delta = event.to_pixels(&conversion);
    let max = ((node.content_size().x - node.size().x) * node.inverse_scale_factor()).max(0.0);
    let next = (position.x - delta.x - delta.y).clamp(0.0, max);
    if position.x != next {
        position.x = next;
    }
    event.propagate(false);
}

/// 触控或鼠标拖动原生滚动位置，遇到滑条或文本输入时交给控件处理。
pub fn scroll_dragged(
    mut event: On<PointerDrag>,
    mut areas: Query<(&Node, &ComputedNode, &mut ScrollPosition)>,
    parents: Query<&ChildOf>,
    controls: Query<(), Or<(With<Slider>, With<TextInput>)>>,
    ui_scale: Res<UiScale>,
) {
    if event.button != PointerButton::Primary {
        return;
    }
    let mut entity = event.entity;
    loop {
        if controls.contains(entity) {
            return;
        }
        if let Ok((node, computed, mut position)) = areas.get_mut(entity) {
            let max = ((computed.content_size() - computed.size())
                * computed.inverse_scale_factor())
            .max(Vec2::ZERO);
            let delta = event.delta / ui_scale.0.max(0.01);
            let mut next = position.0;
            if node.overflow.x == OverflowAxis::Scroll {
                next.x = (next.x - delta.x).clamp(0.0, max.x);
            }
            if node.overflow.y == OverflowAxis::Scroll {
                next.y = (next.y - delta.y).clamp(0.0, max.y);
            }
            if position.0 != next {
                position.0 = next;
                event.propagate(false);
                return;
            }
            // 内层已到边界时，继续尝试外层滚动区域。
        }
        let Ok(parent) = parents.get(entity) else {
            return;
        };
        entity = parent.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::NormalizedRenderTarget;
    use bevy::input::{mouse::MouseScrollUnit, touch::TouchPhase};
    use bevy::picking::{
        backend::HitData,
        pointer::{Location, PointerId},
        prelude::Pointer,
    };
    use bevy::ui_widgets::ScrollAreaPlugin;

    /// 嵌套内容的滚轮只作用于目标视口，并按实际布局尺寸限制范围。
    #[test]
    fn scrolling_targets_one_viewport_and_uses_measured_bounds() {
        let mut app = App::new();
        app.init_resource::<MouseScrollPixelsPerLine>()
            .add_plugins(ScrollAreaPlugin)
            .add_observer(horizontal_scroll);
        let vertical = app
            .world_mut()
            .spawn((
                scroll_container(),
                ComputedNode {
                    size: Vec2::splat(100.0),
                    content_size: Vec2::new(100.0, 300.0),
                    ..default()
                },
            ))
            .id();
        let child = app.world_mut().spawn(ChildOf(vertical)).id();
        let other = app.world_mut().spawn(scroll_container()).id();
        let horizontal = app
            .world_mut()
            .spawn((
                HorizontalWheelScroll,
                ComputedNode {
                    size: Vec2::splat(100.0),
                    content_size: Vec2::new(250.0, 100.0),
                    ..default()
                },
            ))
            .id();
        let pointer = Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::None {
                    width: 100,
                    height: 100,
                },
                position: Vec2::ZERO,
            },
        );
        // 指针冒泡查询包含 Window，无窗口测试也需注册这个组件。
        app.world_mut().register_component::<Window>();
        app.update();
        for (entity, y) in [(child, -35.0), (horizontal, -500.0)] {
            app.world_mut().trigger(PointerScroll {
                entity,
                pointer: pointer.clone(),
                unit: MouseScrollUnit::Pixel,
                x: 0.0,
                y,
                hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
                phase: TouchPhase::Moved,
            });
        }
        assert_eq!(app.world().get::<ScrollPosition>(vertical).unwrap().y, 35.0);
        assert_eq!(
            app.world().get::<ScrollPosition>(other).unwrap().0,
            Vec2::ZERO
        );
        assert_eq!(
            app.world().get::<ScrollPosition>(horizontal).unwrap().x,
            150.0
        );
    }
}
