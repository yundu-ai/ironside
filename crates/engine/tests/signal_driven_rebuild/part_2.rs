use super::*;

#[test]
fn multiple_runtimes_update_independently_with_shared_and_local_signals() {
    let shared = signal(1);
    let local1 = signal(10);
    let local2 = signal(20);

    let rt1_shared_builds = Rc::new(Cell::new(0));
    let rt1_local_builds = Rc::new(Cell::new(0));
    let rt2_shared_builds = Rc::new(Cell::new(0));
    let rt2_local_builds = Rc::new(Cell::new(0));

    let mut rt1 = Runtime::new();
    let mut rt2 = Runtime::new();

    let root1 = rt1.mount(DualSignalRoot {
        shared,
        local: local1,
        shared_builds: Rc::clone(&rt1_shared_builds),
        local_builds: Rc::clone(&rt1_local_builds),
    });
    let root2 = rt2.mount(DualSignalRoot {
        shared,
        local: local2,
        shared_builds: Rc::clone(&rt2_shared_builds),
        local_builds: Rc::clone(&rt2_local_builds),
    });

    let rt1_children = rt1.get_widget(root1).unwrap().children().to_vec();
    let rt2_children = rt2.get_widget(root2).unwrap().children().to_vec();

    shared.set(2);
    rt1.update();

    assert_eq!(rt1_shared_builds.get(), 2);
    assert_eq!(rt1_local_builds.get(), 1);
    assert_eq!(rt2_shared_builds.get(), 1);
    assert_eq!(rt2_local_builds.get(), 1);
    assert_eq!(
        rt1.get_widget(rt1_children[0]).unwrap().kind(),
        &WidgetKind::Text("count=2".into())
    );
    assert_eq!(
        rt2.get_widget(rt2_children[0]).unwrap().kind(),
        &WidgetKind::Text("count=1".into())
    );

    rt2.update();
    assert_eq!(rt1_shared_builds.get(), 2);
    assert_eq!(rt2_shared_builds.get(), 2);
    assert_eq!(
        rt2.get_widget(rt2_children[0]).unwrap().kind(),
        &WidgetKind::Text("count=2".into())
    );

    local1.set(11);
    rt2.update();
    assert_eq!(rt1_local_builds.get(), 1);
    assert_eq!(rt2_local_builds.get(), 1);

    rt1.update();
    assert_eq!(rt1_local_builds.get(), 2);
    assert_eq!(rt2_local_builds.get(), 1);
    assert_eq!(
        rt1.get_widget(rt1_children[1]).unwrap().kind(),
        &WidgetKind::Text("count=11".into())
    );
    assert_eq!(
        rt2.get_widget(rt2_children[1]).unwrap().kind(),
        &WidgetKind::Text("count=20".into())
    );
}

#[cfg(panic = "unwind")]
#[test]
fn panic_during_update_preserves_previous_widget_tree_and_subscriptions() {
    let mut rt = Runtime::new();
    let trigger_panic = signal(false);
    let old_child_sig = signal(1);
    let aborted_sibling_sig = signal(100);

    let old = LifecycleCounters::new();
    let aborted = LifecycleCounters::new();

    let root_id = rt.mount(PanicSafeParent {
        trigger_panic,
        old_child_sig,
        aborted_sibling_sig,
        old: old.clone(),
        aborted: aborted.clone(),
    });

    let old_child_id = rt.get_widget(root_id).unwrap().children()[0];
    let snapshot_before = rt.widget_tree().unwrap().clone();
    assert_eq!(
        rt.get_widget(old_child_id).unwrap().kind(),
        &WidgetKind::Text("first:1".into())
    );

    trigger_panic.set(true);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.update();
    }));
    assert!(res.is_err());

    assert_eq!(rt.widget_tree(), Some(&snapshot_before));
    assert_eq!(old.unmounts(), 0);
    assert_eq!(aborted.builds(), 1);
    assert_eq!(aborted.mounts(), 0);

    aborted_sibling_sig.set(200);
    rt.update();
    assert_eq!(aborted.builds(), 1);
    assert_eq!(old.builds(), 1);

    old_child_sig.set(2);
    rt.update();
    assert_eq!(old.builds(), 2);
    assert_eq!(
        rt.get_widget(old_child_id).unwrap().kind(),
        &WidgetKind::Text("first:2".into())
    );

    trigger_panic.set(false);
    rt.update();
    let recovered_child_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_eq!(
        rt.get_widget(recovered_child_id).unwrap().kind(),
        &WidgetKind::Text("first:2".into())
    );
    old_child_sig.set(3);
    rt.update();
    assert_eq!(
        rt.get_widget(recovered_child_id).unwrap().kind(),
        &WidgetKind::Text("first:3".into())
    );
}

#[cfg(panic = "unwind")]
#[test]
fn panic_in_one_dirty_widget_does_not_lose_other_dirty_widgets_in_same_batch() {
    let mut rt = Runtime::new();
    let first_panic = signal(false);
    let second_count = signal(1);
    let second_builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(TwoDirtySiblingsRoot {
        first_panic,
        second_count,
        second_builds: Rc::clone(&second_builds),
    });
    let second_id = rt.get_widget(root_id).unwrap().children()[1];
    assert_eq!(second_builds.get(), 1);

    first_panic.set(true);
    second_count.set(99);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.update();
    }));
    assert!(res.is_err());

    rt.update();
    assert_eq!(second_builds.get(), 2);
    assert_eq!(
        rt.get_widget(second_id).unwrap().kind(),
        &WidgetKind::Text("count=99".into())
    );
}
