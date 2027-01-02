use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, OverlaySpec, WidgetNode};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::Signal;

use crate::SimpleFocusable;

struct NestedModalApp {
    outer_open: Signal<bool>,
    inner_open: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for NestedModalApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = vec![WidgetNode::keyed_component(
            "bg",
            SimpleFocusable {
                label: "bg",
                tab_index: None,
                inert: false,
                log: Rc::clone(&self.log),
            },
        )];
        if self.outer_open.get() {
            let mut outer_children = vec![
                WidgetNode::keyed_component(
                    "outer_a",
                    SimpleFocusable {
                        label: "outer_a",
                        tab_index: None,
                        inert: false,
                        log: Rc::clone(&self.log),
                    },
                ),
                WidgetNode::keyed_component(
                    "outer_b",
                    SimpleFocusable {
                        label: "outer_b",
                        tab_index: None,
                        inert: false,
                        log: Rc::clone(&self.log),
                    },
                ),
            ];
            if self.inner_open.get() {
                outer_children.push(WidgetNode::overlay(
                    OverlaySpec::modal(),
                    WidgetNode::container(vec![WidgetNode::keyed_component(
                        "inner_btn",
                        SimpleFocusable {
                            label: "inner_btn",
                            tab_index: None,
                            inert: false,
                            log: Rc::clone(&self.log),
                        },
                    )]),
                ));
            }
            children.push(WidgetNode::overlay(
                OverlaySpec::modal(),
                WidgetNode::container(outer_children),
            ));
        }
        WidgetNode::container(children)
    }
}

#[test]
fn modal_blocks_focus_escape_and_nested_modal_close_restores_outer_saved_focus() {
    let mut rt = Runtime::new();
    let outer_open = Signal::new(false);
    let inner_open = Signal::new(false);
    let log = Rc::new(RefCell::new(Vec::new()));

    let root = rt.mount(NestedModalApp {
        outer_open,
        inner_open,
        log: Rc::clone(&log),
    });
    let bg_id = rt.get_widget(root).unwrap().children()[0];
    rt.set_focus(Some(bg_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(bg_id));

    // Open outer modal: focus moves to outer_a, and attempting to set_focus(bg_id) is blocked.
    outer_open.set(true);
    rt.update();
    let outer_a = rt.focused_widget().expect("outer_a focused");
    assert_ne!(outer_a, bg_id);
    rt.set_focus(Some(bg_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(outer_a));

    // Move focus inside outer modal to outer_b.
    let outer_b = rt.focus_next().expect("outer_b focused");
    assert_ne!(outer_b, outer_a);
    assert_eq!(rt.focused_widget(), Some(outer_b));

    // Open nested inner modal: focus moves to inner_btn; escaping to outer_b or bg_id is blocked.
    inner_open.set(true);
    rt.update();
    let inner_btn = rt.focused_widget().expect("inner_btn focused");
    assert_ne!(inner_btn, outer_b);
    rt.set_focus(Some(outer_b)).unwrap();
    assert_eq!(rt.focused_widget(), Some(inner_btn));
    rt.set_focus(Some(bg_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(inner_btn));

    // Close inner modal while outer modal remains active: focus restores to outer_b!
    inner_open.set(false);
    rt.update();
    assert_eq!(rt.focused_widget(), Some(outer_b));

    // Close outer modal: focus restores to bg_id!
    outer_open.set(false);
    rt.update();
    assert_eq!(rt.focused_widget(), Some(bg_id));
}

#[test]
fn simultaneous_nested_modal_close_restores_outermost_saved_focus() {
    let mut rt = Runtime::new();
    let outer_open = Signal::new(false);
    let inner_open = Signal::new(false);
    let log = Rc::new(RefCell::new(Vec::new()));

    let root = rt.mount(NestedModalApp {
        outer_open,
        inner_open,
        log: Rc::clone(&log),
    });
    let bg_id = rt.get_widget(root).unwrap().children()[0];
    rt.set_focus(Some(bg_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(bg_id));

    // Open outer modal then inner modal.
    outer_open.set(true);
    rt.update();
    let outer_a = rt.focused_widget().expect("outer_a focused");
    assert_ne!(outer_a, bg_id);

    inner_open.set(true);
    rt.update();
    let inner_btn = rt.focused_widget().expect("inner_btn focused");
    assert_ne!(inner_btn, outer_a);

    // Close BOTH outer and inner modals in the same rebuild: focus must restore to bg_id
    // (the outermost closed modal's saved_focus), not the unmounted outer_a inside outer modal.
    outer_open.set(false);
    rt.update();
    assert_eq!(
        rt.focused_widget(),
        Some(bg_id),
        "simultaneous close of nested modals must restore outermost modal's still-live saved_focus"
    );
}
