//! Widget-tree traversal and semantic state formatting helpers for the visual Inspector.

use ironside_core::semantic::SemanticState;
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;

use super::InspectedNode;

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_nodes(
    tree: &WidgetTree,
    id: WidgetId,
    depth: usize,
    layout: &LayoutTree,
    selected_id: Option<WidgetId>,
    hovered_id: Option<WidgetId>,
    focused_id: Option<WidgetId>,
    out: &mut Vec<InspectedNode>,
    semantic_count: &mut usize,
) {
    let Some(widget) = tree.get(id) else {
        return;
    };
    let rect = layout.geometry(id).map(|g| g.rect).unwrap_or_default();
    let is_focused = focused_id == Some(id);
    let (semantic_key, role, label, state_summary) = if let Some(sem) = widget.semantics() {
        *semantic_count += 1;
        (
            Some(sem.key.as_str().to_string()),
            Some(format!("{:?}", sem.role)),
            sem.label.clone(),
            format_semantic_state(&sem.state, is_focused),
        )
    } else {
        (
            None,
            None,
            None,
            if is_focused {
                "focused".to_string()
            } else {
                "normal".to_string()
            },
        )
    };

    out.push(InspectedNode {
        widget_id: id,
        depth,
        kind: widget_kind_label(widget.kind()),
        semantic_key,
        role,
        label,
        state_summary,
        rect,
        is_selected: selected_id == Some(id),
        is_hovered: hovered_id == Some(id),
        is_focused,
    });

    for &child in widget.children() {
        collect_nodes(
            tree,
            child,
            depth + 1,
            layout,
            selected_id,
            hovered_id,
            focused_id,
            out,
            semantic_count,
        );
    }
}

pub(super) fn nearest_semantic_widget(runtime: &Runtime, start: WidgetId) -> WidgetId {
    let Some(tree) = runtime.widget_tree() else {
        return start;
    };
    let mut cursor = Some(start);
    while let Some(id) = cursor {
        if let Some(widget) = tree.get(id) {
            if widget.semantics().is_some() {
                return id;
            }
            cursor = widget.parent();
        } else {
            break;
        }
    }
    start
}

fn widget_kind_label(kind: &WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Empty => "Empty",
        WidgetKind::Text(_) => "Text",
        WidgetKind::RichText(_) => "RichText",
        WidgetKind::Container => "Container",
        WidgetKind::Placeholder { .. } => "Placeholder",
        WidgetKind::Image { .. } => "Image",
        WidgetKind::VectorGraphic(_) => "Vector",
        WidgetKind::Component => "Component",
        WidgetKind::Overlay(_) => "Overlay",
    }
}

fn format_semantic_state(state: &SemanticState, focused: bool) -> String {
    let mut flags = Vec::new();
    if focused || state.focused {
        flags.push("focused");
    }
    if state.disabled {
        flags.push("disabled");
    }
    if state.selected {
        flags.push("selected");
    }
    if let Some(checked) = state.checked {
        flags.push(if checked { "checked" } else { "unchecked" });
    }
    if let Some(expanded) = state.expanded {
        flags.push(if expanded { "expanded" } else { "collapsed" });
    }
    if state.readonly {
        flags.push("readonly");
    }
    if state.busy {
        flags.push("busy");
    }
    if state.modal {
        flags.push("modal");
    }
    if flags.is_empty() {
        "normal".to_string()
    } else {
        flags.join(", ")
    }
}
