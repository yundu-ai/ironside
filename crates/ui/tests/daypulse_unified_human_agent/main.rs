//! Unified Human + AI Agent integration tests for the flagship **Daypulse** app:
//! 1. Single `AgentKernel` source of truth shared across Human UI clicks, `KernelHandle`, and
//!    MCP `2026-07-28` JSON-RPC `tools/call` with strictly monotonic `Revision` consistency.
//! 2. Real 10,000+ variable-height virtualized `History` archive with `Event::Wheel` scrolling,
//!    exact `top_spacer` / `bottom_spacer` geometry, constant O(visible) mounted rows, and live search.
//! 3. `WeeklyRecap` consuming live `AnimatedReorderState` FLIP spring offsets in `RenderScene.draw_transforms`.
//! 4. Destructive `daypulse.export_archive` approval gate for `ActorKind::Agent` -> Human approval.
//! 5. Cross-thread `DaypulseApp::from_kernel(KernelHandle::spawn(...), ...)` synchronization.

use ironside_core::component::{Event, PointerButton, PointerEvent};
use ironside_core::geometry::Size;
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::DrawCall;
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetTree;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;

mod approval_and_replay;
mod history_and_recap;
mod human_agent_sync;

const VIEWPORT: Size<f32> = Size {
    width: 420.0,
    height: 860.0,
};

pub(crate) fn sync_layout(rt: &mut Runtime, layout: &mut LayoutTree) {
    rt.update();
    let tree = rt.widget_tree().expect("mounted widget tree");
    layout.sync_widget_tree(tree);
    layout.compute(
        Constraints::tight(VIEWPORT),
        &MonospaceTextMeasurer::default(),
    );
}

pub(crate) fn find_by_semantic_key(tree: &WidgetTree, key: &str) -> Option<WidgetId> {
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else {
            continue;
        };
        if w.semantics().is_some_and(|s| s.key.as_str() == key)
            || w.semantic_key().is_some_and(|k| k.as_str() == key)
        {
            return Some(id);
        }
        stack.extend_from_slice(w.children());
    }
    None
}

pub(crate) fn find_all_with_key_prefix(tree: &WidgetTree, prefix: &str) -> Vec<WidgetId> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else {
            continue;
        };
        let matched = w
            .semantics()
            .is_some_and(|s| s.key.as_str().starts_with(prefix))
            || w.semantic_key()
                .is_some_and(|k| k.as_str().starts_with(prefix));
        if matched {
            out.push(id);
        }
        stack.extend_from_slice(w.children());
    }
    out
}

pub(crate) fn click_semantic_key(rt: &mut Runtime, layout: &mut LayoutTree, key: &str) {
    sync_layout(rt, layout);
    let tree = rt.widget_tree().expect("widget tree");
    let id = find_by_semantic_key(tree, key)
        .unwrap_or_else(|| panic!("semantic key `{key}` not found in mounted tree"));
    let rect = layout
        .geometry(id)
        .unwrap_or_else(|| panic!("no geometry for `{key}`"))
        .rect;
    let center = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let down = PointerEvent::down(id, center, PointerButton::Left);
    let mut up = down.clone();
    up.kind = ironside_core::component::PointerEventKind::Up;
    let _ = rt.dispatch_event(Event::Pointer(down));
    let _ = rt.dispatch_event(Event::Pointer(up));
    sync_layout(rt, layout);
}

pub(crate) fn scene_texts(rt: &Runtime, layout: &LayoutTree) -> Vec<String> {
    let scene = SceneBuilder::build_for_runtime(rt, layout).expect("build scene");
    scene
        .draw_calls
        .into_iter()
        .filter_map(|c| match c {
            DrawCall::Text { text, .. } => Some(text),
            DrawCall::RichText { spans, .. } => {
                Some(ironside_core::rich_text::rich_text_plain(&spans))
            }
            _ => None,
        })
        .collect()
}

pub(crate) fn scene_rich_text_spans(rt: &Runtime, layout: &LayoutTree) -> Vec<Vec<TextSpan>> {
    let scene = SceneBuilder::build_for_runtime(rt, layout).expect("build scene");
    scene
        .draw_calls
        .into_iter()
        .filter_map(|c| match c {
            DrawCall::RichText { spans, .. } => Some(spans),
            _ => None,
        })
        .collect()
}
