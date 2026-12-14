use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetChanges, WidgetKind, WidgetTree};

use super::tree::LayoutTree;

impl LayoutTree {
    /// 从 `WidgetTree` 全量同步布局节点结构、样式与透明 `Component` 映射，并清理所有过期节点。
    pub fn sync_widget_tree(&mut self, tree: &WidgetTree) {
        let mut active_concrete = HashSet::new();
        let mut new_aliases = HashMap::new();
        let mut postorder_concrete = Vec::new();

        collect_widget_tree(
            tree,
            tree.root_id(),
            tree.len(),
            &mut active_concrete,
            &mut new_aliases,
            &mut postorder_concrete,
        );

        for stale_id in self.node_ids() {
            if !active_concrete.contains(&stale_id) {
                self.remove_node(stale_id);
            }
        }

        self.clear_computed();
        self.transparent_aliases = new_aliases;

        for widget_id in postorder_concrete {
            self.upsert_concrete_widget(tree, widget_id);
        }

        self.set_root(resolve_layout_target(tree, tree.root_id()));
    }

    /// 根据 `Runtime` 产出的 `WidgetChanges` 增量同步节点增删与更新，并清理已卸载节点。
    ///
    /// 若当前 `LayoutTree` 为空（尚未初始化或此前全为 `Empty`），则自动回退至 `sync_widget_tree`。
    pub fn sync_changes(&mut self, tree: &WidgetTree, changes: &WidgetChanges) {
        if self.is_empty() {
            self.sync_widget_tree(tree);
            return;
        }
        if changes.is_empty() {
            return;
        }

        let mut wrappers_to_refresh = HashSet::new();
        let mut containers_to_refresh = HashSet::new();

        // 1. 彻底移除所有已卸载节点，同时识别失去布局目标但仍存活的透明包装节点。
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

        // 2. 处理新增与重建节点：先更新叶子节点，并记录需要刷新别名或有效子节点列表的祖先。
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
                WidgetKind::Text(_) | WidgetKind::Placeholder { .. } | WidgetKind::Container => {
                    let was_concrete = self.contains_node(id);
                    let was_alias = self.transparent_aliases.remove(&id).is_some();

                    match widget.kind() {
                        WidgetKind::Text(content) => {
                            self.upsert_leaf(id, widget.style().cloned(), Some(content.clone()));
                        }
                        WidgetKind::Placeholder { .. } => {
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
            }
        }

        // 3. 刷新受影响的透明 Component 包装别名。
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

        // 4. 按树深度自底向上刷新容器节点，确保子容器先于父容器落位，不产生临时占位节点。
        let mut sorted_containers: Vec<WidgetId> = containers_to_refresh.into_iter().collect();
        sorted_containers.sort_by_key(|&id| Reverse(tree.depth(id)));
        for container_id in sorted_containers {
            self.upsert_concrete_widget(tree, container_id);
        }

        // 5. 更新有效布局根节点。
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
            WidgetKind::Placeholder { .. } => {
                self.upsert_leaf(id, style, None);
            }
            WidgetKind::Container => {
                let children = resolve_layout_children(tree, widget);
                self.upsert_container(id, style, &children);
            }
            WidgetKind::Empty | WidgetKind::Component => {}
        }
    }
}

/// 沿 `WidgetKind::Component` 透明包装链解析出首个具体布局目标（`Empty` 返回 `None`）。
pub(crate) fn resolve_layout_target(tree: &WidgetTree, start_id: WidgetId) -> Option<WidgetId> {
    let mut current = start_id;
    let max_steps = tree.len();
    for _ in 0..=max_steps {
        let widget = tree.get(current)?;
        match widget.kind() {
            WidgetKind::Component => {
                current = *widget.children().first()?;
            }
            WidgetKind::Empty => return None,
            WidgetKind::Container | WidgetKind::Text(_) | WidgetKind::Placeholder { .. } => {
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
            WidgetKind::Container | WidgetKind::Text(_) | WidgetKind::Placeholder { .. } => {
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
    wrappers_to_refresh: &mut HashSet<WidgetId>,
    containers_to_refresh: &mut HashSet<WidgetId>,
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
            WidgetKind::Container => {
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
    active_concrete: &mut HashSet<WidgetId>,
    aliases: &mut HashMap<WidgetId, WidgetId>,
    postorder_concrete: &mut Vec<WidgetId>,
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
                );
            }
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
                );
            }
            postorder_concrete.push(id);
        }
        WidgetKind::Text(_) | WidgetKind::Placeholder { .. } => {
            if active_concrete.insert(id) {
                postorder_concrete.push(id);
            }
        }
    }
}
