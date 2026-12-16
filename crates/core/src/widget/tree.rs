use std::collections::HashMap;

use crate::types::WidgetId;

use super::widget::Widget;

/// Snapshot of all instantiated `Widget`s managed by `Runtime`.
#[derive(Debug, Clone, PartialEq)]
pub struct WidgetTree {
    root_id: WidgetId,
    nodes: HashMap<WidgetId, Widget>,
}

impl WidgetTree {
    pub fn new(root_id: WidgetId, nodes: HashMap<WidgetId, Widget>) -> Self {
        assert!(nodes.contains_key(&root_id), "root_id must exist in nodes");
        Self { root_id, nodes }
    }

    pub fn root_id(&self) -> WidgetId {
        self.root_id
    }

    pub fn root(&self) -> &Widget {
        self.nodes
            .get(&self.root_id)
            .expect("WidgetTree root_id must exist in nodes")
    }

    pub fn get(&self, id: WidgetId) -> Option<&Widget> {
        self.nodes.get(&id)
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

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
