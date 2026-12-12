use std::collections::HashMap;

use ironside_types::WidgetId;

use crate::widget::Widget;

/// Snapshot of all instantiated `Widget`s managed by `Runtime`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetTree {
    root_id: WidgetId,
    nodes: HashMap<WidgetId, Widget>,
}

impl WidgetTree {
    /// Creates a `WidgetTree` from a root ID and its node map.
    pub fn new(root_id: WidgetId, nodes: HashMap<WidgetId, Widget>) -> Self {
        assert!(nodes.contains_key(&root_id), "root_id must exist in nodes");
        Self { root_id, nodes }
    }

    /// Returns the root `WidgetId`.
    pub fn root_id(&self) -> WidgetId {
        self.root_id
    }

    /// Returns a reference to the root `Widget`.
    pub fn root(&self) -> &Widget {
        self.nodes
            .get(&self.root_id)
            .expect("WidgetTree root_id must exist in nodes")
    }

    /// Looks up a `Widget` by `WidgetId`.
    pub fn get(&self, id: WidgetId) -> Option<&Widget> {
        self.nodes.get(&id)
    }

    /// Returns the total number of widgets in the tree.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Returns `true` if the tree contains no widgets.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Returns the depth of `id` in the tree (`0` for the root or an absent ID).
    pub fn depth(&self, mut id: WidgetId) -> usize {
        let mut depth = 0;
        while let Some(parent) = self.get(id).and_then(Widget::parent) {
            depth += 1;
            id = parent;
        }
        depth
    }

    /// Inserts or replaces a `Widget` node by its `WidgetId`.
    pub fn insert(&mut self, widget: Widget) {
        self.nodes.insert(widget.id(), widget);
    }

    /// Removes a non-root `Widget` from the tree by `WidgetId`.
    ///
    /// # Panics
    ///
    /// Panics if `id` is the root widget ID.
    pub fn remove(&mut self, id: WidgetId) -> Option<Widget> {
        assert_ne!(
            id, self.root_id,
            "cannot remove root widget from WidgetTree"
        );
        self.nodes.remove(&id)
    }
}
