use super::*;

#[test]
fn explicit_unmount_clears_tree_cascades_hooks_and_releases_all_subscriptions() {
    let mut rt = Runtime::new();
    rt.unmount();
    assert!(rt.widget_tree().is_none());

    let root_sig = signal(1);
    let branch_sig = signal(2);
    let mid_sig = signal(3);
    let leaf_sig = signal(4);

    let events = Rc::new(RefCell::new(Vec::new()));
    let root_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let branch_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let mid_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let leaf_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(UnmountRoot {
        root_sig,
        branch_sig,
        mid_sig,
        leaf_sig,
        root_tracker: root_tracker.clone(),
        branch_tracker: branch_tracker.clone(),
        mid_tracker: mid_tracker.clone(),
        leaf_tracker: leaf_tracker.clone(),
    });
    let branch_id = rt.get_widget(root_id).unwrap().children()[0];
    let mid_id = rt.get_widget(branch_id).unwrap().children()[0];
    let leaf_id = rt.get_widget(mid_id).unwrap().children()[1];

    events.borrow_mut().clear();

    rt.unmount();

    assert!(rt.widget_tree().is_none());
    assert_eq!(rt.get_widget(root_id), None);
    assert_eq!(rt.get_widget(branch_id), None);
    assert_eq!(rt.get_widget(mid_id), None);
    assert_eq!(rt.get_widget(leaf_id), None);
    assert_eq!(
        *events.borrow(),
        vec![
            "unmount:leaf",
            "unmount:mid",
            "unmount:branch",
            "unmount:root",
        ]
    );

    rt.unmount();
    assert_eq!(events.borrow().len(), 4);

    root_sig.set(10);
    branch_sig.set(20);
    mid_sig.set(30);
    leaf_sig.set(40);
    rt.update();
    assert_eq!(root_tracker.builds(), 1);
    assert_eq!(branch_tracker.builds(), 1);
    assert_eq!(mid_tracker.builds(), 1);
    assert_eq!(leaf_tracker.builds(), 1);

    let new_root_id = rt.mount(ChildA {
        name: "fresh".into(),
        text: "reborn".into(),
        tracker: TrackedLifecycle::new(Rc::clone(&events)),
    });
    assert_ne!(new_root_id, root_id);
    assert_eq!(
        rt.get_widget(new_root_id).unwrap().kind(),
        &WidgetKind::Text("reborn".into())
    );
}

#[test]
fn change_notification_reports_leaf_rebuild_and_skips_when_no_changes() {
    let mut rt = Runtime::new();
    let count = signal(1);
    let events = Rc::new(RefCell::new(Vec::new()));
    let tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(ReactiveLeaf {
        name: "leaf",
        sig: count,
        tracker,
    });

    let notifications: Rc<RefCell<Vec<WidgetChanges>>> = Rc::new(RefCell::new(Vec::new()));
    let notifications_cb = Rc::clone(&notifications);
    let _sub = rt.subscribe_changes(move |changes| {
        notifications_cb.borrow_mut().push(changes.clone());
    });

    rt.update();
    assert!(notifications.borrow().is_empty());

    count.set(2);
    rt.update();
    assert_eq!(notifications.borrow().len(), 1);
    let first = &notifications.borrow()[0];
    assert!(!first.is_empty());
    assert!(first.added.is_empty());
    assert!(first.removed.is_empty());
    assert_eq!(first.rebuilt, HashSet::from([root_id]));

    rt.update();
    assert_eq!(notifications.borrow().len(), 1);
}

#[test]
fn change_notification_reports_added_removed_with_cascaded_descendants_and_rebuilt() {
    let mut rt = Runtime::new();
    let show_branch = signal(true);
    let survivor_sig = signal(1);
    let branch_sig = signal(10);
    let mid_sig = signal(20);
    let leaf_sig = signal(30);

    let events = Rc::new(RefCell::new(Vec::new()));
    let root_builds = Rc::new(Cell::new(0));
    let root_id = rt.mount(CascadeRoot {
        show_branch,
        survivor_sig,
        branch_sig,
        mid_sig,
        leaf_sig,
        root_builds,
        survivor_tracker: TrackedLifecycle::new(Rc::clone(&events)),
        branch_tracker: TrackedLifecycle::new(Rc::clone(&events)),
        mid_tracker: TrackedLifecycle::new(Rc::clone(&events)),
        leaf_tracker: TrackedLifecycle::new(Rc::clone(&events)),
    });

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let survivor_id = root_children[0];
    let branch_id = root_children[1];
    let mid_id = rt.get_widget(branch_id).unwrap().children()[0];
    let mid_children = rt.get_widget(mid_id).unwrap().children().to_vec();
    let mid_inline_text_id = mid_children[0];
    let leaf_id = mid_children[1];

    let notifications: Rc<RefCell<Vec<WidgetChanges>>> = Rc::new(RefCell::new(Vec::new()));
    let notifications_cb = Rc::clone(&notifications);
    let _sub = rt.subscribe_changes(move |changes| {
        notifications_cb.borrow_mut().push(changes.clone());
    });

    show_branch.set(false);
    rt.update();

    {
        let recorded = notifications.borrow();
        assert_eq!(recorded.len(), 1);
        let removal = &recorded[0];
        assert!(removal.added.is_empty());
        assert_eq!(
            removal.removed,
            HashSet::from([branch_id, mid_id, mid_inline_text_id, leaf_id])
        );
        assert_eq!(removal.rebuilt, HashSet::from([root_id, survivor_id]));
    }

    show_branch.set(true);
    rt.update();

    let new_branch_id = rt.get_widget(root_id).unwrap().children()[1];
    let new_mid_id = rt.get_widget(new_branch_id).unwrap().children()[0];
    let new_mid_children = rt.get_widget(new_mid_id).unwrap().children().to_vec();
    let new_mid_inline_text_id = new_mid_children[0];
    let new_leaf_id = new_mid_children[1];

    {
        let recorded = notifications.borrow();
        assert_eq!(recorded.len(), 2);
        let addition = &recorded[1];
        assert_eq!(
            addition.added,
            HashSet::from([
                new_branch_id,
                new_mid_id,
                new_mid_inline_text_id,
                new_leaf_id,
            ])
        );
        assert!(addition.removed.is_empty());
        assert_eq!(addition.rebuilt, HashSet::from([root_id, survivor_id]));
        assert!(addition.added.is_disjoint(&addition.rebuilt));
    }
}

#[test]
fn change_notification_reports_simultaneous_add_remove_and_rebuild_on_keyed_list() {
    let mut rt = Runtime::new();
    let items = signal(vec![("a", String::from("A")), ("b", String::from("B"))]);
    let events = Rc::new(RefCell::new(Vec::new()));
    let ta = TrackedLifecycle::new(Rc::clone(&events));
    let tb = TrackedLifecycle::new(Rc::clone(&events));
    let tc = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(KeyedListParent {
        items,
        trackers: vec![("a", ta), ("b", tb), ("c", tc)],
        wrap_in_inline_container: false,
    });

    let initial = rt.get_widget(root_id).unwrap().children().to_vec();
    let (id_a, id_b) = (initial[0], initial[1]);

    let notifications: Rc<RefCell<Vec<WidgetChanges>>> = Rc::new(RefCell::new(Vec::new()));
    let notifications_cb = Rc::clone(&notifications);
    let _sub = rt.subscribe_changes(move |changes| {
        notifications_cb.borrow_mut().push(changes.clone());
    });

    items.set(vec![("b", String::from("B2")), ("c", String::from("C1"))]);
    rt.update();

    let updated = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(updated.len(), 2);
    assert_eq!(updated[0], id_b);
    let id_c = updated[1];

    assert_eq!(notifications.borrow().len(), 1);
    let changes = &notifications.borrow()[0];
    assert_eq!(changes.added, HashSet::from([id_c]));
    assert_eq!(changes.removed, HashSet::from([id_a]));
    assert_eq!(changes.rebuilt, HashSet::from([root_id, id_b]));
}

#[test]
fn change_notification_for_keyed_reorder_has_only_rebuilt_and_no_added_or_removed() {
    let mut rt = Runtime::new();
    let items = signal(vec![
        ("a", String::from("A")),
        ("b", String::from("B")),
        ("c", String::from("C")),
    ]);
    let events = Rc::new(RefCell::new(Vec::new()));
    let ta = TrackedLifecycle::new(Rc::clone(&events));
    let tb = TrackedLifecycle::new(Rc::clone(&events));
    let tc = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(KeyedListParent {
        items,
        trackers: vec![("a", ta), ("b", tb), ("c", tc)],
        wrap_in_inline_container: true,
    });

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (header_id, list_container_id) = (root_children[0], root_children[1]);
    let list = rt
        .get_widget(list_container_id)
        .unwrap()
        .children()
        .to_vec();
    let (id_a, id_b, id_c) = (list[0], list[1], list[2]);

    let notifications: Rc<RefCell<Vec<WidgetChanges>>> = Rc::new(RefCell::new(Vec::new()));
    let notifications_cb = Rc::clone(&notifications);
    let _sub = rt.subscribe_changes(move |changes| {
        notifications_cb.borrow_mut().push(changes.clone());
    });

    items.set(vec![
        ("c", String::from("C")),
        ("a", String::from("A")),
        ("b", String::from("B")),
    ]);
    rt.update();

    assert_eq!(notifications.borrow().len(), 1);
    let changes = &notifications.borrow()[0];
    assert!(changes.added.is_empty());
    assert!(changes.removed.is_empty());
    assert!(!changes.rebuilt.contains(&header_id));
    assert_eq!(
        changes.rebuilt,
        HashSet::from([root_id, list_container_id, id_a, id_b, id_c])
    );
}

#[test]
fn change_subscription_unsubscribe_drop_and_cancel_during_notification() {
    let count = signal(0);
    let events = Rc::new(RefCell::new(Vec::new()));

    let explicit_hits = Rc::new(Cell::new(0));
    let drop_hits = Rc::new(Cell::new(0));
    let cancelled_during_notify_hits = Rc::new(Cell::new(0));
    let later_sub: Rc<RefCell<Option<ChangeSubscription>>> = Rc::new(RefCell::new(None));

    let dangling_sub = {
        let mut rt = Runtime::new();
        rt.mount(ReactiveLeaf {
            name: "leaf",
            sig: count,
            tracker: TrackedLifecycle::new(Rc::clone(&events)),
        });

        let explicit_cb = Rc::clone(&explicit_hits);
        let sub_explicit = rt.subscribe_changes(move |_| {
            explicit_cb.set(explicit_cb.get() + 1);
        });

        let drop_cb = Rc::clone(&drop_hits);
        let sub_drop = rt.subscribe_changes(move |_| {
            drop_cb.set(drop_cb.get() + 1);
        });

        let later_sub_for_canceller = Rc::clone(&later_sub);
        let _canceller = rt.subscribe_changes(move |_| {
            if let Some(sub) = later_sub_for_canceller.borrow_mut().take() {
                sub.unsubscribe();
            }
        });

        let cancelled_cb = Rc::clone(&cancelled_during_notify_hits);
        *later_sub.borrow_mut() = Some(rt.subscribe_changes(move |_| {
            cancelled_cb.set(cancelled_cb.get() + 1);
        }));

        count.set(1);
        rt.update();
        assert_eq!(explicit_hits.get(), 1);
        assert_eq!(drop_hits.get(), 1);
        assert_eq!(cancelled_during_notify_hits.get(), 0);

        sub_explicit.unsubscribe();
        count.set(2);
        rt.update();
        assert_eq!(explicit_hits.get(), 1);
        assert_eq!(drop_hits.get(), 2);

        drop(sub_drop);
        count.set(3);
        rt.update();
        assert_eq!(explicit_hits.get(), 1);
        assert_eq!(drop_hits.get(), 2);

        rt.subscribe_changes(|_| {})
    };

    dangling_sub.unsubscribe();
}

#[test]
fn keyed_placeholders_retain_widget_ids_when_reordered() {
    let mut rt = Runtime::new();
    let keys = signal(vec!["slot-a", "slot-b", "slot-c"]);

    let root_id = rt.mount(PlaceholderList { keys });
    let initial_ids = rt.get_widget(root_id).unwrap().children().to_vec();
    let (id_a, id_b, id_c) = (initial_ids[0], initial_ids[1], initial_ids[2]);

    let notifications = Rc::new(RefCell::new(Vec::new()));
    let notifications_cb = Rc::clone(&notifications);
    let _sub = rt.subscribe_changes(move |changes| {
        notifications_cb.borrow_mut().push(changes.clone());
    });

    keys.set(vec!["slot-c", "slot-a", "slot-b"]);
    rt.update();

    let after_ids = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(after_ids, vec![id_c, id_a, id_b]);

    let notes = notifications.borrow();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].added.is_empty());
    assert!(notes[0].removed.is_empty());
    assert!(notes[0].rebuilt.contains(&root_id));
}
