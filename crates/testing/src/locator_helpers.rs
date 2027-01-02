//! Internal geometry, semantic key, and text-extraction helpers for [`crate::locator`].

use std::collections::BTreeMap;

use crate::config::KernelAttachment;
use ironside_core::geometry::{Point, Rect};
use ironside_core::semantic::{SemanticKey, SemanticNode, SemanticTree};
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};

use crate::harness::TestHarness;
use crate::locator::NodeHandle;

impl TestHarness {
    pub(crate) fn kernel_semantic_tree(&self) -> Option<SemanticTree> {
        match &self.kernel {
            KernelAttachment::KernelSurface { sync, .. } => Some(sync.snapshot().semantic_tree),
            KernelAttachment::WidgetSurface { handle, .. } => {
                Some(handle.snapshot().wait().semantic_tree)
            }
            KernelAttachment::None => None,
        }
    }

    pub(crate) fn collect_bounds_by_key(&self) -> BTreeMap<SemanticKey, Rect<f32>> {
        let mut out = BTreeMap::new();
        let Some(tree) = self.runtime.widget_tree() else {
            return out;
        };
        for id in preorder_widget_ids(tree) {
            let Some(widget) = tree.get(id) else {
                continue;
            };
            let Some(key) = widget_semantic_key(widget) else {
                continue;
            };
            if let Some(rect) = self.viewport_rect_for_widget(tree, id) {
                let prev_empty = out
                    .get(key)
                    .is_none_or(|r: &Rect<f32>| r.width <= 0.0 || r.height <= 0.0);
                if prev_empty || (rect.width > 0.0 && rect.height > 0.0) {
                    out.insert(key.clone(), rect);
                }
            }
        }
        out
    }

    pub(crate) fn build_handle(
        &self,
        tree: &WidgetTree,
        id: WidgetId,
        semantic_node: Option<&SemanticNode>,
    ) -> Option<NodeHandle> {
        let widget = tree.get(id)?;
        let geometry = self.layout.geometry(id)?;
        let bounds = self.viewport_rect_for_widget(tree, id)?;
        let center = Point::new(
            bounds.x + bounds.width * 0.5,
            bounds.y + bounds.height * 0.5,
        );

        let sem = widget.semantics();
        let semantic_key = widget_semantic_key(widget).cloned();
        let role = sem
            .map(|s| s.role)
            .or_else(|| semantic_node.map(|n| n.role));
        let label = sem
            .and_then(|s| s.label.clone())
            .or_else(|| semantic_node.and_then(|n| n.label.clone()))
            .or_else(|| extract_widget_text(tree, id));
        let value = sem
            .and_then(|s| s.value.clone())
            .or_else(|| semantic_node.and_then(|n| n.value.clone()));

        let focus_target = self.runtime.nearest_focusable(id);
        let focused = self.runtime.focused_widget() == Some(id)
            || focus_target.is_some_and(|ft| self.runtime.focused_widget() == Some(ft))
            || sem.is_some_and(|s| s.state.focused)
            || semantic_node.is_some_and(|n| n.state.focused);
        let disabled = self.runtime.is_disabled(id)
            || sem.is_some_and(|s| s.state.disabled)
            || semantic_node.is_some_and(|n| n.state.disabled);
        let focusable = self.runtime.is_focusable(id)
            || focus_target.is_some_and(|ft| self.runtime.is_focusable(ft));

        Some(NodeHandle {
            widget_id: id,
            semantic_key,
            role,
            label,
            value,
            geometry,
            bounds,
            center,
            focused,
            disabled,
            focusable,
        })
    }

    pub(crate) fn viewport_rect_for_widget(
        &self,
        tree: &WidgetTree,
        node_id: WidgetId,
    ) -> Option<Rect<f32>> {
        let geom = self.layout.geometry(node_id)?;
        let (dx, dy) = self.viewport_translation_for(tree, node_id);
        Some(Rect::new(
            geom.rect.x + dx,
            geom.rect.y + dy,
            geom.rect.width,
            geom.rect.height,
        ))
    }

    fn viewport_translation_for(&self, tree: &WidgetTree, node_id: WidgetId) -> (f32, f32) {
        let mut scroll_x = 0.0_f32;
        let mut scroll_y = 0.0_f32;
        let mut under_overlay = false;
        let mut cur = tree.get(node_id).and_then(Widget::parent);
        while let Some(anc_id) = cur {
            let Some(anc) = tree.get(anc_id) else {
                break;
            };
            if matches!(anc.kind(), WidgetKind::Overlay(_)) {
                under_overlay = true;
                break;
            }
            if anc.style().is_some_and(|s| {
                s.effective_overflow_x().is_scrollable() || s.effective_overflow_y().is_scrollable()
            }) {
                let off = self.runtime.scroll_offset(anc_id);
                scroll_x += off.x;
                scroll_y += off.y;
            }
            cur = anc.parent();
        }
        if under_overlay {
            (-scroll_x, -scroll_y)
        } else {
            let vp = self.runtime.viewport_offset();
            (vp.0 - scroll_x, vp.1 - scroll_y)
        }
    }

    pub(crate) fn should_prefer_widget(
        &self,
        tree: &WidgetTree,
        existing: WidgetId,
        candidate: WidgetId,
        candidate_widget: &Widget,
    ) -> bool {
        let existing_geom = self
            .layout
            .geometry(existing)
            .is_some_and(|g| g.rect.width > 0.0 && g.rect.height > 0.0);
        let candidate_geom = self
            .layout
            .geometry(candidate)
            .is_some_and(|g| g.rect.width > 0.0 && g.rect.height > 0.0);
        if !existing_geom && candidate_geom {
            return true;
        }
        if !self.runtime.is_focusable(existing) && self.runtime.is_focusable(candidate) {
            return true;
        }
        matches!(
            tree.get(existing).map(Widget::kind),
            Some(WidgetKind::Component)
        ) && !matches!(candidate_widget.kind(), WidgetKind::Component)
    }
}

pub(crate) fn widget_semantic_key(widget: &Widget) -> Option<&SemanticKey> {
    widget
        .semantics()
        .map(|s| &s.key)
        .or_else(|| widget.semantic_key())
}

pub(crate) fn preorder_widget_ids(tree: &WidgetTree) -> Vec<WidgetId> {
    let mut out = Vec::with_capacity(tree.len());
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(widget) = tree.get(id) else {
            continue;
        };
        out.push(id);
        for &child_id in widget.children().iter().rev() {
            stack.push(child_id);
        }
    }
    out
}

pub(crate) fn extract_widget_text(tree: &WidgetTree, id: WidgetId) -> Option<String> {
    let widget = tree.get(id)?;
    match widget.kind() {
        WidgetKind::Text(t) if !t.is_empty() => Some(t.clone()),
        WidgetKind::RichText(spans) => {
            let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
            (!plain.is_empty()).then_some(plain)
        }
        WidgetKind::Component | WidgetKind::Container => {
            for &child_id in widget.children() {
                if let Some(found) = extract_widget_text(tree, child_id) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}
