//! WPT-style conformance & regression tests for `docs/W3C-WIDGET-CONTRACT.md`.

mod activation_and_focus;
mod disabled_and_readonly;
mod editors_and_ime;
mod layout_and_buttons;
mod text_and_number;

use ironside_core::component::{Event, Modifiers, PointerButton, PointerEvent, PointerEventKind};
use ironside_core::style::CaretShape;
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_widget::test_seam::UiTestHarness;

pub(crate) fn walk_ids(tree: &WidgetTree) -> Vec<WidgetId> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        out.push(id);
        if let Some(w) = tree.get(id) {
            for &child in w.children().iter().rev() {
                stack.push(child);
            }
        }
    }
    out
}

pub(crate) fn find_widget_by_text(h: &UiTestHarness, label: &str) -> WidgetId {
    let tree = h.runtime().widget_tree().expect("widget tree");
    walk_ids(tree)
        .into_iter()
        .find(
            |&id| matches!(tree.get(id).map(|w| w.kind()), Some(WidgetKind::Text(t)) if t == label),
        )
        .unwrap_or_else(|| panic!("text widget '{label}' not found"))
}

pub(crate) fn parent_of(h: &UiTestHarness, id: WidgetId) -> WidgetId {
    h.runtime()
        .widget_tree()
        .expect("widget tree")
        .get(id)
        .and_then(|w| w.parent())
        .expect("parent widget")
}

pub(crate) fn find_caret_id(h: &UiTestHarness) -> WidgetId {
    let tree = h.runtime().widget_tree().expect("tree");
    walk_ids(tree)
        .into_iter()
        .find(|&id| {
            tree.get(id)
                .and_then(|w| w.style())
                .and_then(|s| s.caret_shape)
                == Some(CaretShape::Bar)
        })
        .expect("caret widget")
}

pub(crate) fn pointer_ev(id: WidgetId, kind: PointerEventKind) -> Event {
    let mut ev = PointerEvent::down(id, (8.0, 8.0), PointerButton::Left);
    ev.kind = kind;
    Event::Pointer(ev)
}

pub(crate) fn primary_modifiers() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers {
            meta: true,
            ..Modifiers::default()
        }
    } else {
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        }
    }
}
