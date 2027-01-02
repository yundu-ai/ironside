use std::cell::Cell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEvent, WidgetNode,
    WidgetSemantics,
};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
    WidgetInteractionState,
};
use ironside_engine::runtime::Runtime;
use ironside_widget::{col, on_click, row, spacer, spacer_px, stack, ui};

#[test]
fn style_builder_sets_layout_visuals_and_state_overrides() {
    let s = Style::empty()
        .flex_row()
        .gap(10.0)
        .main_align(FlexAlign::SpaceBetween)
        .cross_align(FlexAlign::Center)
        .size(200.0, 48.0)
        .padding_xy(12.0, 8.0)
        .radius(6.0)
        .bg(Color::rgb(10, 20, 30))
        .color(Color::white())
        .border(1.0, Color::rgb(40, 50, 60))
        .overflow(Overflow::Clip)
        .opacity(0.9)
        .font_size(15.0)
        .bold()
        .on_hover(Style::empty().bg(Color::rgb(20, 40, 60)))
        .on_disabled(Style::empty().opacity(0.4));

    assert_eq!(
        s.layout,
        Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Row,
            main_align: FlexAlign::SpaceBetween,
            cross_align: FlexAlign::Center,
            gap: 10.0,
        }))
    );
    assert_eq!(s.width, Some(200.0));
    assert_eq!(s.height, Some(48.0));
    assert_eq!(s.corner_radius, Some(6.0));
    assert_eq!(s.overflow, Some(Overflow::Clip));

    let hovered = s.resolve_for_state(WidgetInteractionState {
        hovered: true,
        ..Default::default()
    });
    assert_eq!(hovered.background_color, Some(Color::rgb(20, 40, 60)));

    let disabled = s.resolve_for_state(WidgetInteractionState {
        disabled: true,
        ..Default::default()
    });
    assert_eq!(disabled.opacity, Some(0.4));
}

struct ScopedEventsPage {
    child_a_clicks: Rc<Cell<usize>>,
    child_b_clicks: Rc<Cell<usize>>,
    parent_events: Rc<Cell<usize>>,
}

impl Component for ScopedEventsPage {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let a_clicks = Rc::clone(&self.child_a_clicks);
        let b_clicks = Rc::clone(&self.child_b_clicks);
        let p_events = Rc::clone(&self.parent_events);
        ui! {
            col {
                style: Style::empty().gap(8.0),
                on_event(ctx): move |_| {
                    p_events.set(p_events.get() + 1);
                    EventPropagation::Continue
                },
                row {
                    style: Style::empty().gap(4.0),
                    text("Child A") {
                        semantics: WidgetSemantics::new(
                            SemanticKey::new("page/child-a").unwrap(),
                            SemanticRole::Button,
                        ),
                        focusable: true,
                        on_click: move || a_clicks.set(a_clicks.get() + 1),
                    }
                    spacer
                    container {
                        semantics: WidgetSemantics::new(
                            SemanticKey::new("page/child-b").unwrap(),
                            SemanticRole::Button,
                        ),
                        focusable(ctx): true,
                        on_event(ctx): move |ev| {
                            if matches!(ev, Event::Pointer(_)) {
                                b_clicks.set(b_clicks.get() + 1);
                                EventPropagation::Stop
                            } else {
                                EventPropagation::Continue
                            }
                        },
                        text("Child B")
                    }
                }
                spacer(12.0)
            }
        }
    }
}

fn find_by_key(rt: &Runtime, key: &str) -> ironside_core::types::WidgetId {
    let tree = rt.widget_tree().unwrap();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        if let Some(w) = tree.get(id) {
            if w.semantics().is_some_and(|s| s.key.as_str() == key) {
                return id;
            }
            stack.extend_from_slice(w.children());
        }
    }
    panic!("missing semantic key {key}");
}

#[test]
fn ui_macro_binds_child_events_and_focusable_to_target_child_not_outer_parent() {
    let a_clicks = Rc::new(Cell::new(0));
    let b_clicks = Rc::new(Cell::new(0));
    let p_events = Rc::new(Cell::new(0));

    let mut rt = Runtime::new();
    let root = rt.mount(ScopedEventsPage {
        child_a_clicks: Rc::clone(&a_clicks),
        child_b_clicks: Rc::clone(&b_clicks),
        parent_events: Rc::clone(&p_events),
    });

    // Outer root must NOT inherit child focusable flag.
    assert!(!rt.is_focusable(root));

    let id_a = find_by_key(&rt, "page/child-a");
    let id_b = find_by_key(&rt, "page/child-b");
    assert!(rt.is_focusable(id_a));
    assert!(rt.is_focusable(id_b));

    // Clicking child A triggers only child A (on_click stops propagation).
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        id_a,
        (0.0, 0.0),
        PointerButton::Left,
    )))
    .unwrap();
    assert_eq!(a_clicks.get(), 1);
    assert_eq!(b_clicks.get(), 0);
    assert_eq!(p_events.get(), 0);

    // Clicking child B triggers only child B.
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        id_b,
        (0.0, 0.0),
        PointerButton::Left,
    )))
    .unwrap();
    assert_eq!(a_clicks.get(), 1);
    assert_eq!(b_clicks.get(), 1);
    assert_eq!(p_events.get(), 0);

    // Clicking root directly triggers only parent_events, NOT child handlers.
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        root,
        (0.0, 0.0),
        PointerButton::Left,
    )))
    .unwrap();
    assert_eq!(a_clicks.get(), 1);
    assert_eq!(b_clicks.get(), 1);
    assert_eq!(p_events.get(), 1);
}

#[test]
fn layout_primitives_and_inline_on_click_helper_work_cleanly() {
    let hits = Rc::new(Cell::new(0usize));
    let hits_cb = Rc::clone(&hits);
    struct HelperPage(Rc<Cell<usize>>);
    impl Component for HelperPage {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let hits = Rc::clone(&self.0);
            let clickable = on_click(
                WidgetNode::text("Tap").semantics(WidgetSemantics::new(
                    SemanticKey::new("tap").unwrap(),
                    SemanticRole::Button,
                )),
                move || hits.set(hits.get() + 1),
            );
            col([row([clickable, spacer()]), stack([spacer_px(4.0)])])
        }
    }

    let mut rt = Runtime::new();
    let _ = rt.mount(HelperPage(hits_cb));
    let tap_id = find_by_key(&rt, "tap");
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        tap_id,
        (0.0, 0.0),
        PointerButton::Left,
    )))
    .unwrap();
    assert_eq!(hits.get(), 1);
}

#[test]
fn ui_macro_row_preserves_horizontal_direction_with_gap_style() {
    use ironside_core::style::{FlexDirection, LayoutMode};

    let node = ui! {
        row {
            style: Style::empty().gap(8.0),
            text("A"),
            text("B"),
        }
    };
    let style = match node {
        WidgetNode::Container { style, .. } => style.expect("row must have style"),
        other => panic!("expected Container node, got {other:?}"),
    };
    match style.layout {
        Some(LayoutMode::Flex(flex)) => {
            assert_eq!(flex.direction, FlexDirection::Row);
            assert_eq!(flex.gap, 8.0);
        }
        other => panic!("expected Flex(Row) layout, got {other:?}"),
    }
}
