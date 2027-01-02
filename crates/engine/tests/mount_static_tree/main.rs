use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, VoidComponent, WidgetNode};
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_engine::runtime::Runtime;

mod part_1;

struct StaticText {
    text: &'static str,
    seen_id: Rc<Cell<Option<WidgetId>>>,
}

impl Component for StaticText {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.seen_id.set(Some(ctx.widget_id()));
        WidgetNode::text(self.text)
    }
}

struct PlaceholderComponent {
    key: &'static str,
}

impl Component for PlaceholderComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::placeholder(self.key)
    }
}

struct Label {
    text: String,
}

impl Component for Label {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text(self.text.clone())
    }
}

struct Card {
    title: String,
    body: String,
}

impl Component for Card {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(Label {
                text: self.title.clone(),
            }),
            WidgetNode::text(self.body.clone()),
        ])
    }
}

struct DirectWrapper {
    inner_text: String,
}

impl Component for DirectWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(Label {
            text: self.inner_text.clone(),
        })
    }
}

struct DeepRoot;

impl Component for DeepRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::component(DirectWrapper {
            inner_text: "level-3".into(),
        })])
    }
}

struct RecordingLeaf {
    label: String,
    built_ids: Rc<RefCell<Vec<WidgetId>>>,
}

impl Component for RecordingLeaf {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.built_ids.borrow_mut().push(ctx.widget_id());
        WidgetNode::text(self.label.clone())
    }
}

struct MixedTreeRoot {
    built_ids: Rc<RefCell<Vec<WidgetId>>>,
}

impl Component for MixedTreeRoot {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        self.built_ids.borrow_mut().push(ctx.widget_id());
        WidgetNode::container(vec![
            WidgetNode::empty(),
            WidgetNode::text("inline-text"),
            WidgetNode::placeholder("slot-1"),
            WidgetNode::container(vec![
                WidgetNode::keyed_component(
                    "item-a",
                    RecordingLeaf {
                        label: "A".into(),
                        built_ids: Rc::clone(&self.built_ids),
                    },
                ),
                WidgetNode::keyed_component(
                    "item-b",
                    RecordingLeaf {
                        label: "B".into(),
                        built_ids: Rc::clone(&self.built_ids),
                    },
                ),
            ]),
            WidgetNode::component(RecordingLeaf {
                label: "C".into(),
                built_ids: Rc::clone(&self.built_ids),
            }),
        ])
    }
}

fn collect_all_ids(tree: &WidgetTree, id: WidgetId, seen: &mut HashSet<WidgetId>) {
    assert!(seen.insert(id), "duplicate WidgetId found: {:?}", id);
    let widget = tree.get(id).expect("widget id in tree must resolve");
    for &child_id in widget.children() {
        let child = tree.get(child_id).expect("child id must resolve");
        assert_eq!(child.parent(), Some(id));
        collect_all_ids(tree, child_id, seen);
    }
}

struct LifecycleComponent {
    name: &'static str,
    mount_count: Rc<Cell<usize>>,
    events: Rc<RefCell<Vec<String>>>,
    children: Vec<(&'static str, Rc<Cell<usize>>)>,
}

impl Component for LifecycleComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        if self.children.is_empty() {
            WidgetNode::text(self.name)
        } else {
            let child_nodes = self
                .children
                .iter()
                .map(|(child_name, child_count)| {
                    WidgetNode::component(LifecycleComponent {
                        name: child_name,
                        mount_count: Rc::clone(child_count),
                        events: Rc::clone(&self.events),
                        children: Vec::new(),
                    })
                })
                .collect();
            WidgetNode::container(child_nodes)
        }
    }

    fn on_mount(&mut self) {
        self.mount_count.set(self.mount_count.get() + 1);
        self.events
            .borrow_mut()
            .push(format!("mount:{}", self.name));
    }

    fn on_unmount(&mut self) {
        self.events
            .borrow_mut()
            .push(format!("unmount:{}", self.name));
    }
}

#[cfg(panic = "unwind")]
struct PanicDuringBuild;

#[cfg(panic = "unwind")]
impl Component for PanicDuringBuild {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        panic!("build failed");
    }
}

#[cfg(panic = "unwind")]
struct PartialPanicRoot {
    sibling_mounts: Rc<Cell<usize>>,
    events: Rc<RefCell<Vec<String>>>,
}

#[cfg(panic = "unwind")]
impl Component for PartialPanicRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(LifecycleComponent {
                name: "ok-sibling",
                mount_count: Rc::clone(&self.sibling_mounts),
                events: Rc::clone(&self.events),
                children: Vec::new(),
            }),
            WidgetNode::component(PanicDuringBuild),
        ])
    }
}
