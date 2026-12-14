use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::types::{Error, WidgetId};
use ironside_engine::runtime::{
    Event, EventPropagation, FocusEvent, Key, KeyboardEvent, Modifiers, Runtime,
};
use ironside_reactivity::{Signal, signal};

#[derive(Clone)]
struct FocusableBox {
    label: &'static str,
    focusable: bool,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for FocusableBox {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(self.focusable);
        let label = self.label;
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            if let Event::Focus(FocusEvent { widget_id, focused }) = event {
                log.borrow_mut()
                    .push(format!("{label}:{widget_id:?}:focused={focused}"));
            }
            EventPropagation::Stop
        });
        WidgetNode::text(self.label)
    }
}

struct TwoBoxes {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for TwoBoxes {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(FocusableBox {
                label: "a",
                focusable: true,
                log: Rc::clone(&self.log),
            }),
            WidgetNode::component(FocusableBox {
                label: "b",
                focusable: true,
                log: Rc::clone(&self.log),
            }),
        ])
    }
}

#[test]
fn set_focus_dispatches_blur_then_focus_ignores_duplicate_and_rejects_invalid_id() {
    let mut rt = Runtime::new();
    let missing = WidgetId::new(9999);

    assert_eq!(rt.focused_widget(), None);
    assert!(matches!(
        rt.set_focus(Some(missing)),
        Err(Error::WidgetError(_))
    ));
    assert_eq!(rt.focused_widget(), None);

    let log = Rc::new(RefCell::new(Vec::new()));
    let root_id = rt.mount(TwoBoxes {
        log: Rc::clone(&log),
    });
    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (a_id, b_id) = (children[0], children[1]);

    assert!(rt.is_focusable(a_id));
    assert!(rt.is_focusable(b_id));
    assert!(!rt.is_focusable(root_id));

    // Focus A -> dispatches focused=true to A.
    rt.set_focus(Some(a_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(a_id));
    assert_eq!(*log.borrow(), vec![format!("a:{a_id:?}:focused=true")]);

    // Setting the same focus is a no-op (no duplicate FocusEvent).
    log.borrow_mut().clear();
    rt.set_focus(Some(a_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(a_id));
    assert!(log.borrow().is_empty());

    // Invalid WidgetId returns WidgetError and keeps current focus untouched.
    assert!(matches!(
        rt.set_focus(Some(missing)),
        Err(Error::WidgetError(_))
    ));
    assert_eq!(rt.focused_widget(), Some(a_id));
    assert!(log.borrow().is_empty());

    // Switch focus A -> B dispatches blur to A, then focus to B.
    rt.set_focus(Some(b_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(b_id));
    assert_eq!(
        *log.borrow(),
        vec![
            format!("a:{a_id:?}:focused=false"),
            format!("b:{b_id:?}:focused=true"),
        ]
    );

    // Clear focus -> dispatches blur to B; clearing again is a no-op.
    log.borrow_mut().clear();
    rt.set_focus(None).unwrap();
    assert_eq!(rt.focused_widget(), None);
    assert_eq!(*log.borrow(), vec![format!("b:{b_id:?}:focused=false")]);

    log.borrow_mut().clear();
    rt.set_focus(None).unwrap();
    assert!(log.borrow().is_empty());
}

struct ConditionalFocusTree {
    show_child: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for ConditionalFocusTree {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        if self.show_child.get() {
            WidgetNode::container(vec![WidgetNode::component(FocusableBox {
                label: "child",
                focusable: true,
                log: Rc::clone(&self.log),
            })])
        } else {
            WidgetNode::container(vec![])
        }
    }
}

struct ToggleFocusableSelf {
    focusable: Signal<bool>,
}

impl Component for ToggleFocusableSelf {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(self.focusable.get());
        WidgetNode::text("self")
    }
}

struct ToggleFocusableChildParent {
    child_focusable: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for ToggleFocusableChildParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::component(FocusableBox {
            label: "matched",
            focusable: self.child_focusable.get(),
            log: Rc::clone(&self.log),
        })])
    }
}

#[test]
fn unmounting_or_disabling_focusable_clears_focused_widget() {
    // 1. Explicit Runtime::unmount clears focus.
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    let root_id = rt.mount(TwoBoxes {
        log: Rc::clone(&log),
    });
    let first_id = rt.get_widget(root_id).unwrap().children()[0];
    rt.set_focus(Some(first_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(first_id));

    rt.unmount();
    assert_eq!(rt.focused_widget(), None);

    // 2. Detaching focused subtree via rebuild clears focus.
    let show_child = signal(true);
    let root_id = rt.mount(ConditionalFocusTree {
        show_child: show_child.clone(),
        log: Rc::clone(&log),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];
    rt.set_focus(Some(child_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(child_id));

    show_child.set(false);
    rt.update();
    assert_eq!(rt.focused_widget(), None);

    // 3. Self rebuild becoming non-focusable clears focus.
    let self_focusable = signal(true);
    let self_id = rt.mount(ToggleFocusableSelf {
        focusable: self_focusable.clone(),
    });
    rt.set_focus(Some(self_id)).unwrap();
    assert!(rt.is_focusable(self_id));
    assert_eq!(rt.focused_widget(), Some(self_id));

    self_focusable.set(false);
    rt.update();
    assert!(!rt.is_focusable(self_id));
    assert_eq!(rt.focused_widget(), None);

    // 4. Matched child rebuilt by parent becoming non-focusable clears focus.
    let child_focusable = signal(true);
    let parent_id = rt.mount(ToggleFocusableChildParent {
        child_focusable: child_focusable.clone(),
        log: Rc::clone(&log),
    });
    let matched_child_id = rt.get_widget(parent_id).unwrap().children()[0];
    rt.set_focus(Some(matched_child_id)).unwrap();
    assert!(rt.is_focusable(matched_child_id));
    assert_eq!(rt.focused_widget(), Some(matched_child_id));

    child_focusable.set(false);
    rt.update();
    assert_eq!(
        rt.get_widget(parent_id).unwrap().children(),
        &[matched_child_id]
    );
    assert!(!rt.is_focusable(matched_child_id));
    assert_eq!(rt.focused_widget(), None);
}

// ============================================================================
// Slice 2: focus_next / focus_prev、Tab/Shift+Tab 键盘路由与 nearest_focusable
// ============================================================================

struct KeyRecordingControl {
    label: &'static str,
    focusable: bool,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for KeyRecordingControl {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(self.focusable);
        assert_eq!(ctx.is_focusable(), self.focusable);
        let label = self.label;
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            match event {
                Event::Focus(FocusEvent { focused, .. }) => {
                    log.borrow_mut().push(format!("{label}:focus={focused}"));
                }
                Event::Keyboard(KeyboardEvent { key, .. }) => {
                    log.borrow_mut().push(format!("{label}:key={key:?}"));
                }
                _ => {}
            }
            EventPropagation::Stop
        });

        WidgetNode::container(vec![WidgetNode::text(self.label)])
    }
}

struct NestedFocusForm {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for NestedFocusForm {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // Pre-order focusables: [first, second, third]
        // Non-focusable wrapper & header nodes are skipped.
        WidgetNode::container(vec![
            WidgetNode::text("Header"),
            WidgetNode::component(KeyRecordingControl {
                label: "first",
                focusable: true,
                log: Rc::clone(&self.log),
            }),
            WidgetNode::container(vec![
                WidgetNode::component(KeyRecordingControl {
                    label: "non_focusable",
                    focusable: false,
                    log: Rc::clone(&self.log),
                }),
                WidgetNode::component(KeyRecordingControl {
                    label: "second",
                    focusable: true,
                    log: Rc::clone(&self.log),
                }),
            ]),
            WidgetNode::component(KeyRecordingControl {
                label: "third",
                focusable: true,
                log: Rc::clone(&self.log),
            }),
        ])
    }
}

struct FocusableGroupWithNestedChild {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for FocusableGroupWithNestedChild {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            if let Event::Focus(FocusEvent { focused, .. }) = event {
                log.borrow_mut().push(format!("group:focus={focused}"));
            }
            EventPropagation::Stop
        });
        WidgetNode::container(vec![
            WidgetNode::container(vec![WidgetNode::text("deep-inline")]),
            WidgetNode::component(KeyRecordingControl {
                label: "inner_focusable",
                focusable: true,
                log: Rc::clone(&self.log),
            }),
        ])
    }
}

struct NoFocusablePage;

impl Component for NoFocusablePage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text("static")])
    }
}

#[test]
fn focus_next_prev_and_tab_cycle_focusables_in_preorder_and_route_keyboard_events() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(NestedFocusForm {
        log: Rc::clone(&log),
    });
    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let header_id = root_children[0];
    let first_id = root_children[1];
    let group_id = root_children[2];
    let third_id = root_children[3];
    let group_children = rt.get_widget(group_id).unwrap().children().to_vec();
    let second_id = group_children[1];

    // No focus yet -> non-Tab keyboard event returns Ok(false) and fires nothing.
    assert_eq!(
        rt.dispatch_keyboard(Key::Character("a".into()), Modifiers::default()),
        Ok(false)
    );
    assert!(log.borrow().is_empty());

    // Tab cycles forward: None -> first -> second -> third -> first.
    assert_eq!(
        rt.dispatch_keyboard(Key::Tab, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(rt.focused_widget(), Some(first_id));

    // Character, Backspace, Enter route to currently focused widget.
    log.borrow_mut().clear();
    assert_eq!(
        rt.dispatch_keyboard(Key::Character("x".into()), Modifiers::default()),
        Ok(true)
    );
    assert_eq!(
        rt.dispatch_keyboard(Key::Backspace, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(
        rt.dispatch_keyboard(Key::Enter, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(
        *log.borrow(),
        vec![
            "first:key=Character(\"x\")",
            "first:key=Backspace",
            "first:key=Enter",
        ]
    );

    // Continue forward cycling via Tab and focus_next.
    assert_eq!(
        rt.dispatch_keyboard(Key::Tab, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(rt.focused_widget(), Some(second_id));

    assert_eq!(rt.focus_next(), Some(third_id));
    assert_eq!(rt.focused_widget(), Some(third_id));

    assert_eq!(rt.focus_next(), Some(first_id));
    assert_eq!(rt.focused_widget(), Some(first_id));

    // Shift+Tab and focus_prev cycle backward with wrap-around.
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    assert_eq!(rt.dispatch_keyboard(Key::Tab, shift), Ok(true));
    assert_eq!(rt.focused_widget(), Some(third_id));

    assert_eq!(rt.focus_prev(), Some(second_id));
    assert_eq!(rt.focused_widget(), Some(second_id));

    // Starting from unfocused, focus_prev selects the last focusable widget.
    rt.set_focus(None).unwrap();
    assert_eq!(rt.focus_prev(), Some(third_id));

    // Non-focusable header has no focusable ancestor.
    assert_eq!(rt.nearest_focusable(header_id), None);

    // Tree with no focusable widgets clears any programmatic focus and returns None.
    let static_root = rt.mount(NoFocusablePage);
    rt.set_focus(Some(static_root)).unwrap();
    assert_eq!(rt.focus_next(), None);
    assert_eq!(rt.focused_widget(), None);
    assert_eq!(rt.focus_prev(), None);
    assert_eq!(rt.focused_widget(), None);
}

#[test]
fn nearest_focusable_walks_up_from_inline_descendants_and_respects_innermost_focusable() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    let group_id = rt.mount(FocusableGroupWithNestedChild {
        log: Rc::clone(&log),
    });
    let group_children = rt.get_widget(group_id).unwrap().children().to_vec();
    let inline_container_id = group_children[0];
    let deep_inline_text_id = rt.get_widget(inline_container_id).unwrap().children()[0];
    let inner_focusable_id = group_children[1];
    let inner_inline_text_id = rt.get_widget(inner_focusable_id).unwrap().children()[0];

    // Self when already focusable.
    assert_eq!(rt.nearest_focusable(group_id), Some(group_id));
    assert_eq!(
        rt.nearest_focusable(inner_focusable_id),
        Some(inner_focusable_id)
    );

    // Walks up through nested inline nodes to nearest focusable ancestor.
    assert_eq!(rt.nearest_focusable(inline_container_id), Some(group_id));
    assert_eq!(rt.nearest_focusable(deep_inline_text_id), Some(group_id));
    assert_eq!(
        rt.nearest_focusable(inner_inline_text_id),
        Some(inner_focusable_id)
    );

    // Missing ID returns None.
    assert_eq!(rt.nearest_focusable(WidgetId::new(9999)), None);

    // Pre-order traversal visits focusable parent before focusable child.
    assert_eq!(rt.focus_next(), Some(group_id));
    assert_eq!(rt.focus_next(), Some(inner_focusable_id));
    assert_eq!(rt.focus_next(), Some(group_id));
}
