//! WHATWG DOM §2.2 Interface Event & §2.9 Dispatching events
//! exercised against real `ironside_engine::runtime::Runtime` 3-phase event dispatch.

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, DismissEvent, DismissReason, DragEvent, DragEventKind, DragPayload,
    Event, EventPropagation, ExternalDropEvent, ExternalDropKind, FocusEvent, GestureEvent,
    GestureKind, ImeEvent, ImeEventKind, Key, KeyboardEvent, Modifiers, PointerButton,
    PointerEvent, PointerEventKind, PointerType, ScrollDelta, SwipeDirection, WheelEvent,
    WidgetNode, WindowEvent,
};
use ironside_core::types::{Error, WidgetId};
use ironside_engine::runtime::Runtime;

fn kb_enter(widget_id: WidgetId) -> Event {
    Event::Keyboard(KeyboardEvent {
        widget_id,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    })
}

fn pointer_event(widget_id: WidgetId, kind: PointerEventKind) -> Event {
    Event::Pointer(PointerEvent {
        widget_id,
        position: (10.0, 20.0),
        local_position: Some((10.0, 20.0)),
        button: PointerButton::Left,
        kind,
        pointer_type: PointerType::Mouse,
        pointer_id: 1,
        click_count: 1,
        modifiers: Modifiers::default(),
    })
}

/// WHATWG DOM §2.2 Interface Event:
/// Truth table for all 6 `EventPropagation` variants (`stops_propagation`, `stops_immediate`,
/// `prevents_default`).
#[test]
fn dom_event_propagation_flags_truth_table() {
    let cases = [
        (EventPropagation::Continue, false, false, false),
        (EventPropagation::Stop, true, false, false),
        (EventPropagation::StopImmediate, true, true, false),
        (EventPropagation::PreventDefault, false, false, true),
        (EventPropagation::StopAndPreventDefault, true, false, true),
        (
            EventPropagation::StopImmediateAndPreventDefault,
            true,
            true,
            true,
        ),
    ];
    for (prop, stop, imm, prevent) in cases {
        assert_eq!(prop.stops_propagation(), stop, "{prop:?}");
        assert_eq!(prop.stops_immediate(), imm, "{prop:?}");
        assert_eq!(prop.prevents_default(), prevent, "{prop:?}");
    }
}

/// WHATWG DOM §2.2 Event target resolution across all Ironside `Event` variants.
#[test]
fn dom_event_target_widget_id_matrix() {
    let wid = WidgetId::new(77);
    let targeted = [
        pointer_event(wid, PointerEventKind::Down),
        Event::Gesture(GestureEvent {
            widget_id: wid,
            kind: GestureKind::Swipe {
                direction: SwipeDirection::Left,
                velocity: 100.0,
            },
            modifiers: Modifiers::default(),
        }),
        Event::Wheel(WheelEvent {
            widget_id: wid,
            delta: ScrollDelta::Lines(0.0, -3.0),
            position: (0.0, 0.0),
            modifiers: Modifiers::default(),
        }),
        kb_enter(wid),
        Event::Ime(ImeEvent {
            widget_id: wid,
            kind: ImeEventKind::Commit("hi".into()),
        }),
        Event::ExternalDrop(ExternalDropEvent {
            widget_id: wid,
            kind: ExternalDropKind::Leave,
        }),
        Event::Drag(DragEvent {
            widget_id: wid,
            kind: DragEventKind::Start {
                payload: DragPayload::text("a"),
                position: (0.0, 0.0),
            },
        }),
        Event::Focus(FocusEvent {
            widget_id: wid,
            focused: true,
        }),
        Event::FocusIn(FocusEvent {
            widget_id: wid,
            focused: true,
        }),
        Event::FocusOut(FocusEvent {
            widget_id: wid,
            focused: false,
        }),
        Event::Dismiss(DismissEvent {
            widget_id: wid,
            reason: DismissReason::Escape,
        }),
    ];
    for ev in targeted {
        assert_eq!(ev.target_widget_id(), Some(wid));
    }

    assert_eq!(
        Event::Window(WindowEvent::Resize(800, 600)).target_widget_id(),
        None
    );
    assert_eq!(
        Event::Window(WindowEvent::FullscreenChanged(true)).target_widget_id(),
        None
    );
}

#[derive(Clone)]
struct PhaseNodeSpec {
    name: &'static str,
    capture_props: Vec<EventPropagation>,
    bubble_props: Vec<EventPropagation>,
}

struct ChainNode {
    specs: Vec<PhaseNodeSpec>,
    depth: usize,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for ChainNode {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let spec = &self.specs[self.depth];
        for (i, &prop) in spec.capture_props.iter().enumerate() {
            let log = self.log.clone();
            let tag = format!("{}:cap:{i}", spec.name);
            ctx.on_event_capture(move |_| {
                log.borrow_mut().push(tag.clone());
                prop
            });
        }
        for (i, &prop) in spec.bubble_props.iter().enumerate() {
            let log = self.log.clone();
            let tag = format!("{}:bub:{i}", spec.name);
            ctx.on_event(move |_| {
                log.borrow_mut().push(tag.clone());
                prop
            });
        }

        if self.depth + 1 < self.specs.len() {
            WidgetNode::container(vec![WidgetNode::component(ChainNode {
                specs: self.specs.clone(),
                depth: self.depth + 1,
                log: self.log.clone(),
            })])
        } else {
            WidgetNode::text(spec.name)
        }
    }
}

fn mount_chain(specs: Vec<PhaseNodeSpec>) -> (Runtime, WidgetId, Rc<RefCell<Vec<String>>>) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut rt = Runtime::new();
    let root_id = rt.mount(ChainNode {
        specs,
        depth: 0,
        log: log.clone(),
    });
    let mut cur = root_id;
    let tree = rt.widget_tree().expect("mounted tree");
    while let Some(&child) = tree.get(cur).and_then(|w| w.children().first()) {
        cur = child;
    }
    (rt, cur, log)
}

/// WHATWG DOM §2.9 Dispatching events:
/// Full 3-phase capture -> target (capture then bubble) -> bubble delivery on a 4-level deep
/// real `Runtime` widget tree, with multiple listeners per node invoked in registration order.
#[test]
fn dom_runtime_three_phase_capture_target_bubble_order() {
    let specs = vec![
        PhaseNodeSpec {
            name: "root",
            capture_props: vec![EventPropagation::Continue],
            bubble_props: vec![EventPropagation::Continue],
        },
        PhaseNodeSpec {
            name: "mid",
            capture_props: vec![EventPropagation::Continue],
            bubble_props: vec![EventPropagation::Continue],
        },
        PhaseNodeSpec {
            name: "inner",
            capture_props: vec![EventPropagation::Continue],
            bubble_props: vec![EventPropagation::Continue],
        },
        PhaseNodeSpec {
            name: "leaf",
            capture_props: vec![EventPropagation::Continue, EventPropagation::Continue],
            bubble_props: vec![EventPropagation::Continue, EventPropagation::Continue],
        },
    ];
    let (rt, leaf_id, log) = mount_chain(specs);

    let handled = rt.dispatch_event_handled(kb_enter(leaf_id)).unwrap();
    assert!(!handled);
    assert_eq!(
        *log.borrow(),
        vec![
            "root:cap:0",
            "mid:cap:0",
            "inner:cap:0",
            "leaf:cap:0",
            "leaf:cap:1",
            "leaf:bub:0",
            "leaf:bub:1",
            "inner:bub:0",
            "mid:bub:0",
            "root:bub:0",
        ]
    );
}

/// WHATWG DOM §2.9 `stopPropagation` vs `stopImmediatePropagation` vs `preventDefault`:
/// Table-driven verification across capture, target, and bubble phases on real `Runtime`.
#[test]
fn dom_runtime_stop_immediate_and_prevent_default_matrix() {
    struct Case {
        name: &'static str,
        specs: Vec<PhaseNodeSpec>,
        expected_handled: bool,
        expected_trace: Vec<&'static str>,
    }

    let cases = [
        Case {
            name: "capture Stop allows sibling capture listener on same node, blocks descendants",
            specs: vec![
                PhaseNodeSpec {
                    name: "root",
                    capture_props: vec![EventPropagation::Stop, EventPropagation::Continue],
                    bubble_props: vec![EventPropagation::Continue],
                },
                PhaseNodeSpec {
                    name: "leaf",
                    capture_props: vec![EventPropagation::Continue],
                    bubble_props: vec![EventPropagation::Continue],
                },
            ],
            expected_handled: true,
            expected_trace: vec!["root:cap:0", "root:cap:1"],
        },
        Case {
            name: "capture StopImmediate halts sibling listener on same node and descendants",
            specs: vec![
                PhaseNodeSpec {
                    name: "root",
                    capture_props: vec![
                        EventPropagation::StopImmediate,
                        EventPropagation::Continue,
                    ],
                    bubble_props: vec![EventPropagation::Continue],
                },
                PhaseNodeSpec {
                    name: "leaf",
                    capture_props: vec![EventPropagation::Continue],
                    bubble_props: vec![EventPropagation::Continue],
                },
            ],
            expected_handled: true,
            expected_trace: vec!["root:cap:0"],
        },
        Case {
            name: "target capture Stop still invokes target bubble listeners, blocks ancestor bubble",
            specs: vec![
                PhaseNodeSpec {
                    name: "root",
                    capture_props: vec![EventPropagation::Continue],
                    bubble_props: vec![EventPropagation::Continue],
                },
                PhaseNodeSpec {
                    name: "leaf",
                    capture_props: vec![EventPropagation::Stop],
                    bubble_props: vec![EventPropagation::Continue],
                },
            ],
            expected_handled: true,
            expected_trace: vec!["root:cap:0", "leaf:cap:0", "leaf:bub:0"],
        },
        Case {
            name: "target capture StopImmediate blocks target bubble listeners and ancestor bubble",
            specs: vec![
                PhaseNodeSpec {
                    name: "root",
                    capture_props: vec![EventPropagation::Continue],
                    bubble_props: vec![EventPropagation::Continue],
                },
                PhaseNodeSpec {
                    name: "leaf",
                    capture_props: vec![
                        EventPropagation::StopImmediate,
                        EventPropagation::Continue,
                    ],
                    bubble_props: vec![EventPropagation::Continue],
                },
            ],
            expected_handled: true,
            expected_trace: vec!["root:cap:0", "leaf:cap:0"],
        },
        Case {
            name: "PreventDefault does not stop propagation but marks event handled",
            specs: vec![
                PhaseNodeSpec {
                    name: "root",
                    capture_props: vec![EventPropagation::Continue],
                    bubble_props: vec![EventPropagation::Continue],
                },
                PhaseNodeSpec {
                    name: "leaf",
                    capture_props: vec![],
                    bubble_props: vec![EventPropagation::PreventDefault],
                },
            ],
            expected_handled: true,
            expected_trace: vec!["root:cap:0", "leaf:bub:0", "root:bub:0"],
        },
        Case {
            name: "StopImmediateAndPreventDefault stops sibling bubble and ancestors",
            specs: vec![
                PhaseNodeSpec {
                    name: "root",
                    capture_props: vec![],
                    bubble_props: vec![EventPropagation::Continue],
                },
                PhaseNodeSpec {
                    name: "leaf",
                    capture_props: vec![],
                    bubble_props: vec![
                        EventPropagation::StopImmediateAndPreventDefault,
                        EventPropagation::Continue,
                    ],
                },
            ],
            expected_handled: true,
            expected_trace: vec!["leaf:bub:0"],
        },
    ];

    for case in cases {
        let (rt, leaf_id, log) = mount_chain(case.specs);
        let handled = rt.dispatch_event_handled(kb_enter(leaf_id)).unwrap();
        assert_eq!(handled, case.expected_handled, "case: {}", case.name);
        let actual: Vec<String> = log.borrow().clone();
        let expected: Vec<String> = case
            .expected_trace
            .into_iter()
            .map(str::to_string)
            .collect();
        assert_eq!(actual, expected, "case: {}", case.name);
    }
}

/// WHATWG DOM §2.9 Bubbling vs non-bubbling events & error handling:
/// `PointerEnter`, `PointerLeave`, and `Focus` run capture + target without bubbling;
/// `PointerDown`, `FocusIn`, and `FocusOut` bubble to ancestors;
/// untargeted `WindowEvent` succeeds as unhandled; absent `WidgetId` returns `WidgetError`.
#[test]
fn dom_runtime_bubbling_matrix_and_missing_target_error() {
    let specs = vec![
        PhaseNodeSpec {
            name: "root",
            capture_props: vec![EventPropagation::Continue],
            bubble_props: vec![EventPropagation::Continue],
        },
        PhaseNodeSpec {
            name: "leaf",
            capture_props: vec![],
            bubble_props: vec![EventPropagation::Continue],
        },
    ];
    let (rt, leaf_id, log) = mount_chain(specs);

    let cases = [
        (
            "PointerEnter (non-bubbling)",
            pointer_event(leaf_id, PointerEventKind::Enter),
            vec!["root:cap:0", "leaf:bub:0"],
        ),
        (
            "PointerLeave (non-bubbling)",
            pointer_event(leaf_id, PointerEventKind::Leave),
            vec!["root:cap:0", "leaf:bub:0"],
        ),
        (
            "Focus (non-bubbling)",
            Event::Focus(FocusEvent {
                widget_id: leaf_id,
                focused: true,
            }),
            vec!["root:cap:0", "leaf:bub:0"],
        ),
        (
            "FocusIn (bubbling)",
            Event::FocusIn(FocusEvent {
                widget_id: leaf_id,
                focused: true,
            }),
            vec!["root:cap:0", "leaf:bub:0", "root:bub:0"],
        ),
        (
            "FocusOut (bubbling)",
            Event::FocusOut(FocusEvent {
                widget_id: leaf_id,
                focused: false,
            }),
            vec!["root:cap:0", "leaf:bub:0", "root:bub:0"],
        ),
        (
            "PointerDown (bubbling)",
            pointer_event(leaf_id, PointerEventKind::Down),
            vec!["root:cap:0", "leaf:bub:0", "root:bub:0"],
        ),
    ];

    for (label, ev, expected) in cases {
        log.borrow_mut().clear();
        rt.dispatch_event(ev).unwrap();
        let expected_owned: Vec<String> = expected.into_iter().map(str::to_string).collect();
        assert_eq!(*log.borrow(), expected_owned, "{label}");
    }

    // WindowEvent has no widget target and resolves cleanly as unhandled.
    log.borrow_mut().clear();
    assert!(
        !rt.dispatch_event_handled(Event::Window(WindowEvent::Focus))
            .unwrap()
    );
    assert!(log.borrow().is_empty());

    // Dispatching to a nonexistent WidgetId returns Error::WidgetError.
    let err = rt
        .dispatch_event(kb_enter(WidgetId::new(999_999)))
        .unwrap_err();
    assert!(matches!(err, Error::WidgetError(_)), "unexpected {err:?}");
}
