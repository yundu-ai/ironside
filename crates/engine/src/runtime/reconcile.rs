use std::any::TypeId;
use std::collections::{HashMap, HashSet, VecDeque};

use ironside_core::component::{BuildContext, Component, EventHandler, WidgetNode};
use ironside_core::style::Style;
use ironside_core::types::{IdGenerator, WidgetId};
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};

use crate::{WidgetMap, WidgetSet};

use super::adapter::{ReactiveAdapter, TrackedDependencies};

pub(crate) struct MountedEntry {
    pub(crate) component: Box<dyn Component>,
    pub(crate) key: Option<String>,
    pub(crate) outer_style: Option<Style>,
    pub(crate) event_handlers: Vec<EventHandler>,
    pub(crate) focusable: bool,
}

pub(crate) struct BuiltComponent {
    pub(crate) id: WidgetId,
    pub(crate) component: Box<dyn Component>,
    pub(crate) key: Option<String>,
    pub(crate) outer_style: Option<Style>,
    pub(crate) deps: TrackedDependencies,
    pub(crate) event_handlers: Vec<EventHandler>,
    pub(crate) focusable: bool,
}

pub(crate) struct RebuildPlan {
    pub(crate) deps: TrackedDependencies,
    pub(crate) event_handlers: Vec<EventHandler>,
    pub(crate) focusable: bool,
    pub(crate) plan: ReconcilePlan,
}

pub(crate) struct ReconcilePlan {
    pub(crate) nodes: HashMap<WidgetId, Widget>,
    pub(crate) updated_components: Vec<BuiltComponent>,
    pub(crate) new_components: Vec<BuiltComponent>,
    pub(crate) unclaimed_old_subtrees: Vec<WidgetId>,
    pub(crate) rebuilt_ids: HashSet<WidgetId>,
    pub(crate) added_ids: HashSet<WidgetId>,
    track_added: bool,
}

impl ReconcilePlan {
    fn new(track_added: bool) -> Self {
        Self {
            nodes: HashMap::new(),
            updated_components: Vec::new(),
            new_components: Vec::new(),
            unclaimed_old_subtrees: Vec::new(),
            rebuilt_ids: HashSet::new(),
            added_ids: HashSet::new(),
            track_added,
        }
    }
}

// Builds into a staged ReconcilePlan so panics in Component::build() drop new subscriptions without mutating live Runtime state.
pub(crate) struct Reconciler<'a> {
    id_generator: &'a IdGenerator,
    adapter: &'a ReactiveAdapter,
    widget_tree: Option<&'a WidgetTree>,
    mounted: &'a WidgetMap<MountedEntry>,
}

impl<'a> Reconciler<'a> {
    pub(crate) fn new(
        id_generator: &'a IdGenerator,
        adapter: &'a ReactiveAdapter,
        widget_tree: Option<&'a WidgetTree>,
        mounted: &'a WidgetMap<MountedEntry>,
    ) -> Self {
        Self {
            id_generator,
            adapter,
            widget_tree,
            mounted,
        }
    }

    pub(crate) fn plan_mount(&self, root: Box<dyn Component>) -> (WidgetId, ReconcilePlan) {
        let mut plan = ReconcilePlan::new(false);
        let root_id = self.build_new_component(root, None, None, None, &mut plan);
        (root_id, plan)
    }

    fn run_build(
        &self,
        id: WidgetId,
        component: &dyn Component,
    ) -> (WidgetNode, TrackedDependencies, Vec<EventHandler>, bool) {
        let mut ctx = BuildContext::new(id);
        let (node, deps) = self.adapter.track_build(id, || component.build(&mut ctx));
        let (event_handlers, focusable) = ctx.into_parts();
        (node, deps, event_handlers, focusable)
    }

    pub(crate) fn plan_rebuild(&self, id: WidgetId) -> Option<RebuildPlan> {
        let entry = self.mounted.get(&id)?;
        let parent = self
            .widget_tree
            .and_then(|tree| tree.get(id))
            .and_then(Widget::parent);

        let (node, deps, event_handlers, focusable) = self.run_build(id, entry.component.as_ref());

        let mut plan = ReconcilePlan::new(true);
        self.reconcile_node(id, parent, node, entry.outer_style.clone(), true, &mut plan);
        Some(RebuildPlan {
            deps,
            event_handlers,
            focusable,
            plan,
        })
    }

    fn build_new_component(
        &self,
        component: Box<dyn Component>,
        key: Option<String>,
        parent: Option<WidgetId>,
        outer_style: Option<Style>,
        plan: &mut ReconcilePlan,
    ) -> WidgetId {
        let id = self.id_generator.next_widget_id();
        let (node, deps, event_handlers, focusable) = self.run_build(id, component.as_ref());
        self.instantiate_new_node(id, parent, node, outer_style.clone(), plan);
        plan.new_components.push(BuiltComponent {
            id,
            component,
            key,
            outer_style,
            deps,
            event_handlers,
            focusable,
        });
        id
    }

    fn instantiate_new_node(
        &self,
        id: WidgetId,
        parent: Option<WidgetId>,
        node: WidgetNode,
        outer_style: Option<Style>,
        plan: &mut ReconcilePlan,
    ) {
        if plan.track_added {
            plan.added_ids.insert(id);
        }
        match node {
            WidgetNode::Empty => {
                plan.nodes
                    .insert(id, Widget::new(id, parent, WidgetKind::Empty, Vec::new()));
            }
            WidgetNode::Text { text, style } => {
                plan.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Text(text), Vec::new())
                        .with_style(merge_styles(style, outer_style)),
                );
            }
            WidgetNode::Placeholder { key, style } => {
                plan.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Placeholder { key }, Vec::new())
                        .with_style(merge_styles(style, outer_style)),
                );
            }
            WidgetNode::Image {
                image_id,
                alt_text,
                style,
            } => {
                plan.nodes.insert(
                    id,
                    Widget::new(
                        id,
                        parent,
                        WidgetKind::Image { image_id, alt_text },
                        Vec::new(),
                    )
                    .with_style(merge_styles(style, outer_style)),
                );
            }
            WidgetNode::VectorGraphic { data, style } => {
                plan.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::VectorGraphic(data), Vec::new())
                        .with_style(merge_styles(style, outer_style)),
                );
            }
            WidgetNode::Container { children, style } => {
                let mut child_ids = Vec::with_capacity(children.len());
                plan.nodes.reserve(children.len());
                for child in children {
                    let child_id = match child {
                        WidgetNode::Component {
                            component,
                            key,
                            style: child_style,
                        } => self.build_new_component(component, key, Some(id), child_style, plan),
                        inline => {
                            let child_id = self.id_generator.next_widget_id();
                            self.instantiate_new_node(child_id, Some(id), inline, None, plan);
                            child_id
                        }
                    };
                    child_ids.push(child_id);
                }
                plan.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Container, child_ids)
                        .with_style(merge_styles(style, outer_style)),
                );
            }
            WidgetNode::Component {
                component,
                key,
                style,
            } => {
                let forwarded_style = merge_styles(style, outer_style);
                let child_id =
                    self.build_new_component(component, key, Some(id), forwarded_style, plan);
                plan.nodes.insert(
                    id,
                    Widget::new(id, parent, WidgetKind::Component, vec![child_id]),
                );
            }
        }
    }

    fn reconcile_node(
        &self,
        id: WidgetId,
        parent: Option<WidgetId>,
        node: WidgetNode,
        outer_style: Option<Style>,
        is_component: bool,
        plan: &mut ReconcilePlan,
    ) {
        let old_widget = self.widget_tree.and_then(|tree| tree.get(id));
        let old_children: &[WidgetId] = old_widget.map(Widget::children).unwrap_or(&[]);

        let new_widget = match node {
            WidgetNode::Empty => {
                plan.unclaimed_old_subtrees.extend_from_slice(old_children);
                Widget::new(id, parent, WidgetKind::Empty, Vec::new())
            }
            WidgetNode::Text { text, style } => {
                plan.unclaimed_old_subtrees.extend_from_slice(old_children);
                Widget::new(id, parent, WidgetKind::Text(text), Vec::new())
                    .with_style(merge_styles(style, outer_style))
            }
            WidgetNode::Placeholder { key, style } => {
                plan.unclaimed_old_subtrees.extend_from_slice(old_children);
                Widget::new(id, parent, WidgetKind::Placeholder { key }, Vec::new())
                    .with_style(merge_styles(style, outer_style))
            }
            WidgetNode::Image {
                image_id,
                alt_text,
                style,
            } => {
                plan.unclaimed_old_subtrees.extend_from_slice(old_children);
                Widget::new(
                    id,
                    parent,
                    WidgetKind::Image { image_id, alt_text },
                    Vec::new(),
                )
                .with_style(merge_styles(style, outer_style))
            }
            WidgetNode::VectorGraphic { data, style } => {
                plan.unclaimed_old_subtrees.extend_from_slice(old_children);
                Widget::new(id, parent, WidgetKind::VectorGraphic(data), Vec::new())
                    .with_style(merge_styles(style, outer_style))
            }
            WidgetNode::Container { children, style } => {
                let child_ids = self.reconcile_children(id, old_children, children, plan);
                Widget::new(id, parent, WidgetKind::Container, child_ids)
                    .with_style(merge_styles(style, outer_style))
            }
            WidgetNode::Component {
                component,
                key,
                style,
            } => {
                let forwarded_style = merge_styles(style, outer_style);
                let child_ids = self.reconcile_children(
                    id,
                    old_children,
                    vec![WidgetNode::Component {
                        component,
                        key,
                        style: forwarded_style,
                    }],
                    plan,
                );
                Widget::new(id, parent, WidgetKind::Component, child_ids)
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
                        let (built_node, child_deps, event_handlers, focusable) =
                            self.run_build(old_id, component.as_ref());
                        self.reconcile_node(
                            old_id,
                            Some(parent_id),
                            built_node,
                            child_outer_style.clone(),
                            true,
                            plan,
                        );
                        plan.updated_components.push(BuiltComponent {
                            id: old_id,
                            component,
                            key,
                            outer_style: child_outer_style,
                            deps: child_deps,
                            event_handlers,
                            focusable,
                        });
                        old_id
                    } else {
                        self.build_new_component(
                            component,
                            key,
                            Some(parent_id),
                            child_outer_style,
                            plan,
                        )
                    }
                }
                WidgetNode::Placeholder { key, style } => {
                    let matched_id = placeholder_pool.get_mut(&key).and_then(VecDeque::pop_front);
                    if let Some(old_id) = matched_id {
                        claimed.insert(old_id);
                        self.reconcile_node(
                            old_id,
                            Some(parent_id),
                            WidgetNode::Placeholder { key, style },
                            None,
                            false,
                            plan,
                        );
                        old_id
                    } else {
                        let new_id = self.id_generator.next_widget_id();
                        self.instantiate_new_node(
                            new_id,
                            Some(parent_id),
                            WidgetNode::Placeholder { key, style },
                            None,
                            plan,
                        );
                        new_id
                    }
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

                    if let Some(old_id) = matched_id {
                        claimed.insert(old_id);
                        self.reconcile_node(old_id, Some(parent_id), inline, None, false, plan);
                        old_id
                    } else {
                        let new_id = self.id_generator.next_widget_id();
                        self.instantiate_new_node(new_id, Some(parent_id), inline, None, plan);
                        new_id
                    }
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
}

fn merge_styles(base: Option<Style>, override_style: Option<Style>) -> Option<Style> {
    match (base, override_style) {
        (Some(base), Some(override_style)) => Some(base.merge(&override_style)),
        (Some(base), None) => Some(base),
        (None, Some(override_style)) => Some(override_style),
        (None, None) => None,
    }
}

fn inline_kind_matches(old_kind: &WidgetKind, new_node: &WidgetNode) -> bool {
    matches!(
        (old_kind, new_node),
        (WidgetKind::Empty, WidgetNode::Empty)
            | (WidgetKind::Text(_), WidgetNode::Text { .. })
            | (WidgetKind::Image { .. }, WidgetNode::Image { .. })
            | (
                WidgetKind::VectorGraphic(_),
                WidgetNode::VectorGraphic { .. }
            )
            | (WidgetKind::Container, WidgetNode::Container { .. })
    )
}
