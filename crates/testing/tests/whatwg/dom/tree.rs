//! WHATWG DOM §1.1 Trees, §4.2 Node tree invariants, and §4.2.3 Mutation algorithms
//! exercised against `ironside_core::widget::WidgetTree` and `ironside_engine::runtime::Runtime`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{Signal, signal};

fn build_chain_tree(depth: usize) -> (WidgetTree, Vec<WidgetId>) {
    let ids: Vec<WidgetId> = (1..=depth).map(|i| WidgetId::new(i as u64)).collect();
    let mut nodes = HashMap::new();
    for (idx, &id) in ids.iter().enumerate() {
        let parent = idx.checked_sub(1).map(|p| ids[p]);
        let children = if idx + 1 < ids.len() {
            vec![ids[idx + 1]]
        } else {
            vec![]
        };
        let kind = if children.is_empty() {
            WidgetKind::Text(format!("leaf-{idx}"))
        } else {
            WidgetKind::Container
        };
        nodes.insert(id, Widget::new(id, parent, kind, children));
    }
    (WidgetTree::new(ids[0], nodes), ids)
}

fn build_fanout_tree(child_count: usize) -> (WidgetTree, WidgetId, Vec<WidgetId>) {
    let root_id = WidgetId::new(1);
    let children: Vec<WidgetId> = (0..child_count)
        .map(|i| WidgetId::new((i + 2) as u64))
        .collect();
    let mut nodes = HashMap::new();
    nodes.insert(
        root_id,
        Widget::new(root_id, None, WidgetKind::Container, children.clone()),
    );
    for (i, &cid) in children.iter().enumerate() {
        nodes.insert(
            cid,
            Widget::new(
                cid,
                Some(root_id),
                WidgetKind::Text(format!("c{i}")),
                vec![],
            ),
        );
    }
    (WidgetTree::new(root_id, nodes), root_id, children)
}

fn assert_tree_invariants(tree: &WidgetTree, all_ids: &[WidgetId]) {
    assert!(!tree.is_empty());
    assert_eq!(tree.len(), all_ids.len());
    assert_eq!(tree.root().parent(), None);
    assert_eq!(tree.depth(tree.root_id()), 0);

    for &id in all_ids {
        let mut seen = HashSet::new();
        let mut cur = Some(id);
        let mut hops = 0usize;
        while let Some(nid) = cur {
            assert!(seen.insert(nid), "cycle detected at {nid:?}");
            let w = tree.get(nid).expect("node must exist in tree");
            if let Some(pid) = w.parent() {
                let parent = tree.get(pid).expect("parent must exist in tree");
                assert!(
                    parent.children().contains(&nid),
                    "parent {pid:?} missing child {nid:?}"
                );
                hops += 1;
            } else {
                assert_eq!(nid, tree.root_id(), "only root may lack a parent");
            }
            cur = w.parent();
        }
        assert_eq!(tree.depth(id), hops);
    }
}

/// WHATWG DOM §1.1 Trees & §4.2 Node tree:
/// Single root with no parent, consistent parent-child links, finite acyclic ancestry,
/// and exact `depth()` across single-node, deep-chain, and wide-fanout trees.
#[test]
fn dom_tree_invariants_table_driven_topologies() {
    for depth in [1usize, 2, 5, 12] {
        let (tree, ids) = build_chain_tree(depth);
        assert_tree_invariants(&tree, &ids);
        for (expected_depth, &id) in ids.iter().enumerate() {
            assert_eq!(tree.depth(id), expected_depth);
        }
        // Absent WidgetId yields depth 0 and None on lookup.
        let absent = WidgetId::new(999_999);
        assert!(tree.get(absent).is_none());
        assert_eq!(tree.depth(absent), 0);
    }

    for fanout in [0usize, 1, 4, 16] {
        let (tree, root_id, children) = build_fanout_tree(fanout);
        let mut all = vec![root_id];
        all.extend_from_slice(&children);
        assert_tree_invariants(&tree, &all);
        assert_eq!(tree.root().children().len(), fanout);
        for &cid in &children {
            assert_eq!(tree.depth(cid), 1);
        }
    }
}

/// WHATWG DOM §4.2.3 Mutation algorithms:
/// Inserting and removing non-root nodes updates `WidgetTree`; removing root panics.
#[test]
fn dom_tree_insert_remove_and_root_protection() {
    let (mut tree, ids) = build_chain_tree(4);
    let root_id = ids[0];
    let leaf_id = ids[3];

    let removed = tree.remove(leaf_id);
    assert!(removed.is_some());
    assert!(tree.get(leaf_id).is_none());
    assert_eq!(tree.len(), 3);
    // Removing an already-removed node returns None.
    assert!(tree.remove(leaf_id).is_none());

    // Re-inserting a new node under root restores lookup and depth.
    let extra_id = WidgetId::new(42);
    tree.insert(Widget::new(
        extra_id,
        Some(root_id),
        WidgetKind::Text("extra".into()),
        vec![],
    ));
    assert_eq!(tree.len(), 4);
    assert_eq!(tree.depth(extra_id), 1);

    // Root cannot be removed from WidgetTree.
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = tree.remove(root_id);
    }));
    assert!(res.is_err(), "removing root widget must panic");
}

struct TrackedLeaf {
    label: &'static str,
    lifecycle: Rc<RefCell<Vec<String>>>,
}

impl Component for TrackedLeaf {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let counter = ctx.use_state("builds", || Rc::new(RefCell::new(0usize)));
        *counter.borrow_mut() += 1;
        WidgetNode::text(self.label).semantics(
            WidgetSemantics::new(
                SemanticKey::new(format!("dom/{}", self.label)).unwrap(),
                SemanticRole::Text,
            )
            .with_label(self.label),
        )
    }

    fn on_mount(&mut self) {
        self.lifecycle
            .borrow_mut()
            .push(format!("mount:{}", self.label));
    }

    fn on_unmount(&mut self) {
        self.lifecycle
            .borrow_mut()
            .push(format!("unmount:{}", self.label));
    }
}

struct DynamicBranch {
    items: Signal<Vec<&'static str>>,
    lifecycle: Rc<RefCell<Vec<String>>>,
}

impl Component for DynamicBranch {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let children = self
            .items
            .get()
            .into_iter()
            .map(|label| {
                WidgetNode::keyed_component(
                    label,
                    TrackedLeaf {
                        label,
                        lifecycle: self.lifecycle.clone(),
                    },
                )
            })
            .collect();
        WidgetNode::container(children)
    }

    fn on_mount(&mut self) {
        self.lifecycle.borrow_mut().push("mount:root".into());
    }

    fn on_unmount(&mut self) {
        self.lifecycle.borrow_mut().push("unmount:root".into());
    }
}

/// WHATWG DOM §4.2.3 Mutation & lifecycle order via Ironside `Runtime` reconciliation:
/// Verifies post-order `on_mount` (children before parent), keyed reconciliation,
/// `WidgetChanges` notifications (added/rebuilt/removed), and post-order `on_unmount`
/// on subtree detachment and root unmount.
#[test]
fn dom_runtime_mutation_reconciliation_changes_and_lifecycle_order() {
    let items = signal(vec!["alpha", "beta"]);
    let lifecycle = Rc::new(RefCell::new(Vec::<String>::new()));
    let change_log = Rc::new(RefCell::new(Vec::<(usize, usize, usize)>::new()));

    let mut rt = Runtime::new();
    let cl = change_log.clone();
    let _sub = rt.subscribe_changes(move |c| {
        cl.borrow_mut()
            .push((c.added.len(), c.rebuilt.len(), c.removed.len()));
    });

    let root_id = rt.mount(DynamicBranch {
        items,
        lifecycle: lifecycle.clone(),
    });
    assert_eq!(
        *lifecycle.borrow(),
        vec!["mount:alpha", "mount:beta", "mount:root"]
    );
    let tree = rt.widget_tree().expect("mounted tree");
    assert_eq!(tree.root_id(), root_id);
    assert_eq!(tree.root().children().len(), 2);

    // Append one child and remove "alpha" -> keyed "beta" stays mounted without remounting.
    lifecycle.borrow_mut().clear();
    items.set(vec!["beta", "gamma"]);
    rt.update();

    assert_eq!(*lifecycle.borrow(), vec!["unmount:alpha", "mount:gamma"]);
    assert_eq!(change_log.borrow().len(), 1);
    let (added, rebuilt, removed) = change_log.borrow()[0];
    assert!(added >= 1, "expected added widgets, got {added}");
    assert!(rebuilt >= 1, "expected rebuilt root, got {rebuilt}");
    assert!(removed >= 1, "expected removed widgets, got {removed}");

    // Unmounting root runs post-order on_unmount (children before root).
    lifecycle.borrow_mut().clear();
    rt.unmount();
    assert!(rt.widget_tree().is_none());
    let unmounts = lifecycle.borrow().clone();
    assert_eq!(unmounts.last().map(String::as_str), Some("unmount:root"));
    assert!(unmounts.iter().any(|s| s == "unmount:beta"));
    assert!(unmounts.iter().any(|s| s == "unmount:gamma"));
}

struct StatefulChild {
    tick: Signal<u32>,
    seen_ids: Rc<RefCell<Vec<usize>>>,
}

impl Component for StatefulChild {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let _ = self.tick.get();
        let state = ctx.use_state("visit_count", || Rc::new(RefCell::new(0usize)));
        *state.borrow_mut() += 1;
        self.seen_ids.borrow_mut().push(*state.borrow());
        WidgetNode::text("stateful")
    }
}

/// WHATWG DOM §4.2 Node identity preservation:
/// Rebuilding a dirty component preserves its `WidgetId` and `BuildContext::use_state` slot.
#[test]
fn dom_runtime_preserves_widget_identity_and_local_state_across_updates() {
    let tick = signal(0_u32);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let mut rt = Runtime::new();
    let root_id = rt.mount(StatefulChild {
        tick,
        seen_ids: seen.clone(),
    });

    for next in 1..=4 {
        tick.set(next);
        rt.update();
        assert_eq!(rt.widget_tree().unwrap().root_id(), root_id);
    }
    assert_eq!(*seen.borrow(), vec![1, 2, 3, 4, 5]);
}
