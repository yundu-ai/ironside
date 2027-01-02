use ironside_core::component::{Event, EventHandler, PointerEventKind, WindowEvent};
use ironside_core::types::{Error, WidgetId};
use ironside_core::widget::{Widget, WidgetTree};

use crate::WidgetMap;
use crate::layout::LayoutTree;

use super::dirty::ActiveWidgetScope;
use super::reconcile::MountedEntry;
use super::scroll::ScrollOffset;

/// Outcome of a 3-phase DOM event dispatch, separating propagation stop from default prevention.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DispatchOutcome {
    pub(crate) stopped: bool,
    pub(crate) default_prevented: bool,
}

impl DispatchOutcome {
    pub(crate) const fn is_handled(self) -> bool {
        self.stopped || self.default_prevented
    }
}

pub(crate) fn dispatch_event_outcome(
    widget_tree: Option<&WidgetTree>,
    mounted: &WidgetMap<MountedEntry>,
    event: Event,
) -> Result<DispatchOutcome, Error> {
    dispatch_event_with_layout_outcome(widget_tree, mounted, None, None, event)
}

pub(crate) fn dispatch_event_with_layout_outcome(
    widget_tree: Option<&WidgetTree>,
    mounted: &WidgetMap<MountedEntry>,
    layout: Option<&LayoutTree>,
    scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
    event: Event,
) -> Result<DispatchOutcome, Error> {
    let bubbles = match &event {
        Event::Focus(_) => false,
        Event::Pointer(p)
            if matches!(p.kind, PointerEventKind::Enter | PointerEventKind::Leave) =>
        {
            false
        }
        _ => true,
    };
    dispatch_event_inner(widget_tree, mounted, layout, scroll_offsets, event, bubbles)
}

pub(crate) fn dispatch_event_with_layout(
    widget_tree: Option<&WidgetTree>,
    mounted: &WidgetMap<MountedEntry>,
    layout: Option<&LayoutTree>,
    scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
    event: Event,
) -> Result<bool, Error> {
    dispatch_event_with_layout_outcome(widget_tree, mounted, layout, scroll_offsets, event)
        .map(DispatchOutcome::is_handled)
}

pub(crate) fn dispatch_event_direct_with_layout(
    widget_tree: Option<&WidgetTree>,
    mounted: &WidgetMap<MountedEntry>,
    layout: Option<&LayoutTree>,
    scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
    event: Event,
) -> Result<(), Error> {
    dispatch_event_inner(widget_tree, mounted, layout, scroll_offsets, event, false).map(|_| ())
}

fn visual_origin_for(
    tree: &WidgetTree,
    layout: &LayoutTree,
    scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
    widget_id: WidgetId,
) -> Option<(f32, f32)> {
    let geom = layout.geometry(widget_id)?;
    let mut sx = 0.0_f32;
    let mut sy = 0.0_f32;
    if let Some(offsets) = scroll_offsets {
        let mut cur = Some(widget_id);
        while let Some(anc_id) = cur {
            if let Some(off) = offsets.get(&anc_id) {
                sx += off.x;
                sy += off.y;
            }
            cur = tree.get(anc_id).and_then(Widget::parent);
        }
    }
    Some((geom.rect.x - sx, geom.rect.y - sy))
}

fn localize_event_for_widget(
    tree: &WidgetTree,
    layout: Option<&LayoutTree>,
    scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
    widget_id: WidgetId,
    event: &Event,
) -> Option<Event> {
    let (Event::Pointer(p), Some(layout)) = (event, layout) else {
        return None;
    };
    let (ox, oy) = visual_origin_for(tree, layout, scroll_offsets, widget_id)?;
    Some(Event::Pointer(
        p.clone()
            .with_local_position((p.position.0 - ox, p.position.1 - oy)),
    ))
}

#[allow(clippy::too_many_arguments)]
fn run_handlers(
    tree: &WidgetTree,
    layout: Option<&LayoutTree>,
    scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
    widget_id: WidgetId,
    handlers: &[EventHandler],
    event: &Event,
    outcome: &mut DispatchOutcome,
) -> (bool, bool) {
    if handlers.is_empty() {
        return (false, false);
    }
    let localized = localize_event_for_widget(tree, layout, scroll_offsets, widget_id, event);
    let delivered = localized.as_ref().unwrap_or(event);
    let _widget_scope = ActiveWidgetScope::enter(widget_id);
    let mut node_stopped = false;
    for handler in handlers {
        let prop = handler(delivered);
        if prop.prevents_default() {
            outcome.default_prevented = true;
        }
        if prop.stops_propagation() {
            outcome.stopped = true;
            node_stopped = true;
        }
        if prop.stops_immediate() {
            return (true, true);
        }
    }
    (node_stopped, false)
}

fn dispatch_event_inner(
    widget_tree: Option<&WidgetTree>,
    mounted: &WidgetMap<MountedEntry>,
    layout: Option<&LayoutTree>,
    scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
    event: Event,
    bubbles: bool,
) -> Result<DispatchOutcome, Error> {
    let Some(target_id) = event.target_widget_id() else {
        if matches!(&event, Event::Window(WindowEvent::FullscreenChanged(_)))
            && let Some(tree) = widget_tree
        {
            return Ok(dispatch_window_broadcast(
                tree,
                mounted,
                layout,
                scroll_offsets,
                &event,
            ));
        }
        return Ok(DispatchOutcome::default());
    };

    let Some(tree) = widget_tree.filter(|tree| tree.get(target_id).is_some()) else {
        return Err(Error::WidgetError(format!(
            "widget {:?} not found",
            target_id
        )));
    };

    // Build root-to-target propagation path.
    let mut path = Vec::new();
    let mut cur = Some(target_id);
    while let Some(id) = cur {
        path.push(id);
        cur = tree.get(id).and_then(Widget::parent);
    }
    path.reverse();

    let mut outcome = DispatchOutcome::default();
    let ancestors = &path[..path.len().saturating_sub(1)];

    // Phase 1: Capture (root -> parent of target).
    let mut propagation_stopped = false;
    for &widget_id in ancestors {
        if let Some(entry) = mounted.get(&widget_id) {
            let (stopped, _) = run_handlers(
                tree,
                layout,
                scroll_offsets,
                widget_id,
                &entry.capture_handlers,
                &event,
                &mut outcome,
            );
            if stopped {
                propagation_stopped = true;
                break;
            }
        }
    }

    // Phase 2: Target (capture listeners then bubble/target listeners).
    if !propagation_stopped && let Some(entry) = mounted.get(&target_id) {
        let (cap_stopped, cap_immediate) = run_handlers(
            tree,
            layout,
            scroll_offsets,
            target_id,
            &entry.capture_handlers,
            &event,
            &mut outcome,
        );
        if cap_stopped {
            propagation_stopped = true;
        }
        if !cap_immediate {
            let (bub_stopped, _) = run_handlers(
                tree,
                layout,
                scroll_offsets,
                target_id,
                &entry.event_handlers,
                &event,
                &mut outcome,
            );
            if bub_stopped {
                propagation_stopped = true;
            }
        }
    }

    // Phase 3: Bubble (parent of target -> root) when the event bubbles.
    if !propagation_stopped && bubbles {
        for &widget_id in ancestors.iter().rev() {
            if let Some(entry) = mounted.get(&widget_id) {
                let (stopped, _) = run_handlers(
                    tree,
                    layout,
                    scroll_offsets,
                    widget_id,
                    &entry.event_handlers,
                    &event,
                    &mut outcome,
                );
                if stopped {
                    break;
                }
            }
        }
    }

    Ok(outcome)
}

fn dispatch_window_broadcast(
    tree: &WidgetTree,
    mounted: &WidgetMap<MountedEntry>,
    layout: Option<&LayoutTree>,
    scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
    event: &Event,
) -> DispatchOutcome {
    let mut outcome = DispatchOutcome::default();
    let mut stack = vec![tree.root_id()];
    while let Some(widget_id) = stack.pop() {
        if let Some(entry) = mounted.get(&widget_id) {
            let (stopped_cap, stop_imm_cap) = run_handlers(
                tree,
                layout,
                scroll_offsets,
                widget_id,
                &entry.capture_handlers,
                event,
                &mut outcome,
            );
            if stop_imm_cap {
                break;
            }
            let (stopped_bub, _) = run_handlers(
                tree,
                layout,
                scroll_offsets,
                widget_id,
                &entry.event_handlers,
                event,
                &mut outcome,
            );
            if stopped_cap || stopped_bub {
                break;
            }
        }
        if let Some(widget) = tree.get(widget_id) {
            for &child_id in widget.children().iter().rev() {
                stack.push(child_id);
            }
        }
    }
    outcome
}
