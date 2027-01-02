use super::*;

#[test]
fn dispatches_pointer_keyboard_and_focus_events_to_target_widget() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(EventLogger {
        label: "target",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
    });

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    rt.dispatch_event(key_enter(root_id)).unwrap();
    rt.dispatch_event(focus_gained(root_id)).unwrap();

    assert_eq!(
        *log.borrow(),
        vec!["target:pointer", "target:keyboard", "target:focus"]
    );
}

#[test]
fn dispatching_to_nonexistent_or_empty_runtime_widget_returns_widget_error() {
    let mut rt = Runtime::new();
    let missing_id = WidgetId::new(9999);

    assert!(matches!(
        rt.dispatch_event(pointer_click(missing_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(matches!(
        rt.dispatch_event(key_enter(missing_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(matches!(
        rt.dispatch_event(focus_gained(missing_id)),
        Err(Error::WidgetError(_))
    ));

    let log = Rc::new(RefCell::new(Vec::new()));
    let root_id = rt.mount(EventLogger {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
    });
    assert_ne!(root_id, missing_id);
    assert!(matches!(
        rt.dispatch_event(pointer_click(missing_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(log.borrow().is_empty());

    rt.unmount();
    assert!(matches!(
        rt.dispatch_event(pointer_click(root_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(log.borrow().is_empty());
}

#[test]
fn window_event_does_not_participate_in_widget_bubbling_and_returns_ok() {
    let mut rt = Runtime::new();

    assert_eq!(rt.dispatch_event(Event::Window(WindowEvent::Close)), Ok(()));

    let log = Rc::new(RefCell::new(Vec::new()));
    let _root_id = rt.mount(EventLogger {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
    });

    assert_eq!(
        rt.dispatch_event(Event::Window(WindowEvent::Resize(800, 600))),
        Ok(())
    );
    assert_eq!(rt.dispatch_event(Event::Window(WindowEvent::Focus)), Ok(()));
    assert_eq!(rt.dispatch_event(Event::Window(WindowEvent::Blur)), Ok(()));
    assert_eq!(rt.dispatch_event(Event::Window(WindowEvent::Close)), Ok(()));
    assert!(log.borrow().is_empty());
}

#[test]
fn event_bubbles_from_deep_target_and_inline_node_up_to_root() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(BubbleBranch {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
        inline_leaf: None,
        child: Some(Box::new(BubbleBranch {
            label: "grandparent",
            log: Rc::clone(&log),
            propagation: EventPropagation::Continue,
            inline_leaf: None,
            child: Some(Box::new(BubbleBranch {
                label: "parent",
                log: Rc::clone(&log),
                propagation: EventPropagation::Continue,
                inline_leaf: None,
                child: Some(Box::new(BubbleBranch {
                    label: "leaf",
                    log: Rc::clone(&log),
                    propagation: EventPropagation::Continue,
                    inline_leaf: Some("inline-text"),
                    child: None,
                })),
            })),
        })),
    });

    let grandparent_id = rt.get_widget(root_id).unwrap().children()[0];
    let parent_id = rt.get_widget(grandparent_id).unwrap().children()[0];
    let leaf_id = rt.get_widget(parent_id).unwrap().children()[0];
    let inline_text_id = rt.get_widget(leaf_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(leaf_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            format!("leaf:Some({leaf_id:?})"),
            format!("parent:Some({leaf_id:?})"),
            format!("grandparent:Some({leaf_id:?})"),
            format!("root:Some({leaf_id:?})"),
        ]
    );

    log.borrow_mut().clear();
    rt.dispatch_event(key_enter(inline_text_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            format!("leaf:Some({inline_text_id:?})"),
            format!("parent:Some({inline_text_id:?})"),
            format!("grandparent:Some({inline_text_id:?})"),
            format!("root:Some({inline_text_id:?})"),
        ]
    );

    // Event::Focus does not bubble per WHATWG DOM; Event::FocusIn does bubble.
    log.borrow_mut().clear();
    rt.dispatch_event(focus_gained(parent_id)).unwrap();
    assert_eq!(*log.borrow(), vec![format!("parent:Some({parent_id:?})")]);

    log.borrow_mut().clear();
    rt.dispatch_event(Event::FocusIn(FocusEvent {
        widget_id: parent_id,
        focused: true,
    }))
    .unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            format!("parent:Some({parent_id:?})"),
            format!("grandparent:Some({parent_id:?})"),
            format!("root:Some({parent_id:?})"),
        ]
    );
}

#[test]
fn stop_propagation_at_target_or_middle_ancestor_prevents_higher_ancestors() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(BubbleBranch {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
        inline_leaf: None,
        child: Some(Box::new(BubbleBranch {
            label: "middle",
            log: Rc::clone(&log),
            propagation: EventPropagation::Continue,
            inline_leaf: None,
            child: Some(Box::new(BubbleBranch {
                label: "target",
                log: Rc::clone(&log),
                propagation: EventPropagation::Stop,
                inline_leaf: None,
                child: None,
            })),
        })),
    });
    let middle_id = rt.get_widget(root_id).unwrap().children()[0];
    let target_id = rt.get_widget(middle_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(target_id)).unwrap();
    assert_eq!(*log.borrow(), vec![format!("target:Some({target_id:?})")]);

    log.borrow_mut().clear();
    let root_id = rt.mount(BubbleBranch {
        label: "root",
        log: Rc::clone(&log),
        propagation: EventPropagation::Continue,
        inline_leaf: None,
        child: Some(Box::new(BubbleBranch {
            label: "middle",
            log: Rc::clone(&log),
            propagation: EventPropagation::Stop,
            inline_leaf: None,
            child: Some(Box::new(BubbleBranch {
                label: "target",
                log: Rc::clone(&log),
                propagation: EventPropagation::Continue,
                inline_leaf: None,
                child: None,
            })),
        })),
    });
    let middle_id = rt.get_widget(root_id).unwrap().children()[0];
    let target_id = rt.get_widget(middle_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(target_id)).unwrap();
    assert_eq!(
        *log.borrow(),
        vec![
            format!("target:Some({target_id:?})"),
            format!("middle:Some({target_id:?})"),
        ]
    );
}

#[test]
fn multiple_handlers_on_same_widget_all_run_before_stopping_ancestors() {
    let mut rt = Runtime::new();
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(MultiHandlerParent {
        log: Rc::clone(&log),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["child:h1", "child:h2"]);
}

#[test]
fn rebuild_replaces_old_event_handlers_and_clears_when_none_registered() {
    let mut rt = Runtime::new();
    let mode = signal(Some("v1"));
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(DynamicHandlerComponent {
        mode,
        log: Rc::clone(&log),
    });

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["v1"]);

    log.borrow_mut().clear();
    mode.set(Some("v2"));
    rt.update();

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["v2"]);

    log.borrow_mut().clear();
    mode.set(None);
    rt.update();

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert!(log.borrow().is_empty());
}

#[test]
fn parent_rebuild_replaces_event_handlers_on_matched_child_preserving_widget_id() {
    let mut rt = Runtime::new();
    let child_tag = signal(Some("child-v1"));
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(ParentReplacingChildHandler {
        child_tag,
        log: Rc::clone(&log),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["child-v1"]);

    log.borrow_mut().clear();
    child_tag.set(Some("child-v2"));
    rt.update();
    assert_eq!(rt.get_widget(root_id).unwrap().children(), &[child_id]);

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["child-v2"]);

    log.borrow_mut().clear();
    child_tag.set(None);
    rt.update();
    assert_eq!(rt.get_widget(root_id).unwrap().children(), &[child_id]);

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert!(log.borrow().is_empty());
}

#[cfg(panic = "unwind")]
#[test]
fn panic_during_rebuild_preserves_previous_event_handlers() {
    let mut rt = Runtime::new();
    let should_panic = signal(false);
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(PanicSafeHandlerComponent {
        should_panic,
        log: Rc::clone(&log),
    });

    should_panic.set(true);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.update();
    }));
    assert!(res.is_err());

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["survived"]);
}

#[test]
fn dispatching_to_unmounted_child_returns_widget_error_without_invoking_handlers() {
    let mut rt = Runtime::new();
    let show_child = signal(true);
    let log = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(ConditionalChildParent {
        show_child,
        log: Rc::clone(&log),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];

    rt.dispatch_event(pointer_click(child_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["child:pointer", "parent"]);

    log.borrow_mut().clear();
    show_child.set(false);
    rt.update();

    assert!(matches!(
        rt.dispatch_event(pointer_click(child_id)),
        Err(Error::WidgetError(_))
    ));
    assert!(log.borrow().is_empty());

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(*log.borrow(), vec!["parent"]);
}
