mod build;
mod leaf;
mod plan;

use std::any::TypeId;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use leaf::{build_leaf_widget, inline_kind_matches};
pub(crate) use plan::{BuiltComponent, MountedEntry, OuterMeta, RebuildPlan, ReconcilePlan};

use ironside_core::component::{Component, LocalStateStore, WidgetNode};
use ironside_core::types::{IdGenerator, WidgetId};
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
use ironside_reactivity::Scope;

use crate::{WidgetMap, WidgetSet};

use super::adapter::ReactiveAdapter;
use super::caret::CaretBlink;

// Builds into a staged ReconcilePlan so panics in Component::build() drop new subscriptions without mutating live Runtime state.
pub(crate) struct Reconciler<'a> {
    id_generator: &'a IdGenerator,
    adapter: &'a ReactiveAdapter,
    widget_tree: Option<&'a WidgetTree>,
    mounted: &'a WidgetMap<MountedEntry>,
    focused: Option<WidgetId>,
    caret: &'a CaretBlink,
}

impl<'a> Reconciler<'a> {
    pub(crate) fn new(
        id_generator: &'a IdGenerator,
        adapter: &'a ReactiveAdapter,
        widget_tree: Option<&'a WidgetTree>,
        mounted: &'a WidgetMap<MountedEntry>,
        focused: Option<WidgetId>,
        caret: &'a CaretBlink,
    ) -> Self {
        Self {
            id_generator,
            adapter,
            widget_tree,
            mounted,
            focused,
            caret,
        }
    }

    pub(crate) fn plan_mount(&self, root: Box<dyn Component>) -> (WidgetId, ReconcilePlan) {
        let mut plan = ReconcilePlan::new(false);
        let root_id = self.build_new_component(root, None, None, OuterMeta::default(), &mut plan);
        (root_id, plan)
    }

    pub(crate) fn plan_rebuild(&self, id: WidgetId) -> Option<RebuildPlan> {
        let entry = self.mounted.get(&id)?;
        let old_widget = self.widget_tree.and_then(|tree| tree.get(id));
        let parent = old_widget.and_then(Widget::parent);
        let outer = OuterMeta {
            style: entry.outer_style.clone(),
            semantic_key: old_widget.and_then(|w| w.semantic_key().cloned()),
            prefer_inner_key: true,
        };

        let (node, deps, parts) = self.run_build(
            id,
            entry.component.as_ref(),
            &entry.local_state,
            &entry.scope,
        );

        let mut plan = ReconcilePlan::new(true);
        self.reconcile_node(id, parent, node, outer, true, &mut plan);
        Some(RebuildPlan {
            deps,
            event_handlers: parts.event_handlers,
            capture_handlers: parts.capture_handlers,
            focusable: parts.focusable,
            tab_index: parts.tab_index,
            inert: parts.inert,
            plan,
        })
    }

    fn build_new_component(
        &self,
        component: Box<dyn Component>,
        key: Option<String>,
        parent: Option<WidgetId>,
        outer: OuterMeta,
        plan: &mut ReconcilePlan,
    ) -> WidgetId {
        let id = self.id_generator.next_widget_id();
        let local_state = Rc::new(LocalStateStore::new());
        let scope = Scope::new();
        let (node, deps, parts) = self.run_build(id, component.as_ref(), &local_state, &scope);
        let outer_style = outer.style.clone();
        self.instantiate_new_node(id, parent, node, outer, plan);
        plan.new_components.push(BuiltComponent {
            id,
            component,
            key,
            outer_style,
            deps,
            event_handlers: parts.event_handlers,
            capture_handlers: parts.capture_handlers,
            focusable: parts.focusable,
            tab_index: parts.tab_index,
            inert: parts.inert,
            local_state,
            scope: Some(scope),
        });
        id
    }

    fn instantiate_new_node(
        &self,
        id: WidgetId,
        parent: Option<WidgetId>,
        node: WidgetNode,
        outer: OuterMeta,
        plan: &mut ReconcilePlan,
    ) {
        if plan.track_added {
            plan.added_ids.insert(id);
        }
        let widget = match node {
            WidgetNode::Container {
                children,
                style,
                semantics,
                semantic_key,
            } => {
                let child_ids = self.instantiate_children(id, children, plan);
                let (merged_style, merged_key) = outer.merge(style, semantic_key);
                Widget::new(id, parent, WidgetKind::Container, child_ids)
                    .with_style(merged_style)
                    .with_semantics(semantics)
                    .with_semantic_key(merged_key)
            }
            WidgetNode::Overlay {
                spec,
                child,
                style,
                semantics,
                semantic_key,
            } => {
                let child_ids = self.instantiate_children(id, vec![*child], plan);
                let (merged_style, merged_key) = outer.merge(style, semantic_key);
                Widget::new(id, parent, WidgetKind::Overlay(spec), child_ids)
                    .with_style(merged_style)
                    .with_semantics(semantics)
                    .with_semantic_key(merged_key)
            }
            WidgetNode::Component {
                component,
                key,
                style,
                semantics,
                semantic_key,
            } => {
                let (forwarded_style, forwarded_key) = outer.merge(style, semantic_key);
                let child_meta = OuterMeta::outer(forwarded_style, forwarded_key.clone());
                let child_id = self.build_new_component(component, key, Some(id), child_meta, plan);
                Widget::new(id, parent, WidgetKind::Component, vec![child_id])
                    .with_semantics(semantics)
                    .with_semantic_key(forwarded_key)
            }
            leaf => build_leaf_widget(id, parent, leaf, outer),
        };
        plan.nodes.insert(id, widget);
    }

    fn instantiate_children(
        &self,
        parent_id: WidgetId,
        children: Vec<WidgetNode>,
        plan: &mut ReconcilePlan,
    ) -> Vec<WidgetId> {
        let mut child_ids = Vec::with_capacity(children.len());
        plan.nodes.reserve(children.len());
        for child in children {
            let child_id = match child {
                WidgetNode::Component {
                    component,
                    key,
                    style: child_style,
                    semantics: _,
                    semantic_key: child_key,
                } => self.build_new_component(
                    component,
                    key,
                    Some(parent_id),
                    OuterMeta::outer(child_style, child_key),
                    plan,
                ),
                inline => {
                    let child_id = self.id_generator.next_widget_id();
                    self.instantiate_new_node(
                        child_id,
                        Some(parent_id),
                        inline,
                        OuterMeta::default(),
                        plan,
                    );
                    child_id
                }
            };
            child_ids.push(child_id);
        }
        child_ids
    }

    fn reconcile_node(
        &self,
        id: WidgetId,
        parent: Option<WidgetId>,
        node: WidgetNode,
        outer: OuterMeta,
        is_component: bool,
        plan: &mut ReconcilePlan,
    ) {
        let old_widget = self.widget_tree.and_then(|tree| tree.get(id));
        let old_children: &[WidgetId] = old_widget.map(Widget::children).unwrap_or(&[]);

        let new_widget = match node {
            WidgetNode::Container {
                children,
                style,
                semantics,
                semantic_key,
            } => {
                let child_ids = self.reconcile_children(id, old_children, children, plan);
                let (merged_style, merged_key) = outer.merge(style, semantic_key);
                Widget::new(id, parent, WidgetKind::Container, child_ids)
                    .with_style(merged_style)
                    .with_semantics(semantics)
                    .with_semantic_key(merged_key)
            }
            WidgetNode::Overlay {
                spec,
                child,
                style,
                semantics,
                semantic_key,
            } => {
                let child_ids = self.reconcile_children(id, old_children, vec![*child], plan);
                let (merged_style, merged_key) = outer.merge(style, semantic_key);
                Widget::new(id, parent, WidgetKind::Overlay(spec), child_ids)
                    .with_style(merged_style)
                    .with_semantics(semantics)
                    .with_semantic_key(merged_key)
            }
            WidgetNode::Component {
                component,
                key,
                style,
                semantics,
                semantic_key,
            } => {
                let (forwarded_style, forwarded_key) = outer.merge(style, semantic_key);
                let wrapped = WidgetNode::Component {
                    component,
                    key,
                    style: forwarded_style,
                    semantics: None,
                    semantic_key: forwarded_key.clone(),
                };
                let child_ids = self.reconcile_children(id, old_children, vec![wrapped], plan);
                Widget::new(id, parent, WidgetKind::Component, child_ids)
                    .with_semantics(semantics)
                    .with_semantic_key(forwarded_key)
            }
            leaf => {
                plan.unclaimed_old_subtrees.extend_from_slice(old_children);
                build_leaf_widget(id, parent, leaf, outer)
            }
        };

        if is_component || old_widget != Some(&new_widget) {
            plan.rebuilt_ids.insert(id);
            plan.nodes.insert(id, new_widget);
        }
    }

    fn reconcile_children(
        &self,
        parent_id: WidgetId,
        old_children: &[WidgetId],
        new_children: Vec<WidgetNode>,
        plan: &mut ReconcilePlan,
    ) -> Vec<WidgetId> {
        let mut keyed_pool: HashMap<(String, TypeId), VecDeque<WidgetId>> = HashMap::new();
        let mut placeholder_pool: HashMap<String, VecDeque<WidgetId>> = HashMap::new();
        for &old_id in old_children {
            if let Some(entry) = self.mounted.get(&old_id) {
                if let Some(key) = &entry.key {
                    keyed_pool
                        .entry((key.clone(), entry.component.as_ref().type_id()))
                        .or_default()
                        .push_back(old_id);
                }
            } else if let Some(WidgetKind::Placeholder { key }) = self
                .widget_tree
                .and_then(|tree| tree.get(old_id))
                .map(Widget::kind)
            {
                placeholder_pool
                    .entry(key.clone())
                    .or_default()
                    .push_back(old_id);
            }
        }

        let mut claimed = WidgetSet::default();
        let mut result_ids = Vec::with_capacity(new_children.len());

        for (idx, child_node) in new_children.into_iter().enumerate() {
            let child_id = match child_node {
                WidgetNode::Component {
                    component,
                    key,
                    style: child_outer_style,
                    semantics: _,
                    semantic_key: child_semantic_key,
                } => {
                    let new_type = component.as_ref().type_id();
                    let matched_id = match &key {
                        Some(k) => keyed_pool
                            .get_mut(&(k.clone(), new_type))
                            .and_then(VecDeque::pop_front),
                        None => old_children.get(idx).copied().filter(|&old_id| {
                            !claimed.contains(&old_id)
                                && self.mounted.get(&old_id).is_some_and(|entry| {
                                    entry.key.is_none()
                                        && entry.component.as_ref().type_id() == new_type
                                })
                        }),
                    };

                    if let Some(old_id) = matched_id {
                        claimed.insert(old_id);
                        let old_entry = self
                            .mounted
                            .get(&old_id)
                            .expect("matched_id exists in mounted map");
                        let local_state = Rc::clone(&old_entry.local_state);
                        let (built_node, child_deps, parts) = self.run_build(
                            old_id,
                            component.as_ref(),
                            &local_state,
                            &old_entry.scope,
                        );
                        let outer = OuterMeta::outer(child_outer_style.clone(), child_semantic_key);
                        self.reconcile_node(old_id, Some(parent_id), built_node, outer, true, plan);
                        plan.updated_components.push(BuiltComponent {
                            id: old_id,
                            component,
                            key,
                            outer_style: child_outer_style,
                            deps: child_deps,
                            event_handlers: parts.event_handlers,
                            capture_handlers: parts.capture_handlers,
                            focusable: parts.focusable,
                            tab_index: parts.tab_index,
                            inert: parts.inert,
                            local_state,
                            scope: None,
                        });
                        old_id
                    } else {
                        let outer = OuterMeta::outer(child_outer_style, child_semantic_key);
                        self.build_new_component(component, key, Some(parent_id), outer, plan)
                    }
                }
                WidgetNode::Placeholder {
                    key,
                    style,
                    semantics,
                    semantic_key,
                } => {
                    let matched_id = placeholder_pool.get_mut(&key).and_then(VecDeque::pop_front);
                    let node = WidgetNode::Placeholder {
                        key,
                        style,
                        semantics,
                        semantic_key,
                    };
                    self.reconcile_or_instantiate(parent_id, matched_id, node, &mut claimed, plan)
                }
                inline => {
                    let matched_id = old_children.get(idx).copied().filter(|&old_id| {
                        !claimed.contains(&old_id)
                            && !self.mounted.contains_key(&old_id)
                            && self
                                .widget_tree
                                .and_then(|tree| tree.get(old_id))
                                .is_some_and(|w| inline_kind_matches(w.kind(), &inline))
                    });
                    self.reconcile_or_instantiate(parent_id, matched_id, inline, &mut claimed, plan)
                }
            };
            result_ids.push(child_id);
        }

        for &old_id in old_children {
            if !claimed.contains(&old_id) {
                plan.unclaimed_old_subtrees.push(old_id);
            }
        }

        result_ids
    }

    fn reconcile_or_instantiate(
        &self,
        parent_id: WidgetId,
        matched_id: Option<WidgetId>,
        node: WidgetNode,
        claimed: &mut WidgetSet,
        plan: &mut ReconcilePlan,
    ) -> WidgetId {
        if let Some(old_id) = matched_id {
            claimed.insert(old_id);
            self.reconcile_node(
                old_id,
                Some(parent_id),
                node,
                OuterMeta::default(),
                false,
                plan,
            );
            old_id
        } else {
            let new_id = self.id_generator.next_widget_id();
            self.instantiate_new_node(new_id, Some(parent_id), node, OuterMeta::default(), plan);
            new_id
        }
    }
}
