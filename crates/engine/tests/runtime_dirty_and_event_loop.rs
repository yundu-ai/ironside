use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, Modifiers, OverlaySpec, PointerButton,
    PointerEvent, PointerEventKind, ScrollDelta, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::style::{
    Color, FlexLayout, LayoutMode, Overflow, StateStyle, Style, StyleTransition, TransitionEasing,
};
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::{Easing, Runtime, RuntimeDirtyFlags, ScrollOffset, TransitionSpec};
use ironside_reactivity::Signal;

struct HoverScrollTransitionApp {
    label: Signal<String>,
    show_overlay: Signal<bool>,
}

impl Component for HoverScrollTransitionApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = vec![
            WidgetNode::container(vec![WidgetNode::text(self.label.get())]).with_style(Style {
                width: Some(120.0),
                height: Some(40.0),
                background_color: Some(Color::rgb(20, 30, 40)),
                states: Some(Box::new(StateStyle {
                    hovered: Style {
                        background_color: Some(Color::rgb(60, 90, 120)),
                        ..Style::empty()
                    },
                    pressed: Style {
                        background_color: Some(Color::rgb(120, 40, 40)),
                        ..Style::empty()
                    },
                    ..StateStyle::default()
                })),
                transition: Some(StyleTransition {
                    duration_ms: 160,
                    easing: TransitionEasing::Linear,
                }),
                ..Style::default()
            }),
            WidgetNode::container(
                (0..8)
                    .map(|_| {
                        WidgetNode::container(vec![]).with_style(Style {
                            width: Some(160.0),
                            height: Some(40.0),
                            flex_shrink: Some(0.0),
                            ..Style::default()
                        })
                    })
                    .collect(),
            )
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                width: Some(180.0),
                height: Some(100.0),
                overflow: Some(Overflow::Auto),
                ..Style::default()
            }),
        ];

        if self.show_overlay.get() {
            children.push(WidgetNode::overlay(
                OverlaySpec::modal(),
                WidgetNode::container(vec![WidgetNode::text("Modal")]).with_style(Style {
                    width: Some(120.0),
                    height: Some(60.0),
                    ..Style::default()
                }),
            ));
        }

        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(300.0),
            height: Some(240.0),
            ..Style::default()
        })
    }
}

#[test]
fn dirty_flags_track_tree_hover_pressed_scroll_scrollbar_transition_overlay_and_focus() {
    let label = Signal::new("init".to_string());
    let show_overlay = Signal::new(false);
    let mut rt = Runtime::new();
    let root_id = rt.mount(HoverScrollTransitionApp {
        label,
        show_overlay,
    });

    assert!(rt.has_visual_dirty());
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::WIDGET_TREE)
    );
    assert!(!rt.has_visual_dirty());

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(300.0, 240.0), &MonospaceTextMeasurer::default());

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let btn_id = root_children[0];
    let list_id = root_children[1];
    let list_rect = layout.geometry(list_id).unwrap().rect;

    // Hover state change marks INTERACTION_STATE.
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(btn_id),
        PointerEvent {
            kind: PointerEventKind::Move,
            click_count: 0,
            ..PointerEvent::down(btn_id, (10.0, 10.0), PointerButton::Left)
        },
    )
    .unwrap();
    let hover_dirty = rt.take_dirty_flags();
    assert!(hover_dirty.contains(RuntimeDirtyFlags::INTERACTION_STATE));
    assert!(!rt.has_visual_dirty());

    // Pressed Down/Up marks INTERACTION_STATE.
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(btn_id),
        PointerEvent::down(btn_id, (10.0, 10.0), PointerButton::Left),
    )
    .unwrap();
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::INTERACTION_STATE)
    );

    rt.dispatch_pointer_with_layout(
        &layout,
        Some(btn_id),
        PointerEvent {
            kind: PointerEventKind::Up,
            ..PointerEvent::down(btn_id, (10.0, 10.0), PointerButton::Left)
        },
    )
    .unwrap();
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::INTERACTION_STATE)
    );

    // Scrollbar drag marks SCROLL on Down/Move/Up.
    let bar_x = list_rect.x + list_rect.width - 2.0;
    let bar_y = list_rect.y + 4.0;
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(list_id),
        PointerEvent::down(list_id, (bar_x, bar_y), PointerButton::Left),
    )
    .unwrap();
    assert!(rt.take_dirty_flags().contains(RuntimeDirtyFlags::SCROLL));

    rt.dispatch_pointer_with_layout(
        &layout,
        Some(list_id),
        PointerEvent {
            kind: PointerEventKind::Move,
            click_count: 0,
            ..PointerEvent::down(list_id, (bar_x, bar_y + 40.0), PointerButton::Left)
        },
    )
    .unwrap();
    assert!(rt.scroll_offset(list_id).y > 0.0);
    assert!(rt.take_dirty_flags().contains(RuntimeDirtyFlags::SCROLL));

    rt.dispatch_pointer_with_layout(
        &layout,
        Some(list_id),
        PointerEvent {
            kind: PointerEventKind::Up,
            ..PointerEvent::down(list_id, (bar_x, bar_y + 40.0), PointerButton::Left)
        },
    )
    .unwrap();
    assert!(rt.take_dirty_flags().contains(RuntimeDirtyFlags::SCROLL));

    // Active transition start + advance_time interpolation frames mark TRANSITION.
    rt.start_scalar_transition(
        btn_id,
        "opacity",
        1.0,
        0.2,
        TransitionSpec::new(Duration::from_millis(100), Easing::Linear),
    );
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::TRANSITION)
    );

    rt.advance_time(Duration::from_millis(50));
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::TRANSITION)
    );

    // Final completion frame marks TRANSITION; subsequent idle ticks stay clean.
    rt.advance_time(Duration::from_millis(100));
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::TRANSITION)
    );
    rt.advance_time(Duration::from_millis(120));
    assert!(!rt.has_visual_dirty());

    // Overlay open marks OVERLAY + WIDGET_TREE; close modal before focusing background button.
    show_overlay.set(true);
    rt.update();
    let overlay_dirty = rt.take_dirty_flags();
    assert!(overlay_dirty.contains(RuntimeDirtyFlags::OVERLAY));
    assert!(overlay_dirty.contains(RuntimeDirtyFlags::WIDGET_TREE));
    show_overlay.set(false);
    rt.update();
    let _ = rt.take_dirty_flags();

    // Focus change marks FOCUS.
    rt.set_focus(Some(btn_id)).unwrap();
    assert!(rt.take_dirty_flags().contains(RuntimeDirtyFlags::FOCUS));
    rt.set_focus(Some(btn_id)).unwrap();
    assert!(!rt.has_visual_dirty());

    // Signal-driven widget rebuild marks WIDGET_TREE.
    label.set("updated".to_string());
    rt.update();
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::WIDGET_TREE)
    );
}

#[derive(Clone)]
struct TabAwareControl {
    name: &'static str,
    consume_plain_tab: bool,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for TabAwareControl {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let name = self.name;
        let consume = self.consume_plain_tab;
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            if let Event::Keyboard(kb) = event {
                let no_cmd = !kb.modifiers.ctrl && !kb.modifiers.alt && !kb.modifiers.meta;
                if kb.key == Key::Tab && consume && no_cmd {
                    log.borrow_mut().push(format!(
                        "{name}:{}",
                        if kb.modifiers.shift {
                            "unindent"
                        } else {
                            "indent"
                        }
                    ));
                    return EventPropagation::Stop;
                }
            }
            EventPropagation::Continue
        });
        WidgetNode::text(self.name)
    }
}

struct TabPriorityApp {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for TabPriorityApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(TabAwareControl {
                name: "editor",
                consume_plain_tab: true,
                log: Rc::clone(&self.log),
            }),
            WidgetNode::component(TabAwareControl {
                name: "button",
                consume_plain_tab: false,
                log: Rc::clone(&self.log),
            }),
        ])
    }
}

#[test]
fn dispatch_keyboard_lets_focused_widget_consume_tab_before_cycling_focus() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut rt = Runtime::new();
    let root = rt.mount(TabPriorityApp {
        log: Rc::clone(&log),
    });
    let children = rt.get_widget(root).unwrap().children().to_vec();
    let (editor_id, button_id) = (children[0], children[1]);

    // No focus yet -> Tab focuses first focusable widget.
    assert_eq!(
        rt.dispatch_keyboard(Key::Tab, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(rt.focused_widget(), Some(editor_id));

    // Focused editor consumes plain Tab and Shift+Tab; focus must NOT move.
    assert_eq!(
        rt.dispatch_keyboard(Key::Tab, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(rt.focused_widget(), Some(editor_id));

    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    assert_eq!(rt.dispatch_keyboard_handled(Key::Tab, shift), Ok(true));
    assert_eq!(rt.focused_widget(), Some(editor_id));
    assert_eq!(*log.borrow(), vec!["editor:indent", "editor:unindent"]);

    // Ctrl+Tab returns Continue from editor -> runtime cycles focus to button.
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert_eq!(rt.dispatch_keyboard_handled(Key::Tab, ctrl), Ok(true));
    assert_eq!(rt.focused_widget(), Some(button_id));

    // Button returns Continue for plain Tab -> runtime cycles focus back to editor.
    assert_eq!(
        rt.dispatch_keyboard(Key::Tab, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(rt.focused_widget(), Some(editor_id));
}

struct ScrollableFocusItem {
    height: f32,
}

impl Component for ScrollableFocusItem {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        WidgetNode::container(vec![]).with_style(Style {
            width: Some(160.0),
            height: Some(self.height),
            flex_shrink: Some(0.0),
            ..Style::default()
        })
    }
}

struct DisabledAndScrollableFocusForm;

impl Component for DisabledAndScrollableFocusForm {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let items = (0..6)
            .map(|_| WidgetNode::component(ScrollableFocusItem { height: 40.0 }))
            .collect();
        WidgetNode::container(items).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(180.0),
            height: Some(100.0),
            overflow: Some(Overflow::Auto),
            ..Style::default()
        })
    }
}

#[test]
fn disabled_widgets_are_excluded_from_focus_traversal_and_focus_scrolls_into_view() {
    let mut rt = Runtime::new();
    let root = rt.mount(DisabledAndScrollableFocusForm);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(180.0, 100.0), &MonospaceTextMeasurer::default());

    let items = rt.get_widget(root).unwrap().children().to_vec();
    // Disable items[1] and items[2]; focus traversal must skip both.
    rt.set_disabled(items[1], true);
    rt.set_disabled(items[2], true);

    assert!(!rt.is_focusable(items[1]));
    assert!(!rt.is_focusable(items[2]));
    assert_eq!(rt.nearest_focusable(items[1]), None);
    assert!(rt.is_focusable(items[0]));
    assert!(rt.is_focusable(items[3]));

    let _ = rt.take_dirty_flags();

    // First Tab -> items[0] (y=0..40, already visible).
    assert_eq!(
        rt.dispatch_keyboard_with_layout(&layout, Key::Tab, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(rt.focused_widget(), Some(items[0]));
    assert_eq!(rt.scroll_offset(root).y, 0.0);

    // Second Tab skips disabled items[1] & items[2] -> items[3] (y=120..160, offscreen in 100px vp).
    let _ = rt.take_dirty_flags();
    assert_eq!(
        rt.dispatch_keyboard_with_layout(&layout, Key::Tab, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(rt.focused_widget(), Some(items[3]));
    assert!(
        rt.scroll_offset(root).y >= 59.0,
        "expected scroll_into_view to reveal items[3], got offset.y={}",
        rt.scroll_offset(root).y
    );
    let dirty = rt.take_dirty_flags();
    assert!(dirty.contains(RuntimeDirtyFlags::FOCUS));
    assert!(dirty.contains(RuntimeDirtyFlags::SCROLL));
}

struct SelfScrollableEditor {
    recorded_local: Rc<RefCell<Option<(f32, f32)>>>,
}

impl Component for SelfScrollableEditor {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let recorded = Rc::clone(&self.recorded_local);
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
            {
                *recorded.borrow_mut() = Some(p.local_position());
                return EventPropagation::Stop;
            }
            EventPropagation::Continue
        });

        let rows = (0..12)
            .map(|i| {
                WidgetNode::text(format!("line {i}")).with_style(Style {
                    width: Some(180.0),
                    height: Some(20.0),
                    flex_shrink: Some(0.0),
                    ..Style::default()
                })
            })
            .collect();

        WidgetNode::container(rows).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(200.0),
            height: Some(100.0),
            overflow: Some(Overflow::Auto),
            ..Style::default()
        })
    }
}

#[test]
fn local_position_accounts_for_target_widget_own_scroll_offset() {
    let recorded_local = Rc::new(RefCell::new(None));
    let mut rt = Runtime::new();
    let editor_id = rt.mount(SelfScrollableEditor {
        recorded_local: Rc::clone(&recorded_local),
    });

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &MonospaceTextMeasurer::default());

    // Scroll the editor itself down by 100px (5 lines of 20px).
    rt.set_scroll_offset(editor_id, ScrollOffset { x: 0.0, y: 100.0 });
    assert!(rt.handle_wheel(&layout, editor_id, ScrollDelta::Pixels(0.0, 20.0)));
    assert_eq!(rt.scroll_offset(editor_id).y, 120.0);

    // Click at viewport-top (x=25, y=15); with own scroll_offset.y=120, local content y must be 135.
    let hit = rt.hit_test_with_overlays(&layout, ironside_core::geometry::Point::new(25.0, 15.0));
    assert!(hit.is_some());
    rt.dispatch_pointer_with_layout(
        &layout,
        hit,
        PointerEvent::down(hit.unwrap(), (25.0, 15.0), PointerButton::Left),
    )
    .unwrap();

    let local = recorded_local.borrow().expect("recorded local_position");
    assert!(
        (local.0 - 25.0).abs() < 1e-3 && (local.1 - 135.0).abs() < 1e-3,
        "expected local_position=(25.0, 135.0) including own scroll_offset, got {local:?}"
    );
}
