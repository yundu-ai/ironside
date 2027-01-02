use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetKind;
use ironside_engine::runtime::{ChangeSubscription, Runtime, WidgetChanges};
use ironside_reactivity::{Signal, signal};

mod part_1;
mod part_2;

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

struct SignalSwitchingParent {
    use_first_sig: Signal<bool>,
    sig_first: Signal<i32>,
    sig_second: Signal<i32>,
    child_tracker: TrackedLifecycle,
}

impl Component for SignalSwitchingParent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let active_sig = if self.use_first_sig.get() {
            self.sig_first
        } else {
            self.sig_second
        };
        WidgetNode::component(ReactiveLeaf {
            name: "child",
            sig: active_sig,
            tracker: self.child_tracker.clone(),
        })
    }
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
                sig: self.leaf_sig,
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
            mid_sig: self.mid_sig,
            leaf_sig: self.leaf_sig,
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
            sig: self.survivor_sig,
            tracker: self.survivor_tracker.clone(),
        })];
        if self.show_branch.get() {
            children.push(WidgetNode::component(ReactiveBranch {
                branch_sig: self.branch_sig,
                mid_sig: self.mid_sig,
                leaf_sig: self.leaf_sig,
                branch_tracker: self.branch_tracker.clone(),
                mid_tracker: self.mid_tracker.clone(),
                leaf_tracker: self.leaf_tracker.clone(),
            }));
        }
        WidgetNode::container(children)
    }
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
            branch_sig: self.branch_sig,
            mid_sig: self.mid_sig,
            leaf_sig: self.leaf_sig,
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
