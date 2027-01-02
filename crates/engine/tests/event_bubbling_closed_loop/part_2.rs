use super::*;

#[test]
fn interaction_writes_signal_and_updates_widget_tree_and_change_subscribers_on_update() {
    let mut rt = Runtime::new();
    let count = signal(0);
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(ClickCounter {
        count,
        builds: Rc::clone(&builds),
    });

    let changes_log: Rc<RefCell<Vec<WidgetChanges>>> = Rc::new(RefCell::new(Vec::new()));
    let changes_log_cb = Rc::clone(&changes_log);
    let _sub = rt.subscribe_changes(move |changes| {
        changes_log_cb.borrow_mut().push(changes.clone());
    });

    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 0".into())
    );

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(count.get(), 1);
    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 0".into())
    );
    assert!(changes_log.borrow().is_empty());

    rt.update();
    assert_eq!(builds.get(), 2);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 1".into())
    );
    assert_eq!(changes_log.borrow().len(), 1);
    assert_eq!(changes_log.borrow()[0].rebuilt, HashSet::from([root_id]));
    assert!(changes_log.borrow()[0].added.is_empty());
    assert!(changes_log.borrow()[0].removed.is_empty());

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    rt.update();
    assert_eq!(builds.get(), 3);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 2".into())
    );
    assert_eq!(changes_log.borrow().len(), 2);
    assert_eq!(changes_log.borrow()[1].rebuilt, HashSet::from([root_id]));

    rt.dispatch_event(pointer_click(root_id)).unwrap();
    rt.dispatch_event(pointer_click(root_id)).unwrap();
    assert_eq!(builds.get(), 3);
    rt.update();
    assert_eq!(builds.get(), 4);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("Count: 4".into())
    );
}

#[test]
fn child_notifies_parent_via_callback_prop_to_update_parent_ui() {
    let mut rt = Runtime::new();
    let total = signal(0);

    let root_id = rt.mount(CallbackParent { total });
    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (label_id, button_id) = (children[0], children[1]);

    assert_eq!(
        rt.get_widget(label_id).unwrap().kind(),
        &WidgetKind::Text("Total: 0".into())
    );

    rt.dispatch_event(pointer_click(button_id)).unwrap();
    assert_eq!(total.get(), 1);
    rt.update();
    assert_eq!(
        rt.get_widget(label_id).unwrap().kind(),
        &WidgetKind::Text("Total: 1".into())
    );

    rt.dispatch_event(pointer_click(button_id)).unwrap();
    rt.update();
    assert_eq!(
        rt.get_widget(label_id).unwrap().kind(),
        &WidgetKind::Text("Total: 2".into())
    );
}

#[test]
fn child_notifies_parent_via_write_signal_prop_to_update_parent_ui() {
    let mut rt = Runtime::new();
    let (read_status, write_status) = split_signal(signal(String::from("idle")));

    let root_id = rt.mount(WriteSignalParent {
        read_status,
        write_status,
    });
    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (status_id, child_id) = (children[0], children[1]);

    assert_eq!(
        rt.get_widget(status_id).unwrap().kind(),
        &WidgetKind::Text("Status: idle".into())
    );

    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: child_id,
        key: Key::Character("x".into()),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(
        rt.get_widget(status_id).unwrap().kind(),
        &WidgetKind::Text("Status: typed:x".into())
    );

    rt.dispatch_event(key_enter(child_id)).unwrap();
    rt.update();
    assert_eq!(
        rt.get_widget(status_id).unwrap().kind(),
        &WidgetKind::Text("Status: submitted".into())
    );
}
