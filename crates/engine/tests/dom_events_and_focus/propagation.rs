use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, KeyboardEvent, Modifiers, PointerButton,
    PointerEvent, WidgetNode,
};
use ironside_core::types::WidgetId;
use ironside_engine::runtime::Runtime;

use crate::SimpleFocusable;

fn click(widget_id: WidgetId) -> Event {
    Event::Pointer(PointerEvent::down(
        widget_id,
        (5.0, 5.0),
        PointerButton::Left,
    ))
}

#[derive(Clone)]
struct PhaseNode {
    label: &'static str,
    log: Rc<RefCell<Vec<String>>>,
    capture_prop: EventPropagation,
    bubble_prop: EventPropagation,
    second_bubble: bool,
    child: Option<Box<PhaseNode>>,
}

impl Component for PhaseNode {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let label = self.label;
        let log_cap = Rc::clone(&self.log);
        let cap_prop = self.capture_prop;
        ctx.on_event_capture(move |_| {
            log_cap.borrow_mut().push(format!("{label}:capture"));
            cap_prop
        });

        let log_bub = Rc::clone(&self.log);
        let bub_prop = self.bubble_prop;
        ctx.on_event(move |_| {
            log_bub.borrow_mut().push(format!("{label}:bubble1"));
            bub_prop
        });

        if self.second_bubble {
            let log_bub2 = Rc::clone(&self.log);
            ctx.on_event(move |_| {
                log_bub2.borrow_mut().push(format!("{label}:bubble2"));
                EventPropagation::Continue
            });
        }

        if let Some(child) = &self.child {
            WidgetNode::component((**child).clone())
        } else {
            WidgetNode::text(self.label)
        }
    }
}

#[test]
fn three_phase_capture_target_bubble_order() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    let root = rt.mount(PhaseNode {
        label: "root",
        log: Rc::clone(&log),
        capture_prop: EventPropagation::Continue,
        bubble_prop: EventPropagation::Continue,
        second_bubble: false,
        child: Some(Box::new(PhaseNode {
            label: "mid",
            log: Rc::clone(&log),
            capture_prop: EventPropagation::Continue,
            bubble_prop: EventPropagation::Continue,
            second_bubble: false,
            child: Some(Box::new(PhaseNode {
                label: "leaf",
                log: Rc::clone(&log),
                capture_prop: EventPropagation::Continue,
                bubble_prop: EventPropagation::Continue,
                second_bubble: false,
                child: None,
            })),
        })),
    });
    let mid = rt.get_widget(root).unwrap().children()[0];
    let leaf = rt.get_widget(mid).unwrap().children()[0];

    rt.dispatch_event(click(leaf)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            "root:capture",
            "mid:capture",
            "leaf:capture",
            "leaf:bubble1",
            "mid:bubble1",
            "root:bubble1",
        ]
    );
}

#[test]
fn stop_propagation_vs_stop_immediate_propagation() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    let root = rt.mount(PhaseNode {
        label: "root",
        log: Rc::clone(&log),
        capture_prop: EventPropagation::Continue,
        bubble_prop: EventPropagation::Continue,
        second_bubble: false,
        child: Some(Box::new(PhaseNode {
            label: "leaf",
            log: Rc::clone(&log),
            capture_prop: EventPropagation::Continue,
            bubble_prop: EventPropagation::Stop,
            second_bubble: true,
            child: None,
        })),
    });
    let leaf = rt.get_widget(root).unwrap().children()[0];

    rt.dispatch_event(click(leaf)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            "root:capture",
            "leaf:capture",
            "leaf:bubble1",
            "leaf:bubble2"
        ]
    );

    // StopImmediate skips remaining handlers on the same node and stops propagation.
    log.borrow_mut().clear();
    let root2 = rt.mount(PhaseNode {
        label: "root",
        log: Rc::clone(&log),
        capture_prop: EventPropagation::Continue,
        bubble_prop: EventPropagation::Continue,
        second_bubble: false,
        child: Some(Box::new(PhaseNode {
            label: "leaf",
            log: Rc::clone(&log),
            capture_prop: EventPropagation::Continue,
            bubble_prop: EventPropagation::StopImmediate,
            second_bubble: true,
            child: None,
        })),
    });
    let leaf2 = rt.get_widget(root2).unwrap().children()[0];

    rt.dispatch_event(click(leaf2)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec!["root:capture", "leaf:capture", "leaf:bubble1"]
    );

    // StopImmediate on target's capture handler also skips target's bubble handlers.
    log.borrow_mut().clear();
    let root3 = rt.mount(PhaseNode {
        label: "root",
        log: Rc::clone(&log),
        capture_prop: EventPropagation::Continue,
        bubble_prop: EventPropagation::Continue,
        second_bubble: false,
        child: Some(Box::new(PhaseNode {
            label: "leaf",
            log: Rc::clone(&log),
            capture_prop: EventPropagation::StopImmediate,
            bubble_prop: EventPropagation::Continue,
            second_bubble: true,
            child: None,
        })),
    });
    let leaf3 = rt.get_widget(root3).unwrap().children()[0];

    rt.dispatch_event(click(leaf3)).unwrap();
    assert_eq!(*log.borrow(), vec!["root:capture", "leaf:capture"]);
}

struct PreventDefaultTabChild {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for PreventDefaultTabChild {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            if matches!(event, Event::Keyboard(KeyboardEvent { key: Key::Tab, .. })) {
                log.borrow_mut().push("child:tab:prevent_default".into());
                return EventPropagation::PreventDefault;
            }
            EventPropagation::Continue
        });
        WidgetNode::text("child")
    }
}

struct PreventDefaultTabParent {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for PreventDefaultTabParent {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            if matches!(event, Event::Keyboard(KeyboardEvent { key: Key::Tab, .. })) {
                log.borrow_mut().push("parent:tab:bubbled".into());
            }
            EventPropagation::Continue
        });
        WidgetNode::container(vec![
            WidgetNode::component(PreventDefaultTabChild {
                log: Rc::clone(&self.log),
            }),
            WidgetNode::component(SimpleFocusable {
                label: "other",
                tab_index: None,
                inert: false,
                log: Rc::clone(&self.log),
            }),
        ])
    }
}

#[test]
fn prevent_default_blocks_tab_focus_cycling_without_stopping_propagation() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    let root = rt.mount(PreventDefaultTabParent {
        log: Rc::clone(&log),
    });
    let kids = rt.get_widget(root).unwrap().children().to_vec();
    let child_id = kids[0];

    rt.set_focus(Some(child_id)).unwrap();
    log.borrow_mut().clear();

    assert_eq!(
        rt.dispatch_keyboard(Key::Tab, Modifiers::default()),
        Ok(true)
    );
    // Focus did NOT advance to "other" because default was prevented...
    assert_eq!(rt.focused_widget(), Some(child_id));
    // ...yet the Tab event still bubbled up to the parent!
    assert_eq!(
        *log.borrow(),
        vec!["child:tab:prevent_default", "parent:tab:bubbled"]
    );
}
