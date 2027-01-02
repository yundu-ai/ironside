use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, FocusEvent, Key, Modifiers, WidgetNode,
};
use ironside_core::geometry::{Point, Size};
use ironside_core::style::{FlexLayout, LayoutMode, Style};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::Signal;

use crate::SimpleFocusable;

struct FocusParent {
    show_a: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for FocusParent {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            match event {
                Event::Focus(FocusEvent { focused, .. }) => {
                    log.borrow_mut().push(format!("parent:focus({focused})"));
                }
                Event::FocusIn(_) => {
                    log.borrow_mut().push("parent:focusin".into());
                }
                Event::FocusOut(_) => {
                    log.borrow_mut().push("parent:focusout".into());
                }
                _ => {}
            }
            EventPropagation::Continue
        });
        let mut children = Vec::new();
        if self.show_a.get() {
            children.push(WidgetNode::keyed_component(
                "a",
                SimpleFocusable {
                    label: "a",
                    tab_index: None,
                    inert: false,
                    log: Rc::clone(&self.log),
                },
            ));
        }
        children.push(WidgetNode::keyed_component(
            "b",
            SimpleFocusable {
                label: "b",
                tab_index: None,
                inert: false,
                log: Rc::clone(&self.log),
            },
        ));
        WidgetNode::container(children)
    }
}

#[test]
fn non_bubbling_focus_bubbling_focusin_focusout_and_unmount_blur() {
    let mut rt = Runtime::new();
    let show_a = Signal::new(true);
    let log = Rc::new(RefCell::new(Vec::new()));
    let root = rt.mount(FocusParent {
        show_a,
        log: Rc::clone(&log),
    });
    let kids = rt.get_widget(root).unwrap().children().to_vec();
    let (a_id, b_id) = (kids[0], kids[1]);

    rt.set_focus(Some(a_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec!["a:focus(true)", "a:focusin", "parent:focusin"]
    );

    // Switching focus from a -> b: a gets non-bubbling focus(false) + bubbling focusout, then b gets focus(true) + bubbling focusin.
    log.borrow_mut().clear();
    rt.set_focus(Some(b_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            "a:focus(false)",
            "a:focusout",
            "parent:focusout",
            "b:focus(true)",
            "b:focusin",
            "parent:focusin",
        ]
    );

    // ArrowLeft / ArrowRight no longer globally move focus.
    log.borrow_mut().clear();
    assert_eq!(
        rt.dispatch_keyboard(Key::ArrowLeft, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(
        rt.dispatch_keyboard(Key::ArrowRight, Modifiers::default()),
        Ok(true)
    );
    assert_eq!(rt.focused_widget(), Some(b_id));
    assert_eq!(*log.borrow(), vec!["b:key(ArrowLeft)", "b:key(ArrowRight)"]);

    // Unmounting focused child dispatches blur (Focus(false) + FocusOut) before clearing focus.
    rt.set_focus(Some(a_id)).unwrap();
    log.borrow_mut().clear();
    show_a.set(false);
    rt.update();
    assert_eq!(rt.focused_widget(), None);
    assert_eq!(
        *log.borrow(),
        vec!["a:focus(false)", "a:focusout", "parent:focusout"]
    );
}

struct InertWrapper {
    inert: bool,
    child_label: &'static str,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for InertWrapper {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_inert(self.inert);
        WidgetNode::container(vec![WidgetNode::component(SimpleFocusable {
            label: self.child_label,
            tab_index: None,
            inert: false,
            log: Rc::clone(&self.log),
        })])
        .with_style(Style {
            width: Some(60.0),
            height: Some(30.0),
            ..Style::default()
        })
    }
}

struct TabOrderAndInertApp {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for TabOrderAndInertApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(SimpleFocusable {
                label: "zero_first",
                tab_index: Some(0),
                inert: false,
                log: Rc::clone(&self.log),
            }),
            WidgetNode::component(SimpleFocusable {
                label: "neg",
                tab_index: Some(-1),
                inert: false,
                log: Rc::clone(&self.log),
            }),
            WidgetNode::component(SimpleFocusable {
                label: "pos_2",
                tab_index: Some(2),
                inert: false,
                log: Rc::clone(&self.log),
            }),
            WidgetNode::component(InertWrapper {
                inert: true,
                child_label: "inside_inert",
                log: Rc::clone(&self.log),
            }),
            WidgetNode::component(SimpleFocusable {
                label: "pos_1",
                tab_index: Some(1),
                inert: false,
                log: Rc::clone(&self.log),
            }),
            WidgetNode::component(SimpleFocusable {
                label: "default_second",
                tab_index: None,
                inert: false,
                log: Rc::clone(&self.log),
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(200.0),
            height: Some(240.0),
            ..Style::default()
        })
    }
}

#[test]
fn tabindex_ordering_and_inert_subtree_focus_and_hit_test() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    let root = rt.mount(TabOrderAndInertApp {
        log: Rc::clone(&log),
    });
    let kids = rt.get_widget(root).unwrap().children().to_vec();
    let (zero_first, neg, pos_2, inert_wrap, pos_1, default_second) =
        (kids[0], kids[1], kids[2], kids[3], kids[4], kids[5]);
    let inside_inert = rt.get_widget(inert_wrap).unwrap().children()[0];

    // Tab order: pos_1 (1) -> pos_2 (2) -> zero_first (0) -> default_second (None) -> wraps to pos_1.
    // `neg` (-1) and `inside_inert` are excluded from sequential Tab order.
    assert_eq!(rt.focus_next(), Some(pos_1));
    assert_eq!(rt.focus_next(), Some(pos_2));
    assert_eq!(rt.focus_next(), Some(zero_first));
    assert_eq!(rt.focus_next(), Some(default_second));
    assert_eq!(rt.focus_next(), Some(pos_1));

    // Negative tabindex (-1) is programmatically focusable.
    assert!(rt.is_focusable(neg));
    rt.set_focus(Some(neg)).unwrap();
    assert_eq!(rt.focused_widget(), Some(neg));

    // Inert subtree rejects programmatic set_focus and reports is_inert == true.
    assert!(rt.is_inert(inside_inert));
    assert!(!rt.is_focusable(inside_inert));
    rt.set_focus(Some(inside_inert)).unwrap();
    assert_eq!(rt.focused_widget(), Some(neg));

    // Hit testing skips inert subtrees (inert_wrap sits at y = 90..120).
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(
        Constraints::tight(Size::new(200.0, 240.0)),
        &MonospaceTextMeasurer::default(),
    );
    let hit = rt.hit_test_with_overlays(&layout, Point::new(10.0, 105.0));
    assert_ne!(hit, Some(inert_wrap));
    assert_ne!(hit, Some(inside_inert));
}
