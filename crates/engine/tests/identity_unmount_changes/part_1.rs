use super::*;

#[test]
fn unkeyed_child_preserves_widget_id_and_skips_remount_when_parent_rebuilds_same_type() {
    let mut rt = Runtime::new();
    let version = signal(1);
    let events = Rc::new(RefCell::new(Vec::new()));
    let a_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let b_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(UnkeyedParent {
        version,
        a_tracker: a_tracker.clone(),
        b_tracker: b_tracker.clone(),
    });

    let initial_children = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(initial_children.len(), 3);
    let (id_a, id_b, id_inline) = (
        initial_children[0],
        initial_children[1],
        initial_children[2],
    );

    assert_eq!(a_tracker.mounts(), 1);
    assert_eq!(a_tracker.unmounts(), 0);
    assert_eq!(b_tracker.mounts(), 1);
    assert_eq!(b_tracker.unmounts(), 0);

    version.set(2);
    rt.update();

    let updated_children = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(updated_children, vec![id_a, id_b, id_inline]);

    assert_eq!(a_tracker.builds(), 2);
    assert_eq!(a_tracker.mounts(), 1);
    assert_eq!(a_tracker.unmounts(), 0);
    assert_eq!(a_tracker.seen_ids(), vec![id_a, id_a]);
    assert_eq!(
        rt.get_widget(id_a).unwrap().kind(),
        &WidgetKind::Text("a:v2".into())
    );

    assert_eq!(b_tracker.builds(), 2);
    assert_eq!(b_tracker.mounts(), 1);
    assert_eq!(b_tracker.unmounts(), 0);
    assert_eq!(b_tracker.seen_ids(), vec![id_b, id_b]);
    assert_eq!(
        rt.get_widget(id_b).unwrap().kind(),
        &WidgetKind::Text("b:static".into())
    );

    assert_eq!(
        rt.get_widget(id_inline).unwrap().kind(),
        &WidgetKind::Text("inline:v2".into())
    );
}

#[test]
fn matched_child_updates_signal_dependencies_while_preserving_widget_id() {
    let mut rt = Runtime::new();
    let use_first_sig = signal(true);
    let sig_first = signal(1);
    let sig_second = signal(100);
    let events = Rc::new(RefCell::new(Vec::new()));
    let child_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(SignalSwitchingParent {
        use_first_sig,
        sig_first,
        sig_second,
        child_tracker: child_tracker.clone(),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_eq!(
        rt.get_widget(child_id).unwrap().kind(),
        &WidgetKind::Text("child:1".into())
    );

    use_first_sig.set(false);
    rt.update();

    assert_eq!(rt.get_widget(root_id).unwrap().children(), &[child_id]);
    assert_eq!(child_tracker.mounts(), 1);
    assert_eq!(child_tracker.unmounts(), 0);
    assert_eq!(child_tracker.builds(), 2);
    assert_eq!(
        rt.get_widget(child_id).unwrap().kind(),
        &WidgetKind::Text("child:100".into())
    );

    sig_first.set(2);
    rt.update();
    assert_eq!(child_tracker.builds(), 2);

    sig_second.set(101);
    rt.update();
    assert_eq!(child_tracker.builds(), 3);
    assert_eq!(
        rt.get_widget(child_id).unwrap().kind(),
        &WidgetKind::Text("child:101".into())
    );
}

#[test]
fn unkeyed_child_replaces_widget_id_and_cycles_lifecycle_when_type_changes() {
    let mut rt = Runtime::new();
    let use_a = signal(true);
    let events = Rc::new(RefCell::new(Vec::new()));
    let a_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let b_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(TypeSwitchParent {
        use_a,
        a_tracker: a_tracker.clone(),
        b_tracker: b_tracker.clone(),
    });

    let old_child_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_eq!(a_tracker.mounts(), 1);
    assert_eq!(a_tracker.unmounts(), 0);
    assert_eq!(b_tracker.mounts(), 0);

    use_a.set(false);
    rt.update();

    let new_child_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_ne!(new_child_id, old_child_id);
    assert_eq!(rt.get_widget(old_child_id), None);
    assert_eq!(
        rt.get_widget(new_child_id).unwrap().kind(),
        &WidgetKind::Text("from-b".into())
    );
    assert_eq!(a_tracker.unmounts(), 1);
    assert_eq!(b_tracker.mounts(), 1);
    assert_eq!(b_tracker.unmounts(), 0);
    assert_eq!(
        *events.borrow(),
        vec!["mount:child-a", "unmount:child-a", "mount:child-b"]
    );
}

#[test]
fn keyed_siblings_retain_widget_ids_and_skip_remount_when_reordered() {
    let mut rt = Runtime::new();
    let items = signal(vec![
        ("a", String::from("A1")),
        ("b", String::from("B1")),
        ("c", String::from("C1")),
    ]);
    let events = Rc::new(RefCell::new(Vec::new()));
    let ta = TrackedLifecycle::new(Rc::clone(&events));
    let tb = TrackedLifecycle::new(Rc::clone(&events));
    let tc = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(KeyedListParent {
        items,
        trackers: vec![("a", ta.clone()), ("b", tb.clone()), ("c", tc.clone())],
        wrap_in_inline_container: false,
    });

    let initial = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(initial.len(), 3);
    let (id_a, id_b, id_c) = (initial[0], initial[1], initial[2]);

    items.set(vec![
        ("c", String::from("C2")),
        ("a", String::from("A2")),
        ("b", String::from("B2")),
    ]);
    rt.update();

    assert_eq!(
        rt.get_widget(root_id).unwrap().children(),
        &[id_c, id_a, id_b]
    );
    assert_eq!(
        rt.get_widget(id_a).unwrap().kind(),
        &WidgetKind::Text("A2".into())
    );
    assert_eq!(
        rt.get_widget(id_b).unwrap().kind(),
        &WidgetKind::Text("B2".into())
    );
    assert_eq!(
        rt.get_widget(id_c).unwrap().kind(),
        &WidgetKind::Text("C2".into())
    );

    for (tracker, expected_id) in [(&ta, id_a), (&tb, id_b), (&tc, id_c)] {
        assert_eq!(tracker.mounts(), 1);
        assert_eq!(tracker.unmounts(), 0);
        assert_eq!(tracker.builds(), 2);
        assert_eq!(tracker.seen_ids(), vec![expected_id, expected_id]);
    }
    assert_eq!(events.borrow().len(), 3);
}

#[test]
fn keyed_child_with_same_key_but_different_type_replaces_widget_id() {
    let mut rt = Runtime::new();
    let use_a = signal(true);
    let events = Rc::new(RefCell::new(Vec::new()));
    let a_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let b_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(SameKeyDifferentTypeParent {
        use_a,
        a_tracker: a_tracker.clone(),
        b_tracker: b_tracker.clone(),
    });
    let old_id = rt.get_widget(root_id).unwrap().children()[0];

    use_a.set(false);
    rt.update();

    let new_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_ne!(new_id, old_id);
    assert_eq!(rt.get_widget(old_id), None);
    assert_eq!(
        rt.get_widget(new_id).unwrap().kind(),
        &WidgetKind::Text("B".into())
    );
    assert_eq!(a_tracker.unmounts(), 1);
    assert_eq!(b_tracker.mounts(), 1);
    assert_eq!(
        *events.borrow(),
        vec!["mount:keyed-a", "unmount:keyed-a", "mount:keyed-b"]
    );
}

#[test]
fn nested_keyed_list_inside_inline_container_preserves_ids_on_reorder() {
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
        trackers: vec![("a", ta.clone()), ("b", tb.clone()), ("c", tc.clone())],
        wrap_in_inline_container: true,
    });

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(root_children.len(), 2);
    let (header_id, list_container_id) = (root_children[0], root_children[1]);
    let initial_list = rt
        .get_widget(list_container_id)
        .unwrap()
        .children()
        .to_vec();
    let (id_a, id_b, id_c) = (initial_list[0], initial_list[1], initial_list[2]);

    items.set(vec![
        ("c", String::from("C")),
        ("b", String::from("B")),
        ("a", String::from("A")),
    ]);
    rt.update();

    assert_eq!(
        rt.get_widget(root_id).unwrap().children(),
        &[header_id, list_container_id]
    );
    assert_eq!(
        rt.get_widget(list_container_id).unwrap().children(),
        &[id_c, id_b, id_a]
    );
    for tracker in [&ta, &tb, &tc] {
        assert_eq!(tracker.mounts(), 1);
        assert_eq!(tracker.unmounts(), 0);
    }
}

#[test]
fn removing_branch_cascades_unmount_children_before_parents_and_releases_signal_subscriptions() {
    let mut rt = Runtime::new();
    let show_branch = signal(true);
    let survivor_sig = signal(1);
    let branch_sig = signal(10);
    let mid_sig = signal(20);
    let leaf_sig = signal(30);

    let events = Rc::new(RefCell::new(Vec::new()));
    let root_builds = Rc::new(Cell::new(0));
    let survivor_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let branch_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let mid_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let leaf_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(CascadeRoot {
        show_branch,
        survivor_sig,
        branch_sig,
        mid_sig,
        leaf_sig,
        root_builds: Rc::clone(&root_builds),
        survivor_tracker: survivor_tracker.clone(),
        branch_tracker: branch_tracker.clone(),
        mid_tracker: mid_tracker.clone(),
        leaf_tracker: leaf_tracker.clone(),
    });

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let survivor_id = root_children[0];
    let branch_id = root_children[1];
    let mid_id = rt.get_widget(branch_id).unwrap().children()[0];
    let mid_children = rt.get_widget(mid_id).unwrap().children().to_vec();
    let mid_inline_text_id = mid_children[0];
    let leaf_id = mid_children[1];

    events.borrow_mut().clear();

    show_branch.set(false);
    leaf_sig.set(31);
    rt.update();

    assert_eq!(root_builds.get(), 2);
    assert_eq!(rt.get_widget(root_id).unwrap().children(), &[survivor_id]);
    assert_eq!(rt.get_widget(branch_id), None);
    assert_eq!(rt.get_widget(mid_id), None);
    assert_eq!(rt.get_widget(mid_inline_text_id), None);
    assert_eq!(rt.get_widget(leaf_id), None);
    assert_eq!(rt.widget_tree().unwrap().len(), 2);

    assert_eq!(
        *events.borrow(),
        vec!["unmount:leaf", "unmount:mid", "unmount:branch"]
    );
    assert_eq!(leaf_tracker.builds(), 1);
    assert_eq!(mid_tracker.builds(), 1);
    assert_eq!(branch_tracker.builds(), 1);
    assert_eq!(survivor_tracker.mounts(), 1);
    assert_eq!(survivor_tracker.unmounts(), 0);

    branch_sig.set(11);
    mid_sig.set(21);
    leaf_sig.set(32);
    rt.update();

    assert_eq!(root_builds.get(), 2);
    assert_eq!(branch_tracker.builds(), 1);
    assert_eq!(mid_tracker.builds(), 1);
    assert_eq!(leaf_tracker.builds(), 1);
    assert_eq!(survivor_tracker.builds(), 2);

    survivor_sig.set(2);
    rt.update();
    assert_eq!(survivor_tracker.builds(), 3);
    assert_eq!(
        rt.get_widget(survivor_id).unwrap().kind(),
        &WidgetKind::Text("survivor:2".into())
    );
}
