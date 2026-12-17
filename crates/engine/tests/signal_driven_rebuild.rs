use std::cell::Cell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::widget::WidgetKind;
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{ReadSignal, Signal, signal, split_signal};

#[derive(Clone, Default)]
struct LifecycleCounters {
    builds: Rc<Cell<usize>>,
    mounts: Rc<Cell<usize>>,
    unmounts: Rc<Cell<usize>>,
}

impl LifecycleCounters {
    fn new() -> Self {
        Self::default()
    }

    fn inc_build(&self) {
        self.builds.set(self.builds.get() + 1);
    }

    fn inc_mount(&self) {
        self.mounts.set(self.mounts.get() + 1);
    }

    fn inc_unmount(&self) {
        self.unmounts.set(self.unmounts.get() + 1);
    }

    fn builds(&self) -> usize {
        self.builds.get()
    }

    #[cfg(panic = "unwind")]
    fn mounts(&self) -> usize {
        self.mounts.get()
    }

    #[cfg(panic = "unwind")]
    fn unmounts(&self) -> usize {
        self.unmounts.get()
    }
}

struct SignalCounter {
    count: Signal<i32>,
    builds: Rc<Cell<usize>>,
}

impl Component for SignalCounter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.builds.set(self.builds.get() + 1);
        WidgetNode::text(format!("count={}", self.count.get()))
    }
}

struct ReadSignalText {
    text: ReadSignal<String>,
    builds: Rc<Cell<usize>>,
}

impl Component for ReadSignalText {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.builds.set(self.builds.get() + 1);
        WidgetNode::text(self.text.get())
    }
}

#[test]
fn signal_write_does_not_rebuild_until_explicit_update() {
    let mut rt = Runtime::new();
    let count = signal(1);
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(SignalCounter {
        count: count.clone(),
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

struct StaticSibling {
    text: &'static str,
    builds: Rc<Cell<usize>>,
}

impl Component for StaticSibling {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.builds.set(self.builds.get() + 1);
        WidgetNode::text(self.text)
    }
}

struct SelectiveParent {
    sig_a: Signal<i32>,
    sig_b: Signal<i32>,
    parent_builds: Rc<Cell<usize>>,
    a_builds: Rc<Cell<usize>>,
    b_builds: Rc<Cell<usize>>,
    static_builds: Rc<Cell<usize>>,
}

impl Component for SelectiveParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.parent_builds.set(self.parent_builds.get() + 1);
        WidgetNode::container(vec![
            WidgetNode::component(SignalCounter {
                count: self.sig_a.clone(),
                builds: Rc::clone(&self.a_builds),
            }),
            WidgetNode::component(SignalCounter {
                count: self.sig_b.clone(),
                builds: Rc::clone(&self.b_builds),
            }),
            WidgetNode::component(StaticSibling {
                text: "static",
                builds: Rc::clone(&self.static_builds),
            }),
        ])
    }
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
        sig_a: sig_a.clone(),
        sig_b: sig_b.clone(),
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

struct SumTwoSignals {
    a: Signal<i32>,
    b: Signal<i32>,
    builds: Rc<Cell<usize>>,
}

impl Component for SumTwoSignals {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.builds.set(self.builds.get() + 1);
        let sum = self.a.get() + self.b.get();
        WidgetNode::text(format!("sum={sum}"))
    }
}

#[test]
fn multiple_writes_to_same_or_multiple_signals_before_update_rebuild_widget_once() {
    let mut rt = Runtime::new();
    let a = signal(1);
    let b = signal(10);
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(SumTwoSignals {
        a: a.clone(),
        b: b.clone(),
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

struct SharedLeaf {
    shared: Signal<i32>,
    builds: Rc<Cell<usize>>,
}

impl Component for SharedLeaf {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.builds.set(self.builds.get() + 1);
        WidgetNode::text(format!("leaf={}", self.shared.get()))
    }
}

struct SharedMid {
    shared: Signal<i32>,
    mid_builds: Rc<Cell<usize>>,
    leaf_builds: Rc<Cell<usize>>,
}

impl Component for SharedMid {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.mid_builds.set(self.mid_builds.get() + 1);
        let v = self.shared.get();
        let mut children = Vec::with_capacity(9);
        children.push(WidgetNode::text(format!("mid={v}")));
        for _ in 0..8 {
            children.push(WidgetNode::component(SharedLeaf {
                shared: self.shared.clone(),
                builds: Rc::clone(&self.leaf_builds),
            }));
        }
        WidgetNode::container(children)
    }
}

struct SharedRoot {
    shared: Signal<i32>,
    root_builds: Rc<Cell<usize>>,
    mid_builds: Rc<Cell<usize>>,
    leaf_builds: Rc<Cell<usize>>,
}

impl Component for SharedRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.root_builds.set(self.root_builds.get() + 1);
        let v = self.shared.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("root={v}")),
            WidgetNode::component(SharedMid {
                shared: self.shared.clone(),
                mid_builds: Rc::clone(&self.mid_builds),
                leaf_builds: Rc::clone(&self.leaf_builds),
            }),
        ])
    }
}

#[test]
fn ancestor_and_descendants_sharing_signal_rebuild_once_each_top_down() {
    let mut rt = Runtime::new();
    let shared = signal(1);
    let root_builds = Rc::new(Cell::new(0));
    let mid_builds = Rc::new(Cell::new(0));
    let leaf_builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(SharedRoot {
        shared: shared.clone(),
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

struct ConditionalBranch {
    show_a: Signal<bool>,
    a: Signal<i32>,
    b: Signal<i32>,
    builds: Rc<Cell<usize>>,
}

impl Component for ConditionalBranch {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.builds.set(self.builds.get() + 1);
        if self.show_a.get() {
            WidgetNode::text(format!("A:{}", self.a.get()))
        } else {
            WidgetNode::text(format!("B:{}", self.b.get()))
        }
    }
}

#[test]
fn conditional_branch_recomputes_dependencies_and_unsubscribes_inactive_signals() {
    let mut rt = Runtime::new();
    let show_a = signal(true);
    let a = signal(1);
    let b = signal(100);
    let builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(ConditionalBranch {
        show_a: show_a.clone(),
        a: a.clone(),
        b: b.clone(),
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

struct FirstBranchChild {
    value: Signal<i32>,
    counters: LifecycleCounters,
}

impl Component for FirstBranchChild {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.counters.inc_build();
        WidgetNode::text(format!("first:{}", self.value.get()))
    }

    fn on_mount(&mut self) {
        self.counters.inc_mount();
    }

    fn on_unmount(&mut self) {
        self.counters.inc_unmount();
    }
}

struct SecondBranchChild {
    value: Signal<i32>,
    counters: LifecycleCounters,
}

impl Component for SecondBranchChild {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        self.counters.inc_build();
        WidgetNode::text(format!("second:{}", self.value.get()))
    }

    fn on_mount(&mut self) {
        self.counters.inc_mount();
    }

    fn on_unmount(&mut self) {
        self.counters.inc_unmount();
    }
}

struct SwitchingParent {
    use_first: Signal<bool>,
    first_sig: Signal<i32>,
    second_sig: Signal<i32>,
    first: LifecycleCounters,
    second: LifecycleCounters,
}

impl Component for SwitchingParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        if self.use_first.get() {
            WidgetNode::component(FirstBranchChild {
                value: self.first_sig.clone(),
                counters: self.first.clone(),
            })
        } else {
            WidgetNode::component(SecondBranchChild {
                value: self.second_sig.clone(),
                counters: self.second.clone(),
            })
        }
    }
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
        use_first: use_first.clone(),
        first_sig: first_sig.clone(),
        second_sig: second_sig.clone(),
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

struct DualSignalRoot {
    shared: Signal<i32>,
    local: Signal<i32>,
    shared_builds: Rc<Cell<usize>>,
    local_builds: Rc<Cell<usize>>,
}

impl Component for DualSignalRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(SignalCounter {
                count: self.shared.clone(),
                builds: Rc::clone(&self.shared_builds),
            }),
            WidgetNode::component(SignalCounter {
                count: self.local.clone(),
                builds: Rc::clone(&self.local_builds),
            }),
        ])
    }
}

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
        shared: shared.clone(),
        local: local1.clone(),
        shared_builds: Rc::clone(&rt1_shared_builds),
        local_builds: Rc::clone(&rt1_local_builds),
    });
    let root2 = rt2.mount(DualSignalRoot {
        shared: shared.clone(),
        local: local2.clone(),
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
struct PanicOnChildBuild;

#[cfg(panic = "unwind")]
impl Component for PanicOnChildBuild {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        panic!("child build failed during update");
    }
}

#[cfg(panic = "unwind")]
struct PanicSafeParent {
    trigger_panic: Signal<bool>,
    old_child_sig: Signal<i32>,
    aborted_sibling_sig: Signal<i32>,
    old: LifecycleCounters,
    aborted: LifecycleCounters,
}

#[cfg(panic = "unwind")]
impl Component for PanicSafeParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        if self.trigger_panic.get() {
            WidgetNode::container(vec![
                WidgetNode::component(SecondBranchChild {
                    value: self.aborted_sibling_sig.clone(),
                    counters: self.aborted.clone(),
                }),
                WidgetNode::component(PanicOnChildBuild),
            ])
        } else {
            WidgetNode::component(FirstBranchChild {
                value: self.old_child_sig.clone(),
                counters: self.old.clone(),
            })
        }
    }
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
        trigger_panic: trigger_panic.clone(),
        old_child_sig: old_child_sig.clone(),
        aborted_sibling_sig: aborted_sibling_sig.clone(),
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
struct ConditionalPanicChild {
    should_panic: Signal<bool>,
}

#[cfg(panic = "unwind")]
impl Component for ConditionalPanicChild {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        if self.should_panic.get() {
            panic!("first dirty sibling failed");
        }
        WidgetNode::text("ok")
    }
}

#[cfg(panic = "unwind")]
struct TwoDirtySiblingsRoot {
    first_panic: Signal<bool>,
    second_count: Signal<i32>,
    second_builds: Rc<Cell<usize>>,
}

#[cfg(panic = "unwind")]
impl Component for TwoDirtySiblingsRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(ConditionalPanicChild {
                should_panic: self.first_panic.clone(),
            }),
            WidgetNode::component(SignalCounter {
                count: self.second_count.clone(),
                builds: Rc::clone(&self.second_builds),
            }),
        ])
    }
}

#[cfg(panic = "unwind")]
#[test]
fn panic_in_one_dirty_widget_does_not_lose_other_dirty_widgets_in_same_batch() {
    let mut rt = Runtime::new();
    let first_panic = signal(false);
    let second_count = signal(1);
    let second_builds = Rc::new(Cell::new(0));

    let root_id = rt.mount(TwoDirtySiblingsRoot {
        first_panic: first_panic.clone(),
        second_count: second_count.clone(),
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
