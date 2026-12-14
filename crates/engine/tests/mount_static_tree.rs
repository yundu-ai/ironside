use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, VoidComponent, WidgetNode};
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_engine::runtime::Runtime;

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

#[test]
fn mount_single_text_component_and_query_widget_tree() {
    let mut rt = Runtime::new();
    assert!(rt.widget_tree().is_none());

    let seen_id = Rc::new(Cell::new(None));
    let root_id = rt.mount(StaticText {
        text: "hello ironside",
        seen_id: Rc::clone(&seen_id),
    });

    assert_eq!(seen_id.get(), Some(root_id));

    let tree = rt
        .widget_tree()
        .expect("widget tree should exist after mount");
    assert!(!tree.is_empty());
    assert_eq!(tree.len(), 1);
    assert_eq!(tree.root_id(), root_id);

    let root = tree.root();
    assert_eq!(root.id(), root_id);
    assert_eq!(root.parent(), None);
    assert_eq!(root.kind(), &WidgetKind::Text("hello ironside".into()));
    assert!(root.children().is_empty());

    assert_eq!(rt.get_widget(root_id), Some(root));
    assert_eq!(rt.get_widget(WidgetId::new(999_999)), None);
    assert_eq!(tree.get(WidgetId::new(999_999)), None);
}

#[test]
fn mount_void_component_produces_empty_widget() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(VoidComponent);

    let widget = rt.get_widget(root_id).expect("root widget should exist");
    assert_eq!(widget.id(), root_id);
    assert_eq!(widget.parent(), None);
    assert_eq!(widget.kind(), &WidgetKind::Empty);
    assert!(widget.children().is_empty());
}

#[test]
fn mount_placeholder_component_preserves_key() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(PlaceholderComponent { key: "header-slot" });

    let widget = rt.get_widget(root_id).expect("root widget should exist");
    assert_eq!(widget.id(), root_id);
    assert_eq!(widget.parent(), None);
    assert_eq!(
        widget.kind(),
        &WidgetKind::Placeholder {
            key: "header-slot".into(),
        }
    );
    assert!(widget.children().is_empty());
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

#[test]
fn mount_component_with_props_and_nested_children() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(Card {
        title: "Welcome".into(),
        body: "Body text".into(),
    });

    let tree = rt.widget_tree().expect("tree should exist");
    assert_eq!(tree.len(), 3);

    let root = tree.get(root_id).expect("root exists");
    assert_eq!(root.parent(), None);
    assert_eq!(root.kind(), &WidgetKind::Container);
    assert_eq!(root.children().len(), 2);

    let title_widget = tree.get(root.children()[0]).expect("title widget exists");
    assert_eq!(title_widget.parent(), Some(root_id));
    assert_eq!(title_widget.kind(), &WidgetKind::Text("Welcome".into()));
    assert!(title_widget.children().is_empty());

    let body_widget = tree.get(root.children()[1]).expect("body widget exists");
    assert_eq!(body_widget.parent(), Some(root_id));
    assert_eq!(body_widget.kind(), &WidgetKind::Text("Body text".into()));
    assert!(body_widget.children().is_empty());
}

#[test]
fn mount_direct_wrapper_component_creates_component_widget_node() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(DirectWrapper {
        inner_text: "wrapped".into(),
    });

    let tree = rt.widget_tree().expect("tree should exist");
    assert_eq!(tree.len(), 2);

    let wrapper = tree.get(root_id).expect("wrapper exists");
    assert_eq!(wrapper.parent(), None);
    assert_eq!(wrapper.kind(), &WidgetKind::Component);
    assert_eq!(wrapper.children().len(), 1);

    let inner_id = wrapper.children()[0];
    let inner = tree.get(inner_id).expect("inner exists");
    assert_eq!(inner.parent(), Some(root_id));
    assert_eq!(inner.kind(), &WidgetKind::Text("wrapped".into()));
    assert!(inner.children().is_empty());
}

#[test]
fn mount_multi_level_nested_components_preserves_full_hierarchy() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(DeepRoot);

    let tree = rt.widget_tree().expect("tree should exist");
    // DeepRoot(Container) -> DirectWrapper(Component) -> Label(Text)
    assert_eq!(tree.len(), 3);

    let level1 = tree.get(root_id).expect("level 1 exists");
    assert_eq!(level1.parent(), None);
    assert_eq!(level1.kind(), &WidgetKind::Container);
    assert_eq!(level1.children().len(), 1);

    let level2_id = level1.children()[0];
    let level2 = tree.get(level2_id).expect("level 2 exists");
    assert_eq!(level2.parent(), Some(root_id));
    assert_eq!(level2.kind(), &WidgetKind::Component);
    assert_eq!(level2.children().len(), 1);

    let level3_id = level2.children()[0];
    let level3 = tree.get(level3_id).expect("level 3 exists");
    assert_eq!(level3.parent(), Some(level2_id));
    assert_eq!(level3.kind(), &WidgetKind::Text("level-3".into()));
    assert!(level3.children().is_empty());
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

#[test]
fn all_widget_ids_are_unique_across_inline_and_keyed_components() {
    let mut rt = Runtime::new();
    let built_ids = Rc::new(RefCell::new(Vec::new()));

    let root_id = rt.mount(MixedTreeRoot {
        built_ids: Rc::clone(&built_ids),
    });

    let tree = rt.widget_tree().expect("tree should exist");
    // Root(1) + Empty(1) + inline Text(1) + Placeholder(1) + nested Container(1)
    // + keyed A(1) + keyed B(1) + component C(1) = 8 widgets
    assert_eq!(tree.len(), 8);

    let mut seen = HashSet::new();
    collect_all_ids(tree, root_id, &mut seen);
    assert_eq!(seen.len(), 8);

    // Every component's BuildContext::widget_id() must be unique and present in the tree.
    let recorded = built_ids.borrow();
    assert_eq!(recorded.len(), 4);
    let recorded_set: HashSet<WidgetId> = recorded.iter().copied().collect();
    assert_eq!(recorded_set.len(), 4);
    for id in &recorded_set {
        assert!(tree.get(*id).is_some());
    }

    // Verify keyed components mounted in order inside the nested inline container.
    let root = tree.get(root_id).expect("root exists");
    let nested_container = tree
        .get(root.children()[3])
        .expect("nested container exists");
    assert_eq!(nested_container.kind(), &WidgetKind::Container);
    assert_eq!(nested_container.children().len(), 2);
    assert_eq!(
        tree.get(nested_container.children()[0]).unwrap().kind(),
        &WidgetKind::Text("A".into())
    );
    assert_eq!(
        tree.get(nested_container.children()[1]).unwrap().kind(),
        &WidgetKind::Text("B".into())
    );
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

#[test]
fn on_mount_is_called_once_for_root_and_nested_non_send_components() {
    let mut rt = Runtime::new();
    let root_mounts = Rc::new(Cell::new(0));
    let child_a_mounts = Rc::new(Cell::new(0));
    let child_b_mounts = Rc::new(Cell::new(0));
    let events = Rc::new(RefCell::new(Vec::new()));

    rt.mount(LifecycleComponent {
        name: "root",
        mount_count: Rc::clone(&root_mounts),
        events: Rc::clone(&events),
        children: vec![
            ("child-a", Rc::clone(&child_a_mounts)),
            ("child-b", Rc::clone(&child_b_mounts)),
        ],
    });

    assert_eq!(root_mounts.get(), 1);
    assert_eq!(child_a_mounts.get(), 1);
    assert_eq!(child_b_mounts.get(), 1);
    assert_eq!(events.borrow().len(), 3);
}

#[test]
fn multiple_runtimes_are_independent() {
    let mut rt1 = Runtime::new();
    let mut rt2 = Runtime::new();

    let id1 = rt1.mount(Label {
        text: "runtime-1".into(),
    });
    let id2 = rt2.mount(Card {
        title: "runtime-2-title".into(),
        body: "runtime-2-body".into(),
    });

    assert_eq!(rt1.widget_tree().unwrap().len(), 1);
    assert_eq!(
        rt1.get_widget(id1).unwrap().kind(),
        &WidgetKind::Text("runtime-1".into())
    );

    assert_eq!(rt2.widget_tree().unwrap().len(), 3);
    assert_eq!(rt2.get_widget(id2).unwrap().kind(), &WidgetKind::Container);
}

#[test]
fn remounting_unmounts_previous_tree_and_replaces_it_cleanly() {
    let mut rt = Runtime::new();
    let events = Rc::new(RefCell::new(Vec::new()));
    let old_root_mounts = Rc::new(Cell::new(0));
    let old_child_mounts = Rc::new(Cell::new(0));

    let old_root_id = rt.mount(LifecycleComponent {
        name: "old-root",
        mount_count: Rc::clone(&old_root_mounts),
        events: Rc::clone(&events),
        children: vec![("old-child", Rc::clone(&old_child_mounts))],
    });
    let old_child_id = rt.get_widget(old_root_id).unwrap().children()[0];

    let new_root_mounts = Rc::new(Cell::new(0));
    let new_root_id = rt.mount(LifecycleComponent {
        name: "new-root",
        mount_count: Rc::clone(&new_root_mounts),
        events: Rc::clone(&events),
        children: Vec::new(),
    });

    assert_ne!(new_root_id, old_root_id);
    assert_eq!(rt.get_widget(old_root_id), None);
    assert_eq!(rt.get_widget(old_child_id), None);

    let tree = rt.widget_tree().expect("new tree exists");
    assert_eq!(tree.len(), 1);
    assert_eq!(tree.root_id(), new_root_id);
    assert_eq!(tree.root().kind(), &WidgetKind::Text("new-root".into()));
    assert_eq!(new_root_mounts.get(), 1);

    let recorded = events.borrow();
    assert!(recorded.contains(&"unmount:old-child".to_string()));
    assert!(recorded.contains(&"unmount:old-root".to_string()));
    assert_eq!(
        recorded
            .iter()
            .filter(|e| *e == "unmount:old-child")
            .count(),
        1
    );
    assert_eq!(
        recorded.iter().filter(|e| *e == "unmount:old-root").count(),
        1
    );
    assert_eq!(recorded.last().map(String::as_str), Some("mount:new-root"));
}

struct PanicDuringBuild;

impl Component for PanicDuringBuild {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        panic!("build failed");
    }
}

struct PartialPanicRoot {
    sibling_mounts: Rc<Cell<usize>>,
    events: Rc<RefCell<Vec<String>>>,
}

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

#[test]
fn mount_panic_during_build_does_not_fire_on_mount_or_commit_partial_tree() {
    let mut rt = Runtime::new();
    let sibling_mounts = Rc::new(Cell::new(0));
    let events = Rc::new(RefCell::new(Vec::new()));

    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.mount(PartialPanicRoot {
            sibling_mounts: Rc::clone(&sibling_mounts),
            events: Rc::clone(&events),
        });
    }));

    assert!(res.is_err());
    assert!(rt.widget_tree().is_none());
    assert_eq!(sibling_mounts.get(), 0);
    assert!(events.borrow().is_empty());

    // Subsequent mount still succeeds cleanly without stale unmount hooks.
    let recovery_mounts = Rc::new(Cell::new(0));
    let root_id = rt.mount(LifecycleComponent {
        name: "recovered",
        mount_count: Rc::clone(&recovery_mounts),
        events: Rc::clone(&events),
        children: Vec::new(),
    });
    assert_eq!(rt.widget_tree().unwrap().root_id(), root_id);
    assert_eq!(recovery_mounts.get(), 1);
    assert_eq!(*events.borrow(), vec!["mount:recovered".to_string()]);
}
