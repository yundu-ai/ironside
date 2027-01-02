//! Standalone `WidgetTree` to `SemanticTree` projection for zero-boilerplate accessibility.

use std::collections::BTreeMap;

use ironside_core::geometry::Rect;
use ironside_core::semantic::{
    NodeId, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
};
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;

pub(super) struct StandaloneProjection {
    pub(super) tree: SemanticTree,
    pub(super) bounds: BTreeMap<SemanticKey, Rect<f32>>,
    pub(super) key_to_widget: BTreeMap<SemanticKey, WidgetId>,
    pub(super) focused_key: Option<SemanticKey>,
}

struct ProjectionContext<'a> {
    tree: &'a WidgetTree,
    runtime: &'a Runtime,
    layout: &'a LayoutTree,
    focused_id: Option<WidgetId>,
    builder: SemanticTreeBuilder,
    bounds: BTreeMap<SemanticKey, Rect<f32>>,
    key_to_widget: BTreeMap<SemanticKey, WidgetId>,
    focused_key: Option<SemanticKey>,
    synth_button_idx: usize,
    synth_text_idx: usize,
}

impl<'a> ProjectionContext<'a> {
    fn resolve_rect(&self, id: WidgetId) -> Option<Rect<f32>> {
        if let Some(g) = self.layout.geometry(id)
            && (g.rect.width > 0.0 || g.rect.height > 0.0)
        {
            return Some(g.rect);
        }
        let widget = self.tree.get(id)?;
        for &child in widget.children() {
            if let Some(r) = self.resolve_rect(child) {
                return Some(r);
            }
        }
        self.layout.geometry(id).map(|g| g.rect)
    }

    fn subtree_has_explicit_semantics(&self, id: WidgetId) -> bool {
        let Some(widget) = self.tree.get(id) else {
            return false;
        };
        if widget.semantics().is_some() {
            return true;
        }
        widget
            .children()
            .iter()
            .any(|&child| self.subtree_has_explicit_semantics(child))
    }

    fn subtree_text(&self, id: WidgetId, out: &mut Vec<String>) {
        let Some(widget) = self.tree.get(id) else {
            return;
        };
        match widget.kind() {
            WidgetKind::Text(s) if !s.trim().is_empty() => out.push(s.clone()),
            WidgetKind::RichText(spans) => {
                let s: String = spans.iter().map(|sp| sp.text.as_str()).collect();
                if !s.trim().is_empty() {
                    out.push(s);
                }
            }
            _ => {}
        }
        for &child in widget.children() {
            self.subtree_text(child, out);
        }
    }

    fn register_node_meta(&mut self, key: &SemanticKey, id: WidgetId) {
        self.key_to_widget.insert(key.clone(), id);
        if let Some(rect) = self.resolve_rect(id) {
            self.bounds.insert(key.clone(), rect);
        }
        if self.focused_id == Some(id)
            || self
                .tree
                .get(id)
                .and_then(|w| w.parent())
                .is_some_and(|p| self.focused_id == Some(p))
        {
            self.focused_key = Some(key.clone());
        }
    }

    fn visit(&mut self, id: WidgetId, parent_sem: NodeId, inside_explicit: bool) {
        let Some(widget) = self.tree.get(id) else {
            return;
        };

        if let Some(sem) = widget.semantics() {
            let mut draft =
                SemanticNodeDraft::new(sem.key.clone(), sem.role).with_state(sem.state.clone());
            if let Some(label) = &sem.label {
                draft = draft.with_label(label.clone());
            }
            if let Some(value) = &sem.value {
                draft = draft.with_value(value.clone());
            }
            for action in &sem.actions {
                draft = draft.with_action(action.clone());
            }
            if let Ok(node_id) = self.builder.add_child(parent_sem, draft) {
                self.register_node_meta(&sem.key, id);
                let children: Vec<WidgetId> = widget.children().to_vec();
                for child in children {
                    self.visit(child, node_id, true);
                }
                return;
            }
        }

        if !inside_explicit
            && self.runtime.is_focusable(id)
            && !self.subtree_has_explicit_semantics(id)
        {
            let mut parts = Vec::new();
            self.subtree_text(id, &mut parts);
            let label = parts.join(" ");
            let idx = self.synth_button_idx;
            self.synth_button_idx += 1;
            if let Ok(key) = SemanticKey::new(format!("window/button_{idx}")) {
                let mut draft = SemanticNodeDraft::new(key.clone(), SemanticRole::Button);
                if !label.is_empty() {
                    draft = draft.with_label(label);
                }
                if self.builder.add_child(parent_sem, draft).is_ok() {
                    self.register_node_meta(&key, id);
                    return;
                }
            }
        }

        if !inside_explicit {
            let own_text = match widget.kind() {
                WidgetKind::Text(s) if !s.trim().is_empty() => Some(s.clone()),
                WidgetKind::RichText(spans) => {
                    let s: String = spans.iter().map(|sp| sp.text.as_str()).collect();
                    (!s.trim().is_empty()).then_some(s)
                }
                _ => None,
            };
            if let Some(label) = own_text {
                let idx = self.synth_text_idx;
                self.synth_text_idx += 1;
                if let Ok(key) = SemanticKey::new(format!("window/text_{idx}")) {
                    let draft = SemanticNodeDraft::new(key.clone(), SemanticRole::Paragraph)
                        .with_label(label);
                    if self.builder.add_child(parent_sem, draft).is_ok() {
                        self.register_node_meta(&key, id);
                        return;
                    }
                }
            }
        }

        let children: Vec<WidgetId> = widget.children().to_vec();
        for child in children {
            self.visit(child, parent_sem, inside_explicit);
        }
    }
}

pub(super) fn build_standalone_semantic_tree(
    tree: &WidgetTree,
    runtime: &Runtime,
    layout: &LayoutTree,
) -> Option<StandaloneProjection> {
    let mut ctx = ProjectionContext {
        tree,
        runtime,
        layout,
        focused_id: runtime.focused_widget(),
        builder: SemanticTreeBuilder::new(),
        bounds: BTreeMap::new(),
        key_to_widget: BTreeMap::new(),
        focused_key: None,
        synth_button_idx: 0,
        synth_text_idx: 0,
    };

    let root_widget = tree.root();
    let root_sem = if let Some(sem) = root_widget.semantics() {
        let mut draft =
            SemanticNodeDraft::new(sem.key.clone(), sem.role).with_state(sem.state.clone());
        if let Some(label) = &sem.label {
            draft = draft.with_label(label.clone());
        }
        let node_id = ctx.builder.set_root(draft).ok()?;
        ctx.register_node_meta(&sem.key, root_widget.id());
        node_id
    } else {
        let root_key = SemanticKey::new("window/root").ok()?;
        let node_id = ctx
            .builder
            .set_root(
                SemanticNodeDraft::new(root_key.clone(), SemanticRole::Document)
                    .with_label("Window"),
            )
            .ok()?;
        ctx.register_node_meta(&root_key, root_widget.id());
        node_id
    };

    let root_children: Vec<WidgetId> = root_widget.children().to_vec();
    for child in root_children {
        ctx.visit(child, root_sem, false);
    }

    let built = ctx.builder.build().ok()?;
    Some(StandaloneProjection {
        tree: built,
        bounds: ctx.bounds,
        key_to_widget: ctx.key_to_widget,
        focused_key: ctx.focused_key,
    })
}
