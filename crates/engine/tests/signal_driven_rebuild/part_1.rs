use super::*;

#[test]
fn signal_write_does_not_rebuild_until_explicit_update() {
    let mut rt = Runtime::new();
    let count = signal(1);
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(SignalCounter {
        count,
        builds: Rc::clone(&builds),
    });

    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("count=1".into())
    );

    count.set(2);
    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("count=1".into())
    );

    rt.update();
    assert_eq!(builds.get(), 2);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("count=2".into())
    );

    rt.update();
    assert_eq!(builds.get(), 2);
}

#[test]
fn read_signal_tracks_dependency_and_write_signal_triggers_rebuild_on_update() {
    let mut rt = Runtime::new();
    let (read_text, write_text) = split_signal(signal(String::from("initial")));
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(ReadSignalText {
        text: read_text,
        builds: Rc::clone(&builds),
    });

    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("initial".into())
    );

    write_text.set(String::from("updated"));
    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("initial".into())
    );

    rt.update();
    assert_eq!(builds.get(), 2);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("updated".into())
    );
}

#[test]
fn updating_one_signal_rebuilds_only_dependent_sibling_and_ignores_unsubscribed_signal() {
    let mut rt = Runtime::new();
    let sig_a = signal(10);
    let sig_b = signal(20);
    let unused_sig = signal(999);

    let parent_builds = Rc::new(Cell::new(0));
    let a_builds = Rc::new(Cell::new(0));
    let b_builds = Rc::new(Cell::new(0));
    let static_builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(SelectiveParent {
        sig_a,
        sig_b,
        parent_builds: Rc::clone(&parent_builds),
        a_builds: Rc::clone(&a_builds),
        b_builds: Rc::clone(&b_builds),
        static_builds: Rc::clone(&static_builds),
    });

    assert_eq!(parent_builds.get(), 1);
    assert_eq!(a_builds.get(), 1);
    assert_eq!(b_builds.get(), 1);
    assert_eq!(static_builds.get(), 1);

    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(children.len(), 3);
    let (id_a, id_b, id_static) = (children[0], children[1], children[2]);

    unused_sig.set(1000);
    rt.update();
    assert_eq!(parent_builds.get(), 1);
    assert_eq!(a_builds.get(), 1);
    assert_eq!(b_builds.get(), 1);
    assert_eq!(static_builds.get(), 1);

    sig_a.set(11);
    rt.update();
    assert_eq!(parent_builds.get(), 1);
    assert_eq!(a_builds.get(), 2);
    assert_eq!(b_builds.get(), 1);
    assert_eq!(static_builds.get(), 1);

    assert_eq!(
        rt.get_widget(root_id).unwrap().children(),
        &[id_a, id_b, id_static]
    );
    assert_eq!(
        rt.get_widget(id_a).unwrap().kind(),
        &WidgetKind::Text("count=11".into())
    );
    assert_eq!(rt.get_widget(id_a).unwrap().parent(), Some(root_id));
    assert_eq!(
        rt.get_widget(id_b).unwrap().kind(),
        &WidgetKind::Text("count=20".into())
    );
    assert_eq!(
        rt.get_widget(id_static).unwrap().kind(),
        &WidgetKind::Text("static".into())
    );

    sig_b.set(22);
    rt.update();
    assert_eq!(parent_builds.get(), 1);
    assert_eq!(a_builds.get(), 2);
    assert_eq!(b_builds.get(), 2);
    assert_eq!(static_builds.get(), 1);
    assert_eq!(
        rt.get_widget(id_b).unwrap().kind(),
        &WidgetKind::Text("count=22".into())
    );
}

#[test]
fn multiple_writes_to_same_or_multiple_signals_before_update_rebuild_widget_once() {
    let mut rt = Runtime::new();
    let a = signal(1);
    let b = signal(10);
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(SumTwoSignals {
        a,
        b,
        builds: Rc::clone(&builds),
    });

    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("sum=11".into())
    );

    a.set(2);
    a.set(3);
    a.set(4);
    b.set(20);
    b.set(30);
    assert_eq!(builds.get(), 1);

    rt.update();
    assert_eq!(builds.get(), 2);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("sum=34".into())
    );
}

#[test]
fn ancestor_and_descendants_sharing_signal_rebuild_once_each_top_down() {
    let mut rt = Runtime::new();
    let shared = signal(1);
    let root_builds = Rc::new(Cell::new(0));
    let mid_builds = Rc::new(Cell::new(0));
    let leaf_builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(SharedRoot {
        shared,
        root_builds: Rc::clone(&root_builds),
        mid_builds: Rc::clone(&mid_builds),
        leaf_builds: Rc::clone(&leaf_builds),
    });

    assert_eq!(root_builds.get(), 1);
    assert_eq!(mid_builds.get(), 1);
    assert_eq!(leaf_builds.get(), 8);

    shared.set(2);
    rt.update();

    assert_eq!(root_builds.get(), 2);
    assert_eq!(mid_builds.get(), 2);
    assert_eq!(leaf_builds.get(), 16);

    let tree = rt.widget_tree().unwrap();
    let root = tree.get(root_id).unwrap();
    assert_eq!(
        tree.get(root.children()[0]).unwrap().kind(),
        &WidgetKind::Text("root=2".into())
    );
    let mid = tree.get(root.children()[1]).unwrap();
    assert_eq!(
        tree.get(mid.children()[0]).unwrap().kind(),
        &WidgetKind::Text("mid=2".into())
    );
    assert_eq!(
        tree.get(mid.children()[1]).unwrap().kind(),
        &WidgetKind::Text("leaf=2".into())
    );
    assert_eq!(tree.len(), 12);
}

#[test]
fn conditional_branch_recomputes_dependencies_and_unsubscribes_inactive_signals() {
    let mut rt = Runtime::new();
    let show_a = signal(true);
    let a = signal(1);
    let b = signal(100);
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(ConditionalBranch {
        show_a,
        a,
        b,
        builds: Rc::clone(&builds),
    });

    assert_eq!(builds.get(), 1);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("A:1".into())
    );

    b.set(101);
    rt.update();
    assert_eq!(builds.get(), 1);

    a.set(2);
    rt.update();
    assert_eq!(builds.get(), 2);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("A:2".into())
    );

    show_a.set(false);
    rt.update();
    assert_eq!(builds.get(), 3);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("B:101".into())
    );

    a.set(3);
    a.set(4);
    rt.update();
    assert_eq!(builds.get(), 3);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("B:101".into())
    );

    b.set(200);
    rt.update();
    assert_eq!(builds.get(), 4);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("B:200".into())
    );

    show_a.set(true);
    rt.update();
    assert_eq!(builds.get(), 5);
    assert_eq!(
        rt.get_widget(root_id).unwrap().kind(),
        &WidgetKind::Text("A:4".into())
    );

    b.set(300);
    rt.update();
    assert_eq!(builds.get(), 5);
}

#[test]
fn switching_child_component_type_stops_old_child_from_reacting_to_its_signal() {
    let mut rt = Runtime::new();
    let use_first = signal(true);
    let first_sig = signal(1);
    let second_sig = signal(10);

    let first = LifecycleCounters::new();
    let second = LifecycleCounters::new();

    let root_id = rt.mount(SwitchingParent {
        use_first,
        first_sig,
        second_sig,
        first: first.clone(),
        second: second.clone(),
    });

    assert_eq!(first.builds(), 1);
    assert_eq!(second.builds(), 0);

    use_first.set(false);
    rt.update();

    assert_eq!(second.builds(), 1);
    let new_child_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_eq!(
        rt.get_widget(new_child_id).unwrap().kind(),
        &WidgetKind::Text("second:10".into())
    );

    first_sig.set(999);
    rt.update();
    assert_eq!(first.builds(), 1);
    assert_eq!(second.builds(), 1);

    second_sig.set(20);
    rt.update();
    assert_eq!(first.builds(), 1);
    assert_eq!(second.builds(), 2);
    assert_eq!(
        rt.get_widget(new_child_id).unwrap().kind(),
        &WidgetKind::Text("second:20".into())
    );
}
