use std::cmp::Reverse;

use ironside_core::rich_text::rich_text_plain;
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetChanges, WidgetKind, WidgetTree};

use crate::{WidgetMap, WidgetSet};

use super::tree::{LayoutTree, OverlayLayoutRoot};

impl LayoutTree {
    /// Rebuilds layout nodes, styles, and transparent `Component` aliases from `tree`, removing stale nodes.
    pub fn sync_widget_tree(&mut self, tree: &WidgetTree) {
        let mut active_concrete = WidgetSet::default();
        let mut new_aliases = WidgetMap::default();
        let mut postorder_concrete = Vec::new();
        let mut new_overlays = Vec::new();

        collect_widget_tree(
            tree,
            tree.root_id(),
            tree.len(),
            &mut active_concrete,
            &mut new_aliases,
            &mut postorder_concrete,
            &mut new_overlays,
        );

        for stale_id in self.node_ids() {
            if !active_concrete.contains(&stale_id) {
                self.remove_node(stale_id);
            }
        }

        self.clear_computed();
        self.transparent_aliases = new_aliases;
        self.overlay_roots = new_overlays;

        for widget_id in postorder_concrete {
            self.upsert_concrete_widget(tree, widget_id);
        }

        self.set_root(resolve_layout_target(tree, tree.root_id()));
    }

    /// Incrementally synchronizes `WidgetChanges` into the layout tree and removes unmounted nodes.
    ///
    /// Falls back to [`LayoutTree::sync_widget_tree`] when the layout tree is currently empty.
    pub fn sync_changes(&mut self, tree: &WidgetTree, changes: &WidgetChanges) {
        if self.is_empty() {
            self.sync_widget_tree(tree);
            return;
        }
        if changes.is_empty() {
            return;
        }
        let touches_overlay = changes
            .added
            .iter()
            .chain(changes.rebuilt.iter())
            .any(|&id| matches!(tree.get(id).map(Widget::kind), Some(WidgetKind::Overlay(_))))
            || self.overlay_roots.iter().any(|o| {
                changes.removed.contains(&o.widget_id)
                    || changes.rebuilt.contains(&o.widget_id)
                    || o.parent_id.is_some_and(|p| {
                        changes.removed.contains(&p) || changes.rebuilt.contains(&p)
                    })
            });
        if touches_overlay {
            self.sync_widget_tree(tree);
            return;
        }

        let mut wrappers_to_refresh = WidgetSet::default();
        let mut containers_to_refresh = WidgetSet::default();

        if !changes.removed.is_empty() {
            let mut surviving_orphaned_wrappers = Vec::new();
            for (&wrapper_id, &target_id) in &self.transparent_aliases {
                if !changes.removed.contains(&wrapper_id) && changes.removed.contains(&target_id) {
                    surviving_orphaned_wrappers.push(wrapper_id);
                }
            }

            for &removed_id in &changes.removed {
                self.remove_node(removed_id);
            }
            self.transparent_aliases.retain(|wrapper, target| {
                !changes.removed.contains(wrapper) && !changes.removed.contains(target)
            });

            for wrapper_id in surviving_orphaned_wrappers {
                wrappers_to_refresh.insert(wrapper_id);
                collect_ancestors_to_refresh(
                    tree,
                    wrapper_id,
                    &mut wrappers_to_refresh,
                    &mut containers_to_refresh,
                );
            }
        }

        for &id in changes.added.iter().chain(changes.rebuilt.iter()) {
            let Some(widget) = tree.get(id) else {
                continue;
            };

            match widget.kind() {
                WidgetKind::Empty => {
                    let was_concrete = self.contains_node(id);
                    let was_alias = self.transparent_aliases.remove(&id).is_some();
                    if was_concrete {
                        self.remove_node(id);
                    }
                    if was_concrete || was_alias {
                        collect_ancestors_to_refresh(
                            tree,
                            id,
                            &mut wrappers_to_refresh,
                            &mut containers_to_refresh,
                        );
                    }
                }
                WidgetKind::Component => {
                    if self.contains_node(id) {
                        self.remove_node(id);
                    }
                    wrappers_to_refresh.insert(id);
                    collect_ancestors_to_refresh(
                        tree,
                        id,
                        &mut wrappers_to_refresh,
                        &mut containers_to_refresh,
                    );
                }
                WidgetKind::Text(_)
                | WidgetKind::RichText(_)
                | WidgetKind::Placeholder { .. }
                | WidgetKind::Image { .. }
                | WidgetKind::VectorGraphic(_)
                | WidgetKind::Container => {
                    let was_concrete = self.contains_node(id);
                    let was_alias = self.transparent_aliases.remove(&id).is_some();

                    match widget.kind() {
                        WidgetKind::Text(content) => {
                            self.upsert_leaf(id, widget.style().cloned(), Some(content.clone()));
                        }
                        WidgetKind::RichText(spans) => {
                            self.upsert_leaf(
                                id,
                                widget.style().cloned(),
                                Some(rich_text_plain(spans)),
                            );
                        }
                        WidgetKind::Placeholder { .. }
                        | WidgetKind::Image { .. }
                        | WidgetKind::VectorGraphic(_) => {
                            self.upsert_leaf(id, widget.style().cloned(), None);
                        }
                        WidgetKind::Container => {
                            containers_to_refresh.insert(id);
                        }
                        _ => unreachable!(),
                    }

                    if !was_concrete
                        || was_alias
                        || self.node_parent(id) != nearest_concrete_ancestor(tree, id)
                    {
                        collect_ancestors_to_refresh(
                            tree,
                            id,
                            &mut wrappers_to_refresh,
                            &mut containers_to_refresh,
                        );
                    }
                }
                WidgetKind::Overlay(_) => {
                    self.sync_widget_tree(tree);
                    return;
                }
            }
        }

        for wrapper_id in wrappers_to_refresh {
            if matches!(
                tree.get(wrapper_id).map(Widget::kind),
                Some(WidgetKind::Component)
            ) {
                match resolve_layout_target(tree, wrapper_id) {
                    Some(target) => {
                        self.transparent_aliases.insert(wrapper_id, target);
                    }
                    None => {
                        self.transparent_aliases.remove(&wrapper_id);
                    }
                }
            } else {
                self.transparent_aliases.remove(&wrapper_id);
            }
        }

        let mut sorted_containers: Vec<WidgetId> = containers_to_refresh.into_iter().collect();
        sorted_containers.sort_by_key(|&id| Reverse(tree.depth(id)));
        for container_id in sorted_containers {
            self.upsert_concrete_widget(tree, container_id);
        }

        self.set_root(resolve_layout_target(tree, tree.root_id()));
    }

    fn upsert_concrete_widget(&mut self, tree: &WidgetTree, id: WidgetId) {
        let Some(widget) = tree.get(id) else {
            return;
        };
        let style = widget.style().cloned();
        match widget.kind() {
            WidgetKind::Text(content) => {
                self.upsert_leaf(id, style, Some(content.clone()));
            }
            WidgetKind::RichText(spans) => {
                self.upsert_leaf(id, style, Some(rich_text_plain(spans)));
            }
            WidgetKind::Placeholder { .. }
            | WidgetKind::Image { .. }
            | WidgetKind::VectorGraphic(_) => {
                self.upsert_leaf(id, style, None);
            }
            WidgetKind::Container | WidgetKind::Overlay(_) => {
                let children = resolve_layout_children(tree, widget);
                self.upsert_container(id, style, &children);
            }
            WidgetKind::Empty | WidgetKind::Component => {}
        }
    }
}

pub(crate) fn resolve_layout_target(tree: &WidgetTree, start_id: WidgetId) -> Option<WidgetId> {
    let mut current = start_id;
    let max_steps = tree.len();
    for _ in 0..=max_steps {
        let widget = tree.get(current)?;
        match widget.kind() {
            WidgetKind::Component => {
                current = *widget.children().first()?;
            }
            WidgetKind::Empty | WidgetKind::Overlay(_) => return None,
            WidgetKind::Container
            | WidgetKind::Text(_)
            | WidgetKind::RichText(_)
            | WidgetKind::Placeholder { .. }
            | WidgetKind::Image { .. }
            | WidgetKind::VectorGraphic(_) => {
                return Some(current);
            }
        }
    }
    None
}

fn resolve_layout_children(tree: &WidgetTree, widget: &Widget) -> Vec<WidgetId> {
    widget
        .children()
        .iter()
        .filter_map(|&child_id| resolve_layout_target(tree, child_id))
        .collect()
}

fn nearest_concrete_ancestor(tree: &WidgetTree, id: WidgetId) -> Option<WidgetId> {
    let mut current = tree.get(id)?.parent()?;
    let max_steps = tree.len();
    for _ in 0..=max_steps {
        let widget = tree.get(current)?;
        match widget.kind() {
            WidgetKind::Component => {
                current = widget.parent()?;
            }
            WidgetKind::Container
            | WidgetKind::Overlay(_)
            | WidgetKind::Text(_)
            | WidgetKind::RichText(_)
            | WidgetKind::Placeholder { .. }
            | WidgetKind::Image { .. }
            | WidgetKind::VectorGraphic(_) => {
                return Some(current);
            }
            WidgetKind::Empty => return None,
        }
    }
    None
}

fn collect_ancestors_to_refresh(
    tree: &WidgetTree,
    id: WidgetId,
    wrappers_to_refresh: &mut WidgetSet,
    containers_to_refresh: &mut WidgetSet,
) {
    let Some(mut current) = tree.get(id).and_then(Widget::parent) else {
        return;
    };
    let max_steps = tree.len();
    for _ in 0..=max_steps {
        let Some(widget) = tree.get(current) else {
            return;
        };
        match widget.kind() {
            WidgetKind::Component => {
                wrappers_to_refresh.insert(current);
                let Some(parent) = widget.parent() else {
                    return;
                };
                current = parent;
            }
            WidgetKind::Container | WidgetKind::Overlay(_) => {
                containers_to_refresh.insert(current);
                return;
            }
            _ => return,
        }
    }
}

fn collect_widget_tree(
    tree: &WidgetTree,
    id: WidgetId,
    remaining_steps: usize,
    active_concrete: &mut WidgetSet,
    aliases: &mut WidgetMap<WidgetId>,
    postorder_concrete: &mut Vec<WidgetId>,
    overlay_roots: &mut Vec<OverlayLayoutRoot>,
) {
    if remaining_steps == 0 {
        return;
    }
    let Some(widget) = tree.get(id) else {
        return;
    };

    match widget.kind() {
        WidgetKind::Empty => {}
        WidgetKind::Component => {
            if let Some(target) = resolve_layout_target(tree, id) {
                aliases.insert(id, target);
            }
            if let Some(&child_id) = widget.children().first() {
                collect_widget_tree(
                    tree,
                    child_id,
                    remaining_steps - 1,
                    active_concrete,
                    aliases,
                    postorder_concrete,
                    overlay_roots,
                );
            }
        }
        WidgetKind::Overlay(spec) => {
            if !active_concrete.insert(id) {
                return;
            }
            overlay_roots.push(OverlayLayoutRoot {
                widget_id: id,
                parent_id: widget.parent(),
                spec: spec.clone(),
            });
            for &child_id in widget.children() {
                collect_widget_tree(
                    tree,
                    child_id,
                    remaining_steps - 1,
                    active_concrete,
                    aliases,
                    postorder_concrete,
                    overlay_roots,
                );
            }
            postorder_concrete.push(id);
        }
        WidgetKind::Container => {
            if !active_concrete.insert(id) {
                return;
            }
            for &child_id in widget.children() {
                collect_widget_tree(
                    tree,
                    child_id,
                    remaining_steps - 1,
                    active_concrete,
                    aliases,
                    postorder_concrete,
                    overlay_roots,
                );
            }
            postorder_concrete.push(id);
        }
        WidgetKind::Text(_)
        | WidgetKind::RichText(_)
        | WidgetKind::Placeholder { .. }
        | WidgetKind::Image { .. }
        | WidgetKind::VectorGraphic(_) => {
            if active_concrete.insert(id) {
                postorder_concrete.push(id);
            }
        }
    }
}
