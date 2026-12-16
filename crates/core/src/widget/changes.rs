use std::collections::HashSet;

use crate::types::WidgetId;

/// Disjoint sets of `WidgetId`s added, removed, or rebuilt during a `Runtime::update` pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WidgetChanges {
    pub added: HashSet<WidgetId>,
    /// Widgets removed in this update, including descendants unmounted with a removed parent.
    pub removed: HashSet<WidgetId>,
    pub rebuilt: HashSet<WidgetId>,
}

impl WidgetChanges {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.rebuilt.is_empty()
    }

    /// Merges a rebuild delta while keeping `added`, `removed`, and `rebuilt` pairwise disjoint.
    pub fn merge(
        &mut self,
        added: impl IntoIterator<Item = WidgetId>,
        removed: impl IntoIterator<Item = WidgetId>,
        rebuilt: impl IntoIterator<Item = WidgetId>,
    ) {
        for id in added {
            self.removed.remove(&id);
            self.rebuilt.remove(&id);
            self.added.insert(id);
        }
        for id in removed {
            self.rebuilt.remove(&id);
            if !self.added.remove(&id) {
                self.removed.insert(id);
            }
        }
        for id in rebuilt {
            if !self.added.contains(&id) && !self.removed.contains(&id) {
                self.rebuilt.insert(id);
            }
        }
    }
}
