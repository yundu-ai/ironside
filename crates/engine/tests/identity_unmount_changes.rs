use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetKind;
use ironside_engine::runtime::{ChangeSubscription, Runtime, WidgetChanges};
use ironside_reactivity::{Signal, signal};

#[derive(Clone, Default)]
struct TrackedLifecycle {
    builds: Rc<Cell<usize>>,
    mounts: Rc<Cell<usize>>,
    unmounts: Rc<Cell<usize>>,
    seen_ids: Rc<RefCell<Vec<WidgetId>>>,
    events: Rc<RefCell<Vec<String>>>,
}

impl TrackedLifecycle {
    fn new(events: Rc<RefCell<Vec<String>>>) -> Self {
        Self {
            events,
            ..Self::default()
        }
    }

    fn record_build(&self, id: WidgetId) {
        self.builds.set(self.builds.get() + 1);
        self.seen_ids.borrow_mut().push(id);
    }

    fn record_mount(&self, name: &str) {
        self.mounts.set(self.mounts.get() + 1);
        self.events.borrow_mut().push(format!("mount:{name}"));
    }

    fn record_unmount(&self, name: &str) {
        self.unmounts.set(self.unmounts.get() + 1);
        self.events.borrow_mut().push(format!("unmount:{name}"));
    }

    fn builds(&self) -> usize {
        self.builds.get()
    }

    fn mounts(&self) -> usize {
        self.mounts.get()
    }

    fn unmounts(&self) -> usize {
        self.unmounts.get()
    }

    fn seen_ids(&self) -> Vec<WidgetId> {
        self.seen_ids.borrow().clone()
    }
}

struct ChildA {
    name: String,
    text: String,
    tracker: TrackedLifecycle,
}

impl Component for ChildA {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.tracker.record_build(ctx.widget_id());
        WidgetNode::text(self.text.clone())
    }

    fn on_mount(&mut self) {
        self.tracker.record_mount(&self.name);
    }

    fn on_unmount(&mut self) {
        self.tracker.record_unmount(&self.name);
    }
}

struct ChildB {
    name: String,
    text: String,
    tracker: TrackedLifecycle,
}

impl Component for ChildB {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.tracker.record_build(ctx.widget_id());
        WidgetNode::text(self.text.clone())
    }

    fn on_mount(&mut self) {
        self.tracker.record_mount(&self.name);
    }

    fn on_unmount(&mut self) {
        self.tracker.record_unmount(&self.name);
    }
}

struct UnkeyedParent {
    version: Signal<i32>,
    a_tracker: TrackedLifecycle,
    b_tracker: TrackedLifecycle,
}

impl Component for UnkeyedParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let v = self.version.get();
        WidgetNode::container(vec![
            WidgetNode::component(ChildA {
                name: "child-a".into(),
                text: format!("a:v{v}"),
                tracker: self.a_tracker.clone(),
            }),
            WidgetNode::component(ChildB {
                name: "child-b".into(),
                text: "b:static".into(),
                tracker: self.b_tracker.clone(),
            }),
            WidgetNode::text(format!("inline:v{v}")),
        ])
    }
}

#[test]
fn unkeyed_child_preserves_widget_id_and_skips_remount_when_parent_rebuilds_same_type() {
    let mut rt = Runtime::new();
    let version = signal(1);
    let events = Rc::new(RefCell::new(Vec::new()));
    let a_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let b_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(UnkeyedParent {
        version: version.clone(),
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

    // Parent rebuilds with updated props on the same child Component types at the same positions.
    version.set(2);
    rt.update();

    let updated_children = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(updated_children, vec![id_a, id_b, id_inline]);

    // Existing children keep their WidgetId, do not unmount/remount, and render updated props.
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

struct SignalSwitchingParent {
    use_first_sig: Signal<bool>,
    sig_first: Signal<i32>,
    sig_second: Signal<i32>,
    child_tracker: TrackedLifecycle,
}

impl Component for SignalSwitchingParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let active_sig = if self.use_first_sig.get() {
            self.sig_first.clone()
        } else {
            self.sig_second.clone()
        };
        WidgetNode::component(ReactiveLeaf {
            name: "child",
            sig: active_sig,
            tracker: self.child_tracker.clone(),
        })
    }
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
        use_first_sig: use_first_sig.clone(),
        sig_first: sig_first.clone(),
        sig_second: sig_second.clone(),
        child_tracker: child_tracker.clone(),
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_eq!(
        rt.get_widget(child_id).unwrap().kind(),
        &WidgetKind::Text("child:1".into())
    );

    // Parent switches the Signal prop passed to the same child Component type.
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

    // Old signal no longer rebuilds the matched child.
    sig_first.set(2);
    rt.update();
    assert_eq!(child_tracker.builds(), 2);

    // New signal now drives the matched child directly.
    sig_second.set(101);
    rt.update();
    assert_eq!(child_tracker.builds(), 3);
    assert_eq!(
        rt.get_widget(child_id).unwrap().kind(),
        &WidgetKind::Text("child:101".into())
    );
}

struct TypeSwitchParent {
    use_a: Signal<bool>,
    a_tracker: TrackedLifecycle,
    b_tracker: TrackedLifecycle,
}

impl Component for TypeSwitchParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        if self.use_a.get() {
            WidgetNode::component(ChildA {
                name: "child-a".into(),
                text: "from-a".into(),
                tracker: self.a_tracker.clone(),
            })
        } else {
            WidgetNode::component(ChildB {
                name: "child-b".into(),
                text: "from-b".into(),
                tracker: self.b_tracker.clone(),
            })
        }
    }
}

#[test]
fn unkeyed_child_replaces_widget_id_and_cycles_lifecycle_when_type_changes() {
    let mut rt = Runtime::new();
    let use_a = signal(true);
    let events = Rc::new(RefCell::new(Vec::new()));
    let a_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let b_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(TypeSwitchParent {
        use_a: use_a.clone(),
        a_tracker: a_tracker.clone(),
        b_tracker: b_tracker.clone(),
    });

    let old_child_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_eq!(a_tracker.mounts(), 1);
    assert_eq!(a_tracker.unmounts(), 0);
    assert_eq!(b_tracker.mounts(), 0);

    // Switch child type at the same position: old unmounts, new gets fresh WidgetId and mounts.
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

struct KeyedListParent {
    items: Signal<Vec<(&'static str, String)>>,
    trackers: Vec<(&'static str, TrackedLifecycle)>,
    wrap_in_inline_container: bool,
}

impl Component for KeyedListParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let children: Vec<WidgetNode> = self
            .items
            .get()
            .into_iter()
            .map(|(key, text)| {
                let tracker = self
                    .trackers
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, t)| t.clone())
                    .expect("tracker registered for key");
                WidgetNode::keyed_component(
                    key,
                    ChildA {
                        name: key.into(),
                        text,
                        tracker,
                    },
                )
            })
            .collect();

        if self.wrap_in_inline_container {
            WidgetNode::container(vec![
                WidgetNode::text("header"),
                WidgetNode::container(children),
            ])
        } else {
            WidgetNode::container(children)
        }
    }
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
        items: items.clone(),
        trackers: vec![("a", ta.clone()), ("b", tb.clone()), ("c", tc.clone())],
        wrap_in_inline_container: false,
    });

    let initial = rt.get_widget(root_id).unwrap().children().to_vec();
    assert_eq!(initial.len(), 3);
    let (id_a, id_b, id_c) = (initial[0], initial[1], initial[2]);

    // Reorder [A, B, C] -> [C, A, B] with updated props.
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

    // Zero unmounts and zero extra mounts on reorder.
    for (tracker, expected_id) in [(&ta, id_a), (&tb, id_b), (&tc, id_c)] {
        assert_eq!(tracker.mounts(), 1);
        assert_eq!(tracker.unmounts(), 0);
        assert_eq!(tracker.builds(), 2);
        assert_eq!(tracker.seen_ids(), vec![expected_id, expected_id]);
    }
    assert_eq!(events.borrow().len(), 3);
}

struct SameKeyDifferentTypeParent {
    use_a: Signal<bool>,
    a_tracker: TrackedLifecycle,
    b_tracker: TrackedLifecycle,
}

impl Component for SameKeyDifferentTypeParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let child = if self.use_a.get() {
            WidgetNode::keyed_component(
                "same-key",
                ChildA {
                    name: "keyed-a".into(),
                    text: "A".into(),
                    tracker: self.a_tracker.clone(),
                },
            )
        } else {
            WidgetNode::keyed_component(
                "same-key",
                ChildB {
                    name: "keyed-b".into(),
                    text: "B".into(),
                    tracker: self.b_tracker.clone(),
                },
            )
        };
        WidgetNode::container(vec![child])
    }
}

#[test]
fn keyed_child_with_same_key_but_different_type_replaces_widget_id() {
    let mut rt = Runtime::new();
    let use_a = signal(true);
    let events = Rc::new(RefCell::new(Vec::new()));
    let a_tracker = TrackedLifecycle::new(Rc::clone(&events));
    let b_tracker = TrackedLifecycle::new(Rc::clone(&events));

    let root_id = rt.mount(SameKeyDifferentTypeParent {
        use_a: use_a.clone(),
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
        items: items.clone(),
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

struct ReactiveLeaf {
    name: &'static str,
    sig: Signal<i32>,
    tracker: TrackedLifecycle,
}

impl Component for ReactiveLeaf {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.tracker.record_build(ctx.widget_id());
        WidgetNode::text(format!("{}:{}", self.name, self.sig.get()))
    }

    fn on_mount(&mut self) {
        self.tracker.record_mount(self.name);
    }

    fn on_unmount(&mut self) {
        self.tracker.record_unmount(self.name);
    }
}

struct ReactiveMid {
    mid_sig: Signal<i32>,
    leaf_sig: Signal<i32>,
    mid_tracker: TrackedLifecycle,
    leaf_tracker: TrackedLifecycle,
}

impl Component for ReactiveMid {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.mid_tracker.record_build(ctx.widget_id());
        let v = self.mid_sig.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("mid-val:{v}")),
            WidgetNode::component(ReactiveLeaf {
                name: "leaf",
                sig: self.leaf_sig.clone(),
                tracker: self.leaf_tracker.clone(),
            }),
        ])
    }

    fn on_mount(&mut self) {
        self.mid_tracker.record_mount("mid");
    }

    fn on_unmount(&mut self) {
        self.mid_tracker.record_unmount("mid");
    }
}

struct ReactiveBranch {
    branch_sig: Signal<i32>,
    mid_sig: Signal<i32>,
    leaf_sig: Signal<i32>,
    branch_tracker: TrackedLifecycle,
    mid_tracker: TrackedLifecycle,
    leaf_tracker: TrackedLifecycle,
}

impl Component for ReactiveBranch {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.branch_tracker.record_build(ctx.widget_id());
        let _ = self.branch_sig.get();
        WidgetNode::component(ReactiveMid {
            mid_sig: self.mid_sig.clone(),
            leaf_sig: self.leaf_sig.clone(),
            mid_tracker: self.mid_tracker.clone(),
            leaf_tracker: self.leaf_tracker.clone(),
        })
    }

    fn on_mount(&mut self) {
        self.branch_tracker.record_mount("branch");
    }

    fn on_unmount(&mut self) {
        self.branch_tracker.record_unmount("branch");
    }
}

struct CascadeRoot {
    show_branch: Signal<bool>,
    survivor_sig: Signal<i32>,
    branch_sig: Signal<i32>,
    mid_sig: Signal<i32>,
    leaf_sig: Signal<i32>,
    root_builds: Rc<Cell<usize>>,
    survivor_tracker: TrackedLifecycle,
    branch_tracker: TrackedLifecycle,
    mid_tracker: TrackedLifecycle,
    leaf_tracker: TrackedLifecycle,
}

impl Component for CascadeRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.root_builds.set(self.root_builds.get() + 1);
        let mut children = vec![WidgetNode::component(ReactiveLeaf {
            name: "survivor",
            sig: self.survivor_sig.clone(),
            tracker: self.survivor_tracker.clone(),
        })];
        if self.show_branch.get() {
            children.push(WidgetNode::component(ReactiveBranch {
                branch_sig: self.branch_sig.clone(),
                mid_sig: self.mid_sig.clone(),
                leaf_sig: self.leaf_sig.clone(),
                branch_tracker: self.branch_tracker.clone(),
                mid_tracker: self.mid_tracker.clone(),
                leaf_tracker: self.leaf_tracker.clone(),
            }));
        }
        WidgetNode::container(children)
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
        show_branch: show_branch.clone(),
        survivor_sig: survivor_sig.clone(),
        branch_sig: branch_sig.clone(),
        mid_sig: mid_sig.clone(),
        leaf_sig: leaf_sig.clone(),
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

    // Dirty both show_branch (removes branch) and leaf_sig in the same pass:
    // branch and all descendants must unmount without rebuilding the doomed leaf.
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

    // Unmount order must be strictly children before parents.
    assert_eq!(
        *events.borrow(),
        vec!["unmount:leaf", "unmount:mid", "unmount:branch"]
    );
    assert_eq!(leaf_tracker.builds(), 1);
    assert_eq!(mid_tracker.builds(), 1);
    assert_eq!(branch_tracker.builds(), 1);
    assert_eq!(survivor_tracker.mounts(), 1);
    assert_eq!(survivor_tracker.unmounts(), 0);

    // Writing all unmounted branch signals afterwards triggers zero rebuilds and no errors.
    branch_sig.set(11);
    mid_sig.set(21);
    leaf_sig.set(32);
    rt.update();

    assert_eq!(root_builds.get(), 2);
    assert_eq!(branch_tracker.builds(), 1);
    assert_eq!(mid_tracker.builds(), 1);
    assert_eq!(leaf_tracker.builds(), 1);
    assert_eq!(survivor_tracker.builds(), 2);

    // Remaining mounted sibling still reacts to its own signal normally.
    survivor_sig.set(2);
    rt.update();
    assert_eq!(survivor_tracker.builds(), 3);
    assert_eq!(
        rt.get_widget(survivor_id).unwrap().kind(),
        &WidgetKind::Text("survivor:2".into())
    );
}

struct UnmountRoot {
    root_sig: Signal<i32>,
    branch_sig: Signal<i32>,
    mid_sig: Signal<i32>,
    leaf_sig: Signal<i32>,
    root_tracker: TrackedLifecycle,
    branch_tracker: TrackedLifecycle,
    mid_tracker: TrackedLifecycle,
    leaf_tracker: TrackedLifecycle,
}

impl Component for UnmountRoot {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.root_tracker.record_build(ctx.widget_id());
        let _ = self.root_sig.get();
        WidgetNode::component(ReactiveBranch {
            branch_sig: self.branch_sig.clone(),
            mid_sig: self.mid_sig.clone(),
            leaf_sig: self.leaf_sig.clone(),
            branch_tracker: self.branch_tracker.clone(),
            mid_tracker: self.mid_tracker.clone(),
            leaf_tracker: self.leaf_tracker.clone(),
        })
    }

    fn on_mount(&mut self) {
        self.root_tracker.record_mount("root");
    }

    fn on_unmount(&mut self) {
        self.root_tracker.record_unmount("root");
    }
}

#[test]
fn explicit_unmount_clears_tree_cascades_hooks_and_releases_all_subscriptions() {
    let mut rt = Runtime::new();
    // Unmounting an empty Runtime is a safe no-op.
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
        root_sig: root_sig.clone(),
        branch_sig: branch_sig.clone(),
        mid_sig: mid_sig.clone(),
        leaf_sig: leaf_sig.clone(),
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

    // Second unmount is a safe no-op.
    rt.unmount();
    assert_eq!(events.borrow().len(), 4);

    // Writes to all previously subscribed signals trigger nothing.
    root_sig.set(10);
    branch_sig.set(20);
    mid_sig.set(30);
    leaf_sig.set(40);
    rt.update();
    assert_eq!(root_tracker.builds(), 1);
    assert_eq!(branch_tracker.builds(), 1);
    assert_eq!(mid_tracker.builds(), 1);
    assert_eq!(leaf_tracker.builds(), 1);

    // Runtime remains reusable for a fresh mount after unmount.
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
        sig: count.clone(),
        tracker,
    });

    let notifications: Rc<RefCell<Vec<WidgetChanges>>> = Rc::new(RefCell::new(Vec::new()));
    let notifications_cb = Rc::clone(&notifications);
    let _sub = rt.subscribe_changes(move |changes| {
        notifications_cb.borrow_mut().push(changes.clone());
    });

    // No dirty widgets -> update() must not notify.
    rt.update();
    assert!(notifications.borrow().is_empty());

    // Updating the leaf signal produces a single notification with only `rebuilt`.
    count.set(2);
    rt.update();
    assert_eq!(notifications.borrow().len(), 1);
    let first = &notifications.borrow()[0];
    assert!(!first.is_empty());
    assert!(first.added.is_empty());
    assert!(first.removed.is_empty());
    assert_eq!(first.rebuilt, HashSet::from([root_id]));

    // Subsequent update() without writes does not notify again.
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
        show_branch: show_branch.clone(),
        survivor_sig: survivor_sig.clone(),
        branch_sig: branch_sig.clone(),
        mid_sig: mid_sig.clone(),
        leaf_sig: leaf_sig.clone(),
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

    // Remove branch: all cascaded descendants appear in `removed`.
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

    // Re-add branch: all newly instantiated widgets appear in `added`.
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
        items: items.clone(),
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

    // Remove "a", keep "b", add "c" in one update().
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
        items: items.clone(),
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
            sig: count.clone(),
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

        // First update: explicit & drop fire; canceller cancels later_sub before it runs.
        count.set(1);
        rt.update();
        assert_eq!(explicit_hits.get(), 1);
        assert_eq!(drop_hits.get(), 1);
        assert_eq!(cancelled_during_notify_hits.get(), 0);

        // Explicit unsubscribe stops notifications.
        sub_explicit.unsubscribe();
        count.set(2);
        rt.update();
        assert_eq!(explicit_hits.get(), 1);
        assert_eq!(drop_hits.get(), 2);

        // Dropping subscription stops notifications.
        drop(sub_drop);
        count.set(3);
        rt.update();
        assert_eq!(explicit_hits.get(), 1);
        assert_eq!(drop_hits.get(), 2);

        // Return a subscription that outlives Runtime to verify safe drop after Runtime drop.
        rt.subscribe_changes(|_| {})
    };

    dangling_sub.unsubscribe();
}

struct PlaceholderList {
    keys: Signal<Vec<&'static str>>,
}

impl Component for PlaceholderList {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(
            self.keys
                .get()
                .into_iter()
                .map(WidgetNode::placeholder)
                .collect(),
        )
    }
}

#[test]
fn keyed_placeholders_retain_widget_ids_when_reordered() {
    let mut rt = Runtime::new();
    let keys = signal(vec!["slot-a", "slot-b", "slot-c"]);

    let root_id = rt.mount(PlaceholderList { keys: keys.clone() });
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
