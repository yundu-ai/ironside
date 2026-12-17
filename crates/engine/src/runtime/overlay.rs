use std::time::Duration;

use ironside_core::component::{DismissEvent, DismissReason, Event, OverlaySpec};
use ironside_core::geometry::{Point, Rect};
use ironside_core::types::{Error, WidgetId};
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_reactivity::Signal;

use crate::layout::LayoutTree;

use super::{Runtime, TimerId};

/// Runtime record for an active declarative `WidgetKind::Overlay` in open order (ADR-0017 §3).
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayEntry {
    pub widget_id: WidgetId,
    pub parent_id: Option<WidgetId>,
    pub spec: OverlaySpec,
    pub saved_focus: Option<WidgetId>,
}

impl Runtime {
    /// Active overlays ordered from bottom (earliest opened) to top (most recently opened).
    pub fn overlay_stack(&self) -> &[OverlayEntry] {
        &self.overlay_stack
    }

    /// Returns `true` when at least one modal overlay is currently open (ADR-0017 §9).
    pub fn has_modal_overlay(&self) -> bool {
        self.overlay_stack.iter().any(|entry| entry.spec.modal)
    }

    /// Returns the topmost active modal overlay widget ID, if any.
    pub fn top_modal_overlay(&self) -> Option<WidgetId> {
        self.overlay_stack
            .iter()
            .rev()
            .find(|entry| entry.spec.modal)
            .map(|entry| entry.widget_id)
    }

    /// Returns the laid-out rectangles of all currently open non-modal overlays (ADR-0017 §9).
    pub fn non_modal_overlay_rects(&self, layout: &LayoutTree) -> Vec<Rect<f32>> {
        self.overlay_stack
            .iter()
            .filter(|entry| !entry.spec.modal)
            .filter_map(|entry| layout.geometry(entry.widget_id).map(|g| g.rect))
            .collect()
    }

    /// Synchronizes `overlay_stack` with the current `WidgetTree`, preserving open order and
    /// performing modal focus trapping and focus restoration (ADR-0017 §3, §6).
    pub(super) fn sync_overlay_stack(&mut self) {
        let Some(tree) = self.widget_tree() else {
            self.overlay_stack.clear();
            return;
        };

        let mut live = Vec::new();
        collect_live_overlays(tree, tree.root_id(), &mut live);

        let mut closed_modal_restore: Option<(Option<WidgetId>, Option<WidgetId>)> = None;
        self.overlay_stack.retain(|entry| {
            let still_live = live.iter().any(|(id, _, _)| *id == entry.widget_id);
            if !still_live && entry.spec.modal {
                closed_modal_restore = Some((entry.saved_focus, entry.parent_id));
            }
            still_live
        });

        for entry in &mut self.overlay_stack {
            if let Some((_, parent, spec)) = live.iter().find(|(id, _, _)| *id == entry.widget_id) {
                entry.parent_id = *parent;
                entry.spec = spec.clone();
            }
        }

        let mut newly_opened_modal: Option<WidgetId> = None;
        for (id, parent_id, spec) in live {
            if self.overlay_stack.iter().any(|e| e.widget_id == id) {
                continue;
            }
            let saved_focus = if spec.modal {
                newly_opened_modal = Some(id);
                self.focused_widget()
            } else {
                None
            };
            self.overlay_stack.push(OverlayEntry {
                widget_id: id,
                parent_id,
                spec,
                saved_focus,
            });
        }

        if let Some(modal_id) = newly_opened_modal {
            let mut modal_focusables = Vec::new();
            if let Some(tree) = self.widget_tree() {
                self.collect_focusable_node(tree, modal_id, &mut modal_focusables);
            }
            let target = modal_focusables.first().copied();
            let _ = self.set_focus(target);
        } else if let Some((saved_focus, parent_id)) = closed_modal_restore {
            if self.top_modal_overlay().is_none() {
                let restore = saved_focus
                    .filter(|&id| self.is_focusable(id))
                    .or_else(|| parent_id.and_then(|p| self.nearest_focusable(p)));
                let _ = self.set_focus(restore);
            }
        }
    }

    /// Top-down hit test across the overlay stack, respecting `pass_through` and modal backdrop
    /// blocking, before falling back to the main widget tree (ADR-0017 §3).
    pub fn hit_test_with_overlays(
        &self,
        layout: &LayoutTree,
        point: Point<f32>,
    ) -> Option<WidgetId> {
        let tree = self.widget_tree()?;
        let scroll_for = |id| {
            let off = self.scroll_offset(id);
            (off.x, off.y)
        };

        for entry in self.overlay_stack.iter().rev() {
            if entry.spec.pass_through {
                continue;
            }
            if let Some(hit) = layout.hit_test_subtree(tree, entry.widget_id, point, scroll_for) {
                return Some(hit);
            }
            if entry.spec.modal {
                return None;
            }
        }

        layout.hit_test_with_scroll(tree, point, scroll_for)
    }

    /// Dispatches `Event::Dismiss(Escape)` to the topmost overlay whose policy enables Escape.
    pub(super) fn try_dismiss_on_escape(&mut self) -> Result<bool, Error> {
        let target = self
            .overlay_stack
            .iter()
            .rev()
            .find(|entry| entry.spec.dismiss.escape)
            .map(|entry| entry.widget_id);
        let Some(widget_id) = target else {
            return Ok(false);
        };
        self.dispatch_event(Event::Dismiss(DismissEvent {
            widget_id,
            reason: DismissReason::Escape,
        }))?;
        Ok(true)
    }

    /// Checks whether a pointer press at `point` falls outside the topmost interactive overlay and
    /// dispatches `Event::Dismiss(OutsidePointer)` when allowed by its policy (ADR-0017 §5).
    pub fn handle_overlay_pointer_down(
        &mut self,
        layout: &LayoutTree,
        point: Point<f32>,
    ) -> Result<bool, Error> {
        let Some(tree) = self.widget_tree() else {
            return Ok(false);
        };
        let scroll_for = |id| {
            let off = self.scroll_offset(id);
            (off.x, off.y)
        };
        let candidate = self
            .overlay_stack
            .iter()
            .rev()
            .find(|entry| !entry.spec.pass_through)
            .map(|entry| (entry.widget_id, entry.spec.dismiss.outside_pointer));

        let Some((overlay_id, allow_outside)) = candidate else {
            return Ok(false);
        };
        if !allow_outside {
            return Ok(false);
        }
        let inside = layout
            .hit_test_subtree(tree, overlay_id, point, scroll_for)
            .is_some();
        if inside {
            return Ok(false);
        }
        self.dispatch_event(Event::Dismiss(DismissEvent {
            widget_id: overlay_id,
            reason: DismissReason::OutsidePointer,
        }))?;
        Ok(true)
    }
}

fn collect_live_overlays(
    tree: &WidgetTree,
    id: WidgetId,
    out: &mut Vec<(WidgetId, Option<WidgetId>, OverlaySpec)>,
) {
    let Some(widget) = tree.get(id) else {
        return;
    };
    if let WidgetKind::Overlay(spec) = widget.kind() {
        out.push((id, widget.parent(), spec.clone()));
    }
    for &child_id in widget.children() {
        collect_live_overlays(tree, child_id, out);
    }
}

/// Clock-driven hover delay controller for Tooltip overlays (ADR-0017 §7).
#[derive(Clone)]
pub struct TooltipDelay {
    delay: Duration,
    open: Signal<bool>,
    pending_timer: Option<TimerId>,
}

impl TooltipDelay {
    pub fn new(delay: Duration, open: Signal<bool>) -> Self {
        Self {
            delay,
            open,
            pending_timer: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    /// Starts the hover delay timer; when it elapses, `open` becomes `true`.
    pub fn on_hover_enter(&mut self, runtime: &mut Runtime) {
        if let Some(prev) = self.pending_timer.take() {
            runtime.cancel_timer(prev);
        }
        let open = self.open.clone();
        self.pending_timer = Some(runtime.schedule_timer(self.delay, move || {
            open.set(true);
        }));
    }

    /// Cancels any pending delay timer and immediately hides the tooltip.
    pub fn on_hover_leave(&mut self, runtime: &mut Runtime) {
        if let Some(prev) = self.pending_timer.take() {
            runtime.cancel_timer(prev);
        }
        self.open.set(false);
    }
}
