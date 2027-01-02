use std::cell::Cell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::widget::WidgetKind;
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{ReadSignal, Signal, signal, split_signal};

mod part_1;
mod part_2;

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
                count: self.sig_a,
                builds: Rc::clone(&self.a_builds),
            }),
            WidgetNode::component(SignalCounter {
                count: self.sig_b,
                builds: Rc::clone(&self.b_builds),
            }),
            WidgetNode::component(StaticSibling {
                text: "static",
                builds: Rc::clone(&self.static_builds),
            }),
        ])
    }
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
                shared: self.shared,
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
                shared: self.shared,
                mid_builds: Rc::clone(&self.mid_builds),
                leaf_builds: Rc::clone(&self.leaf_builds),
            }),
        ])
    }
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
                value: self.first_sig,
                counters: self.first.clone(),
            })
        } else {
            WidgetNode::component(SecondBranchChild {
                value: self.second_sig,
                counters: self.second.clone(),
            })
        }
    }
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
                count: self.shared,
                builds: Rc::clone(&self.shared_builds),
            }),
            WidgetNode::component(SignalCounter {
                count: self.local,
                builds: Rc::clone(&self.local_builds),
            }),
        ])
    }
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
                    value: self.aborted_sibling_sig,
                    counters: self.aborted.clone(),
                }),
                WidgetNode::component(PanicOnChildBuild),
            ])
        } else {
            WidgetNode::component(FirstBranchChild {
                value: self.old_child_sig,
                counters: self.old.clone(),
            })
        }
    }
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
                should_panic: self.first_panic,
            }),
            WidgetNode::component(SignalCounter {
                count: self.second_count,
                builds: Rc::clone(&self.second_builds),
            }),
        ])
    }
}
